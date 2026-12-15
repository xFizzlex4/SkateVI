// vise-skate: keeps GTA from seeing LB / the d-pad after a stop until they are released (plugin_entry.cpp phone block).
// Pure: no VISE, no game (tests/phone_latch_test.cpp).
//
// Why (the likely cause, not yet proven): the stop chord is LB + d-pad, so LB is still down when skating's control
// suppression ends. GTA then sees LB for the first time and, on its release, opens a phone with no phone UI that the
// mod cannot close (vise.log runs 11-18: "chord: LB + left -> stop", "legend: hidden (LB released)", then "GTA's
// phone OPENED", 0.6-0.8 s after the stop). Held straight into the next start (run 17), GTA never saw LB and no phone
// came up. Both stuck opens also follow the camera hand-back, and those logs have no times: the "stop timeline" log
// lines (plugin_entry.cpp phone_tick) tell the two apart.
#pragma once

#include <cstdint>

namespace phone_latch {

// XInput bits of the raw pad
inline constexpr uint16_t kDpadUp = 0x0001, kDpadDown = 0x0002, kDpadLeft = 0x0004, kDpadRight = 0x0008, kLb = 0x0100;
inline constexpr uint16_t kWatchedButtons = kDpadUp | kDpadDown | kDpadLeft | kDpadRight | kLb;
// All-up ticks that still keep GTA shut. The raw pad is read in our script tick, GTA samples its pad on its own, and
// DISABLE_CONTROL_ACTION may only take effect in the next frame: 1 tick for each of those two offsets, + 1 spare, so
// GTA sees the release while still shut and never a press.
inline constexpr int kShutTicksAfterRelease = 3;
inline constexpr uint64_t kCapMs = 10000;
// A phone counts as the stop's only near one of the two candidate triggers in runs 11-18, where it came up 0.6-0.8 s
// after the stop: the camera hand-back (~0.6 s after the stop) and the first release GTA sees. Each window is about
// twice the slower open, and a new LB / d-pad press after the release makes the phone the user's.
inline constexpr uint64_t kStopWindowMs = 1500;
inline constexpr uint64_t kLateOpenWindowMs = 1500;

enum class Phase { idle, buttons_down, tail, released, capped };

inline const char* phase_name(Phase p) {
    switch (p) {
        case Phase::idle: return "never armed";
        case Phase::buttons_down: return "HELD (LB / d-pad down)";
        case Phase::tail: return "HELD (release tail)";
        case Phase::released: return "off (released)";
        case Phase::capped: return "off (10 s cap)";
    }
    return "?";
}

struct Latch {
    Phase phase = Phase::idle;
    uint64_t armed_ms = 0;
    uint64_t ended_ms = 0;
    int tail_ticks = 0;
    bool release_seen = false;          // GTA has seen LB and the d-pad all up since the latch let go
    uint64_t release_ms = 0;
    bool pressed_since_end = false;     // a watched press after that release
    uint16_t prev_buttons = 0;
    uint16_t released_now = 0;          // watched buttons released this tick (for the stop timeline log)
    bool holds() const { return phase == Phase::buttons_down || phase == Phase::tail; }
};

// The stop reads the clock later in the tick than the tick's own `now`: a `from` past `now` is no time at all.
inline uint64_t elapsed_ms(uint64_t from_ms, uint64_t now_ms) { return now_ms > from_ms ? now_ms - from_ms : 0; }

inline void arm(Latch& l, uint64_t now_ms) {
    l.phase = Phase::buttons_down;
    l.armed_ms = now_ms;
    l.tail_ticks = 0;
    l.release_seen = false;
    l.pressed_since_end = false;
}

inline void see_release(Latch& l, uint64_t now_ms) {
    l.release_seen = true;
    l.release_ms = now_ms;
}

// One tick of the raw pad. Returns whether GTA's controls stay shut this tick.
inline bool step(Latch& l, uint64_t now_ms, uint16_t raw_buttons) {
    const bool watched_down = (raw_buttons & kWatchedButtons) != 0;
    l.released_now = static_cast<uint16_t>(l.prev_buttons & ~raw_buttons & kWatchedButtons);
    l.prev_buttons = raw_buttons;
    if (!l.holds()) {
        if (l.phase == Phase::idle) return false;
        if (!l.release_seen && !watched_down) see_release(l, now_ms);  // LB held through the cap, now let go
        else if (l.release_seen) l.pressed_since_end = l.pressed_since_end || watched_down;
        return false;
    }
    if (elapsed_ms(l.armed_ms, now_ms) >= kCapMs) {
        l.phase = Phase::capped;
        l.ended_ms = now_ms;
        if (!watched_down) see_release(l, now_ms);
        return false;
    }
    if (watched_down) {
        l.phase = Phase::buttons_down;
        l.tail_ticks = 0;
        return true;
    }
    if (++l.tail_ticks > kShutTicksAfterRelease) {
        l.phase = Phase::released;
        l.ended_ms = now_ms;
        see_release(l, now_ms);
        return false;
    }
    l.phase = Phase::tail;
    return true;
}

// A phone that comes up now is taken as the stop's: near the stop or near the release GTA sees, with no new LB /
// d-pad press since that release. A call or script phone inside those windows is still taken as ours.
inline bool phone_is_ours(const Latch& l, uint64_t now_ms) {
    if (l.phase == Phase::idle || l.pressed_since_end) return false;
    if (elapsed_ms(l.armed_ms, now_ms) < kStopWindowMs) return true;
    return l.release_seen && elapsed_ms(l.release_ms, now_ms) < kLateOpenWindowMs;
}

// The fallback for a phone of ours that comes up anyway: keep GTA's controls shut a few ticks (starting to skate
// closed it in 47 ms that way, runs 11-18), then clear the ped's secondary task once, then leave it to the user.
enum class CloseAct { none, keep_shut, clear_task, give_up };
inline constexpr int kShutTicksBeforeClear = 6;  // ~100 ms at 60 fps: twice the 47 ms
inline constexpr int kWaitTicksAfterClear = 30;

struct Closer {
    int ticks = 0;
    bool engaged = false;
    bool gave_up = false;
};

inline CloseAct step(Closer& c, bool phone_up, bool phone_ours) {
    if (!phone_up) {
        c = Closer{};
        return CloseAct::none;
    }
    if (c.gave_up) return CloseAct::none;
    if (!c.engaged) {
        if (!phone_ours) return CloseAct::none;
        c.engaged = true;
        c.ticks = 0;
    }
    ++c.ticks;
    if (c.ticks <= kShutTicksBeforeClear) return CloseAct::keep_shut;
    if (c.ticks == kShutTicksBeforeClear + 1) return CloseAct::clear_task;
    if (c.ticks <= kShutTicksBeforeClear + 1 + kWaitTicksAfterClear) return CloseAct::keep_shut;
    c.gave_up = true;
    return CloseAct::give_up;
}

}  // namespace phone_latch
