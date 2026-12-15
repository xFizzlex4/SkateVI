// vise-skate: keeps GTA from seeing LB / the d-pad after a stop until they are released (plugin_entry.cpp phone block).
// Pure: no VISE, no game (tests/phone_latch_test.cpp).
//
// Why: the stop chord is LB + d-pad, so LB is still down when skating's control suppression ends. GTA then sees LB
// for the first time and, on its release, opens a phone with no phone UI that the mod cannot close (vise.log runs
// 11-18: "chord: LB + left -> stop", "legend: hidden (LB released)", then "GTA's phone OPENED", 0.6-0.8 s after the
// stop). Held straight into the next start (run 17), GTA never saw LB and no phone came up.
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
// After the latch lets go, a phone that comes up with no new LB / d-pad press is still the stop's: GTA brought it up
// 0.6-0.8 s after the stop in runs 11-18, so about twice the slower one.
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
    bool pressed_since_end = false;
    bool holds() const { return phase == Phase::buttons_down || phase == Phase::tail; }
};

// The stop reads the clock later in the tick than the tick's own `now`: a `from` past `now` is no time at all.
inline uint64_t elapsed_ms(uint64_t from_ms, uint64_t now_ms) { return now_ms > from_ms ? now_ms - from_ms : 0; }

inline void arm(Latch& l, uint64_t now_ms) {
    l.phase = Phase::buttons_down;
    l.armed_ms = now_ms;
    l.tail_ticks = 0;
    l.pressed_since_end = false;
}

// One tick of the raw pad. Returns whether GTA's controls stay shut this tick.
inline bool step(Latch& l, uint64_t now_ms, uint16_t raw_buttons) {
    const bool watched_down = (raw_buttons & kWatchedButtons) != 0;
    if (!l.holds()) {
        l.pressed_since_end = l.pressed_since_end || watched_down;
        return false;
    }
    if (elapsed_ms(l.armed_ms, now_ms) >= kCapMs) {
        l.phase = Phase::capped;
        l.ended_ms = now_ms;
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
        return false;
    }
    l.phase = Phase::tail;
    return true;
}

// A phone that comes up now was brought up by the stop, not by the user.
inline bool phone_is_ours(const Latch& l, uint64_t now_ms) {
    if (l.holds()) return true;
    if (l.phase == Phase::idle || l.pressed_since_end) return false;
    return elapsed_ms(l.ended_ms, now_ms) < kLateOpenWindowMs;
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
