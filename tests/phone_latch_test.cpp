// phone_latch_core.hpp: the latch that keeps GTA from seeing LB / the d-pad after a stop, and the fallback that clears a
// phone that still comes up. No VISE, no game.
#include "../src/phone_latch_core.hpp"

#include <cstdio>
#include <initializer_list>

static int g_fail = 0;
#define CHECK(c)                                                     \
    do {                                                             \
        if (!(c)) {                                                  \
            std::printf("FAIL %s:%d: %s\n", __FILE__, __LINE__, #c); \
            ++g_fail;                                                \
        }                                                            \
    } while (0)

namespace {

using namespace phone_latch;

constexpr uint64_t kTickMs = 16;
constexpr uint16_t kNone = 0;

// Steps `ticks` ticks with `buttons` held from `now`; returns the time after the last one and the last result.
struct Run {
    uint64_t now;
    bool held;
};
Run hold_for(Latch& l, uint64_t now, uint16_t buttons, int ticks) {
    bool held = false;
    for (int i = 0; i < ticks; ++i, now += kTickMs) held = step(l, now, buttons);
    return {now, held};
}

void a_latch_never_armed_holds_nothing() {
    Latch l;

    const bool held = step(l, 1000, kLb);

    CHECK(!held);
}

void the_stop_arms_the_latch_while_lb_is_down() {
    Latch l;

    arm(l, 1000);
    const bool held = step(l, 1000, kLb);

    CHECK(held);
    CHECK(l.holds());
    CHECK(l.phase == Phase::buttons_down);
}

void any_dpad_bit_or_lb_keeps_the_latch_held() {
    for (const uint16_t button : {kDpadUp, kDpadDown, kDpadLeft, kDpadRight, kLb}) {
        Latch l;
        arm(l, 0);

        const Run r = hold_for(l, 0, button, 500);  // 8 s

        CHECK(r.held);
    }
}

void other_buttons_do_not_keep_the_latch_held() {
    Latch l;
    arm(l, 0);
    constexpr uint16_t kA = 0x1000, kRb = 0x0200;

    const Run r = hold_for(l, 0, kA | kRb, kShutTicksAfterRelease + 1);

    CHECK(!r.held);
}

void the_latch_holds_through_the_tail_then_lets_go() {
    Latch l;
    arm(l, 0);
    Run r = hold_for(l, 0, kLb, 40);

    r = hold_for(l, r.now, kNone, kShutTicksAfterRelease);
    const bool held_through_tail = r.held && l.phase == Phase::tail;
    const bool held_after_tail = step(l, r.now, kNone);

    CHECK(held_through_tail);
    CHECK(!held_after_tail);
    CHECK(!l.holds());
    CHECK(l.phase == Phase::released);
    CHECK(l.ended_ms == r.now);
}

void a_press_during_the_tail_starts_the_tail_again() {
    Latch l;
    arm(l, 0);
    Run r = hold_for(l, 0, kLb, 10);
    r = hold_for(l, r.now, kNone, kShutTicksAfterRelease - 1);

    r = hold_for(l, r.now, kDpadUp, 1);
    r = hold_for(l, r.now, kNone, kShutTicksAfterRelease);

    CHECK(r.held);
    CHECK(!step(l, r.now, kNone));
}

void the_cap_lets_go_while_lb_is_still_held() {
    Latch l;
    arm(l, 0);

    const bool held_before_cap = step(l, kCapMs - 1, kLb);
    const bool held_at_cap = step(l, kCapMs, kLb);

    CHECK(held_before_cap);
    CHECK(!held_at_cap);
    CHECK(l.phase == Phase::capped);
}

void a_stop_stamped_after_the_ticks_clock_does_not_trip_the_cap() {
    Latch l;
    arm(l, 1005);  // stop_skating reads the clock later in the tick than the tick's `now`

    const bool held = step(l, 1000, kLb);

    CHECK(held);
    CHECK(l.phase == Phase::buttons_down);
}

void a_new_stop_arms_the_latch_again() {
    Latch l;
    arm(l, 0);
    Run r = hold_for(l, 0, kNone, kShutTicksAfterRelease + 1);
    const bool released = !r.held;

    arm(l, 8000);
    const bool held_again = step(l, 8000, kLb);
    const bool held_past_first_cap = step(l, 12000, kLb);  // the cap counts from the new stop

    CHECK(released);
    CHECK(held_again);
    CHECK(held_past_first_cap);
}

void a_phone_is_ours_just_after_the_stop() {
    Latch l;
    arm(l, 0);
    const Run r = hold_for(l, 0, kLb, 40);  // ~640 ms, LB still down

    CHECK(phone_is_ours(l, r.now));
}

void a_phone_late_in_a_long_latch_is_not_ours() {
    Latch l;
    arm(l, 0);
    const Run r = hold_for(l, 0, kLb, 300);  // ~4.8 s, LB still down: an incoming call, not the stop

    CHECK(r.held);
    CHECK(!phone_is_ours(l, r.now));
}

void lb_held_through_the_cap_opens_the_window_at_its_release() {
    Latch l;
    arm(l, 0);
    Run r = hold_for(l, 0, kLb, 700);  // ~11.2 s: capped at 10 s, LB still down
    const bool held_after_cap = r.held;
    const bool ours_before_release = phone_is_ours(l, r.now);

    r = hold_for(l, r.now, kNone, 1);
    const uint64_t released_at = r.now - kTickMs;

    CHECK(!held_after_cap);
    CHECK(l.phase == Phase::capped);
    CHECK(!ours_before_release);
    CHECK(phone_is_ours(l, released_at + kLateOpenWindowMs - 1));
    CHECK(!phone_is_ours(l, released_at + kLateOpenWindowMs));
}

void a_press_after_the_capped_release_makes_the_phone_the_users() {
    Latch l;
    arm(l, 0);
    Run r = hold_for(l, 0, kLb, 700);
    r = hold_for(l, r.now, kNone, 2);

    r = hold_for(l, r.now, kDpadUp, 1);

    CHECK(!phone_is_ours(l, r.now));
}

void the_latch_reports_each_watched_release() {
    Latch l;
    arm(l, 0);
    step(l, 0, kLb | kDpadLeft | 0x1000);

    step(l, 16, kLb);
    const uint16_t first = l.released_now;
    step(l, 32, kNone);
    const uint16_t second = l.released_now;
    step(l, 48, kNone);
    const uint16_t none = l.released_now;

    CHECK(first == kDpadLeft);
    CHECK(second == kLb);
    CHECK(none == 0);
}

void a_phone_is_ours_shortly_after_release_with_no_new_press() {
    Latch l;
    arm(l, 0);
    const Run r = hold_for(l, 0, kNone, kShutTicksAfterRelease + 1);
    const uint64_t released_at = l.ended_ms;

    const bool ours_soon = phone_is_ours(l, released_at + kLateOpenWindowMs - 1);
    const bool ours_later = phone_is_ours(l, released_at + kLateOpenWindowMs);

    CHECK(!r.held);
    CHECK(ours_soon);
    CHECK(!ours_later);
}

void a_dpad_up_press_after_release_opens_the_users_own_phone() {
    Latch l;
    arm(l, 0);
    Run r = hold_for(l, 0, kNone, kShutTicksAfterRelease + 1);

    r = hold_for(l, r.now, kDpadUp, 1);

    CHECK(!r.held);
    CHECK(!phone_is_ours(l, r.now));
}

void a_phone_is_not_ours_when_the_latch_was_never_armed() {
    Latch l;

    CHECK(!phone_is_ours(l, 100));
}

void the_closer_ignores_a_phone_that_is_not_ours() {
    Closer c;

    const CloseAct a = step(c, /*phone_up=*/true, /*ours=*/false);

    CHECK(a == CloseAct::none);
}

void the_closer_keeps_shut_then_clears_the_task_once_then_gives_up() {
    Closer c;
    int shut = 0, clears = 0, give_ups = 0, first_clear_tick = -1;

    for (int tick = 1; tick <= kShutTicksBeforeClear + kWaitTicksAfterClear + 20; ++tick) {
        const CloseAct a = step(c, /*phone_up=*/true, /*ours=*/tick == 1);
        shut += a == CloseAct::keep_shut;
        clears += a == CloseAct::clear_task;
        give_ups += a == CloseAct::give_up;
        if (a == CloseAct::clear_task && first_clear_tick < 0) first_clear_tick = tick;
    }

    CHECK(first_clear_tick == kShutTicksBeforeClear + 1);
    CHECK(clears == 1);
    CHECK(shut == kShutTicksBeforeClear + kWaitTicksAfterClear);
    CHECK(give_ups == 1);
}

void the_closer_keeps_going_once_engaged_after_the_window_closes() {
    Closer c;
    const CloseAct first = step(c, /*phone_up=*/true, /*ours=*/true);
    int clears = 0;

    for (int tick = 2; tick <= kShutTicksBeforeClear + 1; ++tick) clears += step(c, true, /*ours=*/false) == CloseAct::clear_task;

    CHECK(first == CloseAct::keep_shut);
    CHECK(clears == 1);
    CHECK(c.engaged);
}

void the_closer_stops_when_the_phone_closes() {
    Closer c;
    step(c, true, true);
    step(c, true, false);

    const CloseAct a = step(c, /*phone_up=*/false, /*ours=*/false);
    const CloseAct next_open_not_ours = step(c, true, false);

    CHECK(a == CloseAct::none);
    CHECK(next_open_not_ours == CloseAct::none);
    CHECK(!c.engaged);
}

}  // namespace

int main() {
    a_latch_never_armed_holds_nothing();
    the_stop_arms_the_latch_while_lb_is_down();
    any_dpad_bit_or_lb_keeps_the_latch_held();
    other_buttons_do_not_keep_the_latch_held();
    the_latch_holds_through_the_tail_then_lets_go();
    a_press_during_the_tail_starts_the_tail_again();
    the_cap_lets_go_while_lb_is_still_held();
    a_stop_stamped_after_the_ticks_clock_does_not_trip_the_cap();
    a_new_stop_arms_the_latch_again();
    a_phone_is_ours_just_after_the_stop();
    a_phone_late_in_a_long_latch_is_not_ours();
    lb_held_through_the_cap_opens_the_window_at_its_release();
    a_press_after_the_capped_release_makes_the_phone_the_users();
    the_latch_reports_each_watched_release();
    a_phone_is_ours_shortly_after_release_with_no_new_press();
    a_dpad_up_press_after_release_opens_the_users_own_phone();
    a_phone_is_not_ours_when_the_latch_was_never_armed();
    the_closer_ignores_a_phone_that_is_not_ours();
    the_closer_keeps_shut_then_clears_the_task_once_then_gives_up();
    the_closer_keeps_going_once_engaged_after_the_window_closes();
    the_closer_stops_when_the_phone_closes();
    if (g_fail) {
        std::printf("phone_latch_test: %d check(s) failed\n", g_fail);
        return 1;
    }
    std::printf("phone_latch_test: all checks passed\n");
    return 0;
}
