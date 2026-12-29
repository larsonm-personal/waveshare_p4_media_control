#include "sequence.h"
#include <iostream>
#include <stdexcept>
#ifdef SEQUENCE_TEST_ADAPTER
#include SEQUENCE_TEST_ADAPTER
#endif

namespace {
using namespace av;
using P = Power;
#define CHECK(expr)                                                                                          \
    do {                                                                                                     \
        if (!(expr))                                                                                         \
            throw std::runtime_error(#expr);                                                                 \
    } while (false)

const switch_plan::Targets quiet{{0, false, true, 0, 0}, {1, false, true, 0, 0}};
const Policy stock{quiet, 3000};
const Target off{Goal::off, Goal::off, "", {quiet, {}}};
Target movie(unsigned wait) {
    return {Goal::on, Goal::on, "HDMI1", {{}, {{0, true, true, wait, 1}, {1, true, true, wait, 1}}}};
}
const Target video = movie(3000);
const Target music{Goal::on, Goal::off, "AUX", video.switches};
const Command pendingB{Device::outlet, P::off, {}, {}, 1};

bool isOutlet(const Decision& d, std::size_t slot) {
    return d.command.device == Device::outlet && d.command.slot == slot;
}
bool sendsOutlet(const Decision& d, std::size_t slot, P power) {
    return d.phase == Phase::send && isOutlet(d, slot) && d.command.power == power;
}

void read(State& s, Millis t, P avr, P tv, P a, P b, const char* input = "HDMI1") {
    s.receiver.record(avr, t, t);
    s.tv.record(tv, t, t);
    s.switches.resize(2);
    s.switches[0].record(a, t, t);
    s.switches[1].record(b, t, t);
    s.input.record(input, t, t);
}

bool sends(const Decision& d, Device device, P power = P::unknown) {
    return d.phase == Phase::send && d.command.device == device && d.command.power == power;
}

void tvInputFeedback() {
    auto target = movie(0);
    target.tvInput = "HDMI2";
    Policy timing;
    timing.timeout = 500;
    timing.maxAttempts = 2;
    Sequence worker(timing);
    State state;
    read(state, 0, P::on, P::on, P::on, P::on);
    worker.start(target, 0);
    CHECK(worker.poll(state, 0).command.device == Device::tvInput);
    state.tvSource.record({"HDMI1"}, 100, 100);
    CHECK(worker.poll(state, 100).phase == Phase::missing);
    state.tvSource.record({{}, true}, 500, 500);
    CHECK(worker.poll(state, 500).attempt == 2);
    state.tvSource.record({"HDMI2"}, 750, 750);
    CHECK(worker.poll(state, 750).phase == Phase::ready);

    // A matching but expired port cannot release the after-route task.
    read(state, 5750, P::on, P::on, P::off, P::on);
    worker.start(target, 5750);
    CHECK(worker.poll(state, 5750, "Compression").phase == Phase::missing);
    CHECK(worker.poll(state, 6250).attempt == 2);
    CHECK(worker.poll(state, 6750).phase == Phase::failed);
    CHECK(worker.status().command.device == Device::tvInput);
    state.tvSource.record({"HDMI2"}, 6900, 6900);
    CHECK(worker.poll(state, 6900).phase == Phase::failed);
    worker.start(target, 7000);
    CHECK(sendsOutlet(worker.poll(state, 7000), 0, P::on));
}

void startup() {
    State s;
    CHECK(plan(video, s, 0, stock).phase == Phase::missing);
    read(s, 1, P::unknown, P::on, P::on, P::on);
    CHECK(plan(video, s, 1, stock).phase == Phase::missing);
    CHECK(plan(video, s, 1, stock).command.device == Device::receiver);
    read(s, 10, P::off, P::off, P::off, P::on);
    CHECK(sendsOutlet(plan(video, s, 10, stock), 1, P::off));
    read(s, 20, P::off, P::off, P::off, P::unknown);
    CHECK(isOutlet(plan(video, s, 20, stock), 1));
    read(s, 30, P::off, P::off, P::off, P::off);
    Sequence seq(stock);
    seq.start(video, 30);
    CHECK(sends(seq.poll(s, 30), Device::receiver, P::on));
    CHECK(seq.poll(s, 500).phase == Phase::confirming);
    read(s, 1000, P::on, P::off, P::off, P::off, "AUX");
    CHECK(sends(seq.poll(s, 1000), Device::tv, P::on));
    read(s, 1100, P::on, P::on, P::off, P::off, "AUX");
    CHECK(sends(seq.poll(s, 1100), Device::input));
    read(s, 1300, P::on, P::on, P::off, P::off);
    CHECK(seq.poll(s, 1300).remaining == 2700);
    CHECK(seq.poll(s, 3999).phase == Phase::settling);
    CHECK(seq.poll(s, 4000).phase == Phase::missing);
    read(s, 4000, P::on, P::on, P::off, P::off);
    CHECK(sendsOutlet(seq.poll(s, 4000), 0, P::on));
    read(s, 4100, P::on, P::on, P::on, P::off);
    CHECK(sendsOutlet(seq.poll(s, 4100), 1, P::on));
    read(s, 4300, P::on, P::on, P::on, P::on);
    CHECK(seq.poll(s, 4300).phase == Phase::ready);

    // The transition is over. Respect a subsequent physical remote change.
    read(s, 4500, P::on, P::on, P::on, P::on, "AUX");
    CHECK(seq.poll(s, 4500).phase == Phase::ready);
    CHECK(sends(plan(video, s, 4500, stock), Device::input));
    CHECK(sends(plan(music, s, 4500, stock), Device::tv, P::off));
    CHECK(plan({Goal::leave, Goal::leave, {}, {}}, s, 4500, stock).phase == Phase::ready);
    Policy linked = stock;
    linked.linkedTv = true;
    CHECK(sendsOutlet(plan(music, s, 4500, linked), 0, P::off));
    read(s, 5000, P::on, P::on, P::off, P::off, "AUX");
    CHECK(plan(music, s, 7999, linked).phase == Phase::lead);
    read(s, 8000, P::on, P::on, P::off, P::off, "AUX");
    CHECK(sends(plan(music, s, 8000, linked), Device::tv, P::off));
}

void tvPower() {
    Policy linked = stock;
    linked.linkedTv = true;
    State s;
    read(s, 0, P::off, P::off, P::off, P::off);
    CHECK(sends(plan(video, s, 0, linked), Device::tv, P::on));
    // The TV answers before an earlier receiver poll. Do not issue a
    // redundant wake or trust the old input while the power settles.
    s.tv.record(P::on, 100, 150);
    s.receiver.record(P::off, 125, 160);
    const auto power = plan(video, s, 160, linked);
    CHECK(power.phase == Phase::missing && power.command.device == Device::receiver);
    s.receiver.record(P::on, 175, 200);
    s.input.record("AUX", 125, 210);
    const auto route = plan(video, s, 210, linked);
    CHECK(route.phase == Phase::missing && route.command.device == Device::input);
    read(s, 250, P::on, P::on, P::off, P::off);
    CHECK(plan(video, s, 250, linked).remaining == 2950);

    // Even if power stays on while the TV changes, its previous route is stale.
    read(s, 500, P::on, P::on, P::off, P::off, "AUX");
    Sequence seq(linked);
    seq.start(music, 500);
    const auto lead = seq.poll(s, 500);
    CHECK(lead.phase == Phase::lead && lead.command.device == Device::tv && lead.command.power == P::off);
    read(s, 3000, P::on, P::on, P::off, P::off, "AUX");
    const auto offRequest = seq.poll(s, 3000);
    CHECK(sends(offRequest, Device::tv, P::off) && offRequest.attempt == 1);
    s.tv.record(P::off, 3100, 3200);
    s.receiver.record(P::on, 3200, 3250);
    s.input.record("AUX", 3150, 3300);
    CHECK(seq.poll(s, 3300).phase == Phase::missing && seq.status().command.device == Device::input);
    read(s, 3400, P::on, P::off, P::off, P::off, "AUX");
    CHECK(seq.poll(s, 3400).remaining == 2800);
    read(s, 6200, P::on, P::off, P::off, P::off, "AUX");
    CHECK(sendsOutlet(seq.poll(s, 6200), 0, P::on));
}

void shutdown() {
    Sequence seq(stock);
    State s;
    read(s, 1000, P::on, P::on, P::on, P::on);
    seq.start(off, 1000);
    CHECK(sendsOutlet(seq.poll(s, 1000), 0, P::off));
    read(s, 2000, P::on, P::on, P::off, P::on);
    CHECK(sendsOutlet(seq.poll(s, 2000), 1, P::off));
    read(s, 5000, P::on, P::on, P::off, P::off);
    CHECK(seq.poll(s, 5000).remaining == 3000);
    CHECK(!s.switches[1].record(P::on, 4900, 5100));  // Out of order
    CHECK(!s.switches[1].record(P::off, 5000, 5300)); // Duplicate
    CHECK(!s.switches[1].record(P::off, 9000, 5500)); // Future
    CHECK(seq.poll(s, 7899).remaining == 101);

    Sequence cancelled = seq;
    cancelled.start(video, 7900);
    CHECK(sendsOutlet(cancelled.poll(s, 7900), 0, P::on));
    CHECK(cancelled.poll(s, 8000).phase == Phase::confirming);
    CHECK(seq.poll(s, 7999).remaining == 1);
    CHECK(seq.poll(s, 8000).phase == Phase::missing);
    s.switches[0].record(P::off, 8000, 8000);
    CHECK(isOutlet(seq.poll(s, 8000), 1));
    read(s, 8000, P::on, P::on, P::off, P::off);
    CHECK(sends(seq.poll(s, 8000), Device::receiver, P::off));
    CHECK(seq.poll(s, 8050).phase == Phase::confirming);
    read(s, 8100, P::off, P::on, P::off, P::off);
    CHECK(sends(seq.poll(s, 8100), Device::tv, P::off));
    read(s, 8200, P::off, P::off, P::off, P::off);
    CHECK(seq.poll(s, 8200).phase == Phase::ready);
}

void recheck() {
    State s;
    read(s, 5000, P::on, P::on, P::off, P::off);
    read(s, 7900, P::on, P::on, P::off, P::unknown);
    CHECK(plan(off, s, 8000, stock).phase == Phase::missing);
    read(s, 8100, P::on, P::on, P::off, P::off);
    CHECK(plan(off, s, 8100, stock).remaining == 3000);
    read(s, 11100, P::on, P::on, P::off, P::on);
    CHECK(sendsOutlet(plan(off, s, 11100, stock), 1, P::off));
    read(s, 12000, P::on, P::on, P::off, P::off);
    CHECK(plan(off, s, 14999, stock).remaining == 1);
    // Only B goes stale. A cannot replace it. Recovery starts a new interval.
    s.switches[0].record(P::off, 16999, 16999);
    s.receiver.record(P::on, 16999, 16999);
    CHECK(plan(off, s, 17000, stock).phase == Phase::missing);
    read(s, 18000, P::on, P::on, P::off, P::off);
    CHECK(plan(off, s, 18000, stock).remaining == 3000);
    Sequence restarted(stock);
    restarted.start(off, 19000);
    CHECK(restarted.poll(s, 19000).remaining == 2000);
    Policy immediate{quiet, 0};
    CHECK(sends(plan(off, s, 18000, immediate), Device::receiver, P::off));
    read(s, 21000, P::on, P::on, P::off, P::off);
    CHECK(sends(restarted.poll(s, 21000), Device::receiver, P::off));
}

void delayedReads() {
    State s;
    read(s, 100, P::on, P::on, P::off, P::on);
    // The request started at 1 s but did not confirm off until 3 s.
    CHECK(s.switches[1].record(P::off, 1000, 3000));
    CHECK(s.switches[1].since() == 3000);
    read(s, 4000, P::on, P::on, P::off, P::off);
    CHECK(plan(off, s, 4000, stock).remaining == 2000);
    CHECK(plan(off, s, 5999, stock).remaining == 1);
    read(s, 6000, P::on, P::on, P::off, P::off);
    CHECK(sends(plan(off, s, 6000, stock), Device::receiver, P::off));
    CHECK(!s.switches[1].record(P::off, 7000, 13000));
    CHECK(s.switches[1].at(13000) == P::unknown);
    CHECK(s.switches[1].record(P::off, 12500, 13000));
    CHECK(s.switches[1].since() == 13000);
}

void sceneDeadline() {
    // Each change takes exactly one timeout. Both plugs were left on.
    Policy timing{quiet, 0, 125, false, 1};
    Sequence seq(timing);
    State s;
    seq.start(movie(0), 0, 2);
    read(s, 0, P::off, P::off, P::on, P::on);
    CHECK(sendsOutlet(seq.poll(s, 0), 0, P::off));
    read(s, 125, P::off, P::off, P::off, P::on);
    CHECK(sendsOutlet(seq.poll(s, 125), 1, P::off));
    read(s, 250, P::off, P::off, P::off, P::off);
    CHECK(sends(seq.poll(s, 250), Device::receiver, P::on));
    read(s, 375, P::on, P::off, P::off, P::off, "AUX");
    CHECK(sends(seq.poll(s, 375), Device::tv, P::on));
    read(s, 500, P::on, P::on, P::off, P::off, "AUX");
    CHECK(sends(seq.poll(s, 500), Device::input));
    read(s, 625, P::on, P::on, P::off, P::off);
    CHECK(sendsOutlet(seq.poll(s, 625), 0, P::on));
    read(s, 750, P::on, P::on, P::on, P::off);
    CHECK(sendsOutlet(seq.poll(s, 750), 1, P::on));
    read(s, 875, P::on, P::on, P::on, P::on);
    CHECK(sends(seq.poll(s, 875, "mode"), Device::audio));
    CHECK(sends(seq.poll(s, 1000, "compression"), Device::audio));
    auto changed = seq;
    CHECK(seq.poll(s, 1125).phase == Phase::ready);
    // A moving target cannot keep starting new actions indefinitely.
    CHECK(changed.poll(s, 1125, "mode").phase == Phase::failed);
    CHECK(changed.status().command.device == Device::none);
}

void replacement() {
    Sequence seq({quiet, 0, 250, false, 2});
    State s;
    read(s, 0, P::on, P::on, P::on, P::on);
    seq.start({Goal::on, Goal::on, "AUX", video.switches}, 0);
    CHECK(sends(seq.poll(s, 0), Device::input));

    // The old reading still matches the new selection. The accepted AUX
    // request could change that, so don't report ready or issue another write.
    seq.start(video, 100);
    const auto waiting = seq.poll(s, 100, {}, {Device::input});
    CHECK(waiting.phase == Phase::finishing && waiting.remaining == 500 && waiting.attempt == 1);
    CHECK(seq.poll(s, 350, {}, {Device::input}).phase == Phase::finishing && seq.status().attempt == 2);
    auto lost = seq;
    CHECK(lost.poll(s, 600, {}, {Device::input}).phase == Phase::failed);
    CHECK(lost.status().command.device == Device::input);
    read(s, 600, P::on, P::on, P::on, P::on, "AUX");
    CHECK(lost.poll(s, 601).phase == Phase::failed); // No replay after timeout.

    // Feedback at the deadline wins. Give the correction its own full budget.
    const auto fix = seq.poll(s, 600);
    CHECK(sends(fix, Device::input) && fix.command.input == "HDMI1" && fix.attempt == 1);
    CHECK(seq.poll(s, 725, {}, {Device::input}).phase == Phase::confirming);
    read(s, 850, P::on, P::on, P::on, P::on);
    CHECK(seq.poll(s, 850).phase == Phase::ready);
    read(s, 900, P::on, P::on, P::on, P::on, "AUX");
    CHECK(seq.poll(s, 900).phase == Phase::ready); // A later remote is independent.
}

void missingDuringWrite() {
    State s;
    Sequence seq({quiet, 0, 1000, false, 1});
    seq.start(video, 0);
    for (Millis t = 0; t < 1000; t += 125) {
        const bool missing = t % 250 != 0;
        read(s, t, missing ? P::unknown : P::on, P::on, P::on, P::on, "AUX");
        const auto step = seq.poll(s, t);
        CHECK(step.attempt == 1);
        if (!t)
            CHECK(sends(step, Device::input));
        else
            CHECK(step.phase == (missing ? Phase::missing : Phase::confirming));
    }
    read(s, 1000, P::on, P::on, P::on, P::on, "AUX");
    CHECK(seq.poll(s, 1000).phase == Phase::failed);
    CHECK(seq.status().command.device == Device::input);
    seq.start(video, 1000);
    CHECK(sends(seq.poll(s, 1000), Device::input) && seq.status().attempt == 1);

    // A retry can become due during a gap. Wait for the route to be known.
    Sequence retry({quiet, 0, 250, false, 2});
    retry.start(video, 1000);
    CHECK(sends(retry.poll(s, 1000), Device::input));
    read(s, 1250, P::unknown, P::on, P::on, P::on, "AUX");
    CHECK(retry.poll(s, 1250).phase == Phase::missing);
    read(s, 1375, P::on, P::on, P::on, P::on, "AUX");
    CHECK(sends(retry.poll(s, 1375), Device::input) && retry.status().attempt == 2);
    CHECK(retry.poll(s, 1625).phase == Phase::failed);
}

void freshRetry() {
    Sequence seq({{}, 0, 250, false, 2});
    State s;
    read(s, 0, P::on, P::on, P::on, P::on, "AUX");
    seq.start(video, 0);
    CHECK(sends(seq.poll(s, 0), Device::input));
    CHECK(seq.poll(s, 250).phase == Phase::missing);
    read(s, 260, P::on, P::on, P::on, P::on);
    CHECK(seq.poll(s, 260).phase == Phase::ready);

    seq.start(video, 300, 1);
    CHECK(sends(seq.poll(s, 300, "compression"), Device::audio));
    CHECK(seq.poll(s, 550, "compression").phase == Phase::missing);
    read(s, 560, P::on, P::on, P::on, P::on);
    CHECK(sends(seq.poll(s, 560, "compression"), Device::audio) && seq.status().attempt == 2);
    CHECK(seq.poll(s, 810, "compression").phase == Phase::failed);

    // A route gap hides the audio check. It cannot grant another write.
    seq.start(video, 900, 1);
    read(s, 900, P::on, P::on, P::on, P::on);
    CHECK(sends(seq.poll(s, 900, "compression"), Device::audio));
    read(s, 1150, P::on, P::on, P::on, P::on, "");
    CHECK(seq.poll(s, 1150, "compression").phase == Phase::missing);
    read(s, 1160, P::on, P::on, P::on, P::on);
    CHECK(sends(seq.poll(s, 1160, "compression"), Device::audio) && seq.status().attempt == 2);
    CHECK(seq.poll(s, 1410, "compression").phase == Phase::failed);
}

void outstandingWrite() {
    State s;
    Sequence seq({quiet, 0, 500, false, 2});
    seq.start(off, 0);
    read(s, 0, P::on, P::on, P::off, P::on);
    CHECK(sendsOutlet(seq.poll(s, 0), 1, P::off));
    read(s, 125, P::on, P::on, P::on, P::on);
    const auto wait = seq.poll(s, 125, {}, pendingB);
    CHECK(wait.phase == Phase::confirming && isOutlet(wait, 1));
    CHECK(wait.remaining == 875 && wait.attempt == 1);
    auto stuck = seq;
    read(s, 250, P::off, P::off, P::off, P::off);
    CHECK(stuck.poll(s, 250, {}, pendingB).phase == Phase::confirming);
    CHECK(stuck.poll(s, 499, {}, pendingB).attempt == 1);
    CHECK(stuck.poll(s, 500, {}, pendingB).phase == Phase::confirming && stuck.status().attempt == 2);
    CHECK(stuck.poll(s, 1000, {}, pendingB).phase == Phase::failed && stuck.status().attempt == 2);
    CHECK(stuck.poll(s, 1001).phase == Phase::failed);
    read(s, 1000, P::on, P::on, P::on, P::off);
    CHECK(sendsOutlet(seq.poll(s, 1000), 0, P::off));
    CHECK(seq.status().attempt == 1);

    // The third read finally reports On. Correct it within attempt 3, without
    // resurrecting the intervals already spent waiting for confirmation.
    Sequence late({quiet, 0, 500, false, 3});
    late.start(off, 1100);
    read(s, 1100, P::on, P::off, P::off, P::on);
    CHECK(sendsOutlet(late.poll(s, 1100), 1, P::off));
    CHECK(late.poll(s, 1600, {}, pendingB).attempt == 2);
    CHECK(late.poll(s, 2100, {}, pendingB).attempt == 3);
    read(s, 2125, P::on, P::off, P::off, P::on);
    CHECK(sendsOutlet(late.poll(s, 2125), 1, P::off) && late.status().attempt == 3);
    CHECK(late.poll(s, 2625).phase == Phase::failed);
}

void separateSwitchBudgets() {
    // The second guarded switch is slot 2. Slot 1 belongs to a lamp.
    const switch_plan::Targets guard{{0, false, true, 0, 0}, {2, false, true, 0, 0}};
    Sequence seq({guard, 100, 200, false, 2});
    const Target stop{Goal::off, Goal::leave, "", {guard, {}}};
    State s;
    s.receiver.record(P::on, 0, 0);
    s.switches.resize(3);
    s.switches[0].record(P::off, 0, 0);
    s.switches[2].record(P::on, 0, 0);
    seq.start(stop, 0);
    CHECK(sendsOutlet(seq.poll(s, 0), 2, P::off));
    // Another outlet cycles while waiting. Neither its correction nor a
    // late lamp reply can restart or confirm the request for slot 2.
    s.switches[0].record(P::on, 100, 100);
    CHECK(sendsOutlet(seq.poll(s, 100), 0, P::off) && seq.status().attempt == 1);
    s.switches[0].record(P::off, 200, 200);
    s.switches[1].record(P::off, 200, 200);
    CHECK(seq.poll(s, 200).phase == Phase::missing && isOutlet(seq.status(), 2));
    s.switches[2].record(P::on, 199, 200); // Started before the retry, delivered at the deadline.
    CHECK(seq.poll(s, 200).phase == Phase::missing);
    s.switches[2].record(P::on, 200, 200);
    CHECK(sendsOutlet(seq.poll(s, 200), 2, P::off) && seq.status().attempt == 2);
    auto lost = seq;
    CHECK(lost.poll(s, 400).phase == Phase::failed && isOutlet(lost.status(), 2));
    s.switches[2].record(P::off, 400, 400);
    CHECK(seq.poll(s, 400).phase == Phase::lead);

    // Slot 2's cached off report predates the guard deadline.
    s.switches[0].record(P::off, 500, 500);
    CHECK(seq.poll(s, 500).phase == Phase::missing && isOutlet(seq.status(), 2));
    CHECK(seq.poll(s, 700).attempt == 2);
    auto stale = seq;
    CHECK(stale.poll(s, 900).phase == Phase::failed && isOutlet(stale.status(), 2));
    s.switches[2].record(P::on, 800, 800);
    CHECK(sendsOutlet(seq.poll(s, 800), 2, P::off));
    s.switches[2].record(P::off, 900, 900);
    CHECK(seq.poll(s, 900).remaining == 100);
    for (auto slot : {0, 2})
        s.switches[slot].record(P::off, 1000, 1000);
    CHECK(sends(seq.poll(s, 1000), Device::receiver, P::off));
}

void switchPhases() {
    State s;
    s.switches.resize(2);
    s.switches[0].record(P::on, 0, 0);
    s.switches[1].record(P::off, 0, 0);
    Sequence seq({{}, 0, 125, false, 1});
    Target only;
    only.switches.before = {{0, false, false, 0, 0}};
    only.switches.afterRoute = {{1, true, true, 0, 1}};
    seq.start(only, 0);
    CHECK(sendsOutlet(seq.poll(s, 0), 0, P::off));
    CHECK(seq.poll(s, 125).phase == Phase::skipped && isOutlet(seq.status(), 0));
    CHECK(sendsOutlet(seq.poll(s, 250), 1, P::on));
    s.switches[1].record(P::on, 375, 375);
    CHECK(seq.poll(s, 375).phase == Phase::ready);

    // A one-time entry action can be reversed after routing without looping.
    only.switches.afterRoute = {{0, true, true, 0, 1}};
    seq.start(only, 500);
    CHECK(sendsOutlet(seq.poll(s, 500), 0, P::off));
    s.switches[0].record(P::off, 625, 625);
    CHECK(sendsOutlet(seq.poll(s, 625), 0, P::on));
    s.switches[0].record(P::on, 750, 750);
    CHECK(seq.poll(s, 750).phase == Phase::ready);
}

void retries() {
    Policy timing = stock;
    timing.maxAttempts = 2;
    timing.timeout = 500;
    Sequence worker(timing);
    State s;
    read(s, 0, P::on, P::on, P::off, P::on);
    worker.start(off, 0);
    CHECK(sendsOutlet(worker.poll(s, 0), 1, P::off));
    CHECK(worker.poll(s, 499).phase == Phase::confirming);

    // A late confirmation at the timeout wins over another command.
    auto late = worker;
    auto confirmed = s;
    read(confirmed, 500, P::on, P::on, P::off, P::off);
    CHECK(late.poll(confirmed, 500).phase == Phase::lead);

    read(s, 500, P::on, P::on, P::off, P::on);
    CHECK(sendsOutlet(worker.poll(s, 500), 1, P::off));
    CHECK(worker.poll(s, 500).phase == Phase::confirming);
    CHECK(worker.status().attempt == 2);

    // Changing the target discards the shutdown and its retry timer.
    auto changed = worker;
    changed.start(movie(0), 600);
    CHECK(sendsOutlet(changed.poll(s, 600), 0, P::on));
    read(s, 1000, P::on, P::on, P::on, P::on);
    CHECK(changed.poll(s, 1000).phase == Phase::ready);
    read(s, 1001, P::on, P::on, P::off, P::on);
    CHECK(worker.poll(s, 1001).phase == Phase::failed);
    CHECK(isOutlet(worker.status(), 1));
    read(s, 1100, P::on, P::on, P::off, P::off);
    CHECK(worker.poll(s, 4100).phase == Phase::failed);
    worker.start(off, 4100);
    read(s, 4100, P::on, P::on, P::off, P::off);
    CHECK(sends(worker.poll(s, 4100), Device::receiver, P::off));

    // Audio waits for the route, and each new setting gets its own budget.
    worker.start(video, 4200);
    read(s, 4200, P::on, P::on, P::on, P::on, "AUX");
    CHECK(sends(worker.poll(s, 4200, "mode"), Device::input));
    read(s, 4300, P::on, P::on, P::on, P::on);
    CHECK(sends(worker.poll(s, 4300, "mode"), Device::audio));
    CHECK(worker.poll(s, 4800, "mode").attempt == 2);
    CHECK(worker.poll(s, 5300, "compression").attempt == 1);
    CHECK(worker.poll(s, 5800, "compression").attempt == 2);
    CHECK(worker.poll(s, 6300, "compression").phase == Phase::failed);
    CHECK(worker.poll(s, 6301).phase == Phase::failed);
}
} // namespace

int main() {
    try {
        tvInputFeedback();
        startup();
        tvPower();
        shutdown();
        recheck();
        delayedReads();
        sceneDeadline();
        replacement();
        missingDuringWrite();
        freshRetry();
        outstandingWrite();
        separateSwitchBudgets();
        switchPhases();
        retries();
    } catch (const std::exception& e) {
        std::cerr << "Sequence check failed: " << e.what() << '\n';
        return 1;
    }
}
