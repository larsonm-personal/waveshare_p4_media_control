#include "sequence.h"
#include <iostream>
#include <stdexcept>

namespace {
using namespace av;
using P = Power;
#define CHECK(expr) do { if (!(expr)) throw std::runtime_error(#expr); } while (false)

const Target off{Goal::off, Goal::off, "", false};
const Target video{Goal::on, Goal::on, "HDMI1", true};
const Target music{Goal::on, Goal::off, "AUX", true};

void read(State& s, Millis t, P avr, P tv, P a, P b, const char* input = "HDMI1") {
    s.receiver.record(avr,t,t);
    s.tv.record(tv,t,t);
    s.subA.record(a,t,t);
    s.subB.record(b,t,t);
    s.input.record(input,t,t);
}

bool sends(Decision d, Device device, P power = P::unknown) {
    return d.phase == Phase::send && d.command.device == device && d.command.power == power;
}

void startup() {
    State s;
    CHECK(plan(video,s,0,{}).phase == Phase::missing);
    read(s,1,P::unknown,P::on,P::on,P::on);
    CHECK(plan(video,s,1,{}).phase == Phase::missing);
    CHECK(plan(video,s,1,{}).command.device == Device::receiver);
    read(s,10,P::off,P::off,P::off,P::on);
    CHECK(sends(plan(video,s,10,{}), Device::subB, P::off));
    read(s,20,P::off,P::off,P::off,P::unknown);
    CHECK(plan(video,s,20,{}).command.device == Device::subB);
    read(s,30,P::off,P::off,P::off,P::off);
    Sequence seq;
    seq.start(video,30);
    CHECK(sends(seq.poll(s,30),Device::receiver,P::on));
    CHECK(seq.poll(s,500).phase == Phase::confirming);
    read(s,1000,P::on,P::off,P::off,P::off,"AUX");
    CHECK(sends(seq.poll(s,1000),Device::tv,P::on));
    read(s,1100,P::on,P::on,P::off,P::off,"AUX");
    CHECK(sends(seq.poll(s,1100),Device::input));
    read(s,1300,P::on,P::on,P::off,P::off);
    CHECK(seq.poll(s,1300).remaining == 2700);
    CHECK(seq.poll(s,3999).phase == Phase::settling);
    CHECK(seq.poll(s,4000).phase == Phase::missing);
    read(s,4000,P::on,P::on,P::off,P::off);
    CHECK(sends(seq.poll(s,4000),Device::subA,P::on));
    read(s,4100,P::on,P::on,P::on,P::off);
    CHECK(sends(seq.poll(s,4100),Device::subB,P::on));
    read(s,4300,P::on,P::on,P::on,P::on);
    CHECK(seq.poll(s,4300).phase == Phase::ready);

    // The transition is over. Respect a subsequent physical remote change.
    read(s,4500,P::on,P::on,P::on,P::on,"AUX");
    CHECK(seq.poll(s,4500).phase == Phase::ready);
    CHECK(sends(plan(video,s,4500,{}),Device::input));
    CHECK(sends(plan(music,s,4500,{}),Device::tv,P::off));
    CHECK(plan({Goal::leave,Goal::leave,{},true},s,4500,{}).phase == Phase::ready);
    Timing linked;
    linked.linkedTv = true;
    CHECK(sends(plan(music,s,4500,linked),Device::subA,P::off));
    read(s,5000,P::on,P::on,P::off,P::off,"AUX");
    CHECK(plan(music,s,7999,linked).phase == Phase::lead);
    read(s,8000,P::on,P::on,P::off,P::off,"AUX");
    CHECK(sends(plan(music,s,8000,linked),Device::tv,P::off));
}

void shutdown() {
    Sequence seq;
    State s;
    read(s,1000,P::on,P::on,P::on,P::on);
    seq.start(off,1000);
    CHECK(sends(seq.poll(s,1000),Device::subA,P::off));
    read(s,2000,P::on,P::on,P::off,P::on);
    CHECK(sends(seq.poll(s,2000),Device::subB,P::off));
    read(s,5000,P::on,P::on,P::off,P::off);
    CHECK(seq.poll(s,5000).remaining == 3000);
    CHECK(!s.subB.record(P::on,4900,5100)); // Out of order
    CHECK(!s.subB.record(P::off,5000,5300)); // Duplicate
    CHECK(!s.subB.record(P::off,9000,5500)); // Future
    CHECK(seq.poll(s,7899).remaining == 101);

    Sequence cancelled = seq;
    cancelled.start(video,7900);
    CHECK(sends(cancelled.poll(s,7900),Device::subA,P::on));
    CHECK(cancelled.poll(s,8000).phase == Phase::confirming);
    CHECK(seq.poll(s,7999).remaining == 1);
    CHECK(seq.poll(s,8000).phase == Phase::missing);
    s.subA.record(P::off,8000,8000);
    CHECK(seq.poll(s,8000).command.device == Device::subB);
    read(s,8000,P::on,P::on,P::off,P::off);
    CHECK(sends(seq.poll(s,8000),Device::receiver,P::off));
    CHECK(seq.poll(s,8050).phase == Phase::confirming);
    read(s,8100,P::off,P::on,P::off,P::off);
    CHECK(sends(seq.poll(s,8100),Device::tv,P::off));
    read(s,8200,P::off,P::off,P::off,P::off);
    CHECK(seq.poll(s,8200).phase == Phase::ready);
}

void recheck() {
    State s;
    read(s,5000,P::on,P::on,P::off,P::off);
    read(s,7900,P::on,P::on,P::off,P::unknown);
    CHECK(plan(off,s,8000,{}).phase == Phase::missing);
    read(s,8100,P::on,P::on,P::off,P::off);
    CHECK(plan(off,s,8100,{}).remaining == 3000);
    read(s,11100,P::on,P::on,P::off,P::on);
    CHECK(sends(plan(off,s,11100,{}),Device::subB,P::off));
    read(s,12000,P::on,P::on,P::off,P::off);
    CHECK(plan(off,s,14999,{}).remaining == 1);
    // Only B goes stale. A cannot replace it. Recovery starts a new interval.
    s.subA.record(P::off,16999,16999);
    s.receiver.record(P::on,16999,16999);
    CHECK(plan(off,s,17000,{}).phase == Phase::missing);
    read(s,18000,P::on,P::on,P::off,P::off);
    CHECK(plan(off,s,18000,{}).remaining == 3000);
    Sequence restarted;
    restarted.start(off,19000);
    CHECK(restarted.poll(s,19000).remaining == 2000);
    Timing immediate{0,0};
    CHECK(sends(plan(off,s,18000,immediate),Device::receiver,P::off));
    read(s,21000,P::on,P::on,P::off,P::off);
    CHECK(sends(restarted.poll(s,21000),Device::receiver,P::off));
}

void delayedReads() {
    State s;
    read(s,100,P::on,P::on,P::off,P::on);
    // The request started at 1 s but did not confirm off until 3 s.
    CHECK(s.subB.record(P::off,1000,3000));
    CHECK(s.subB.since() == 3000);
    read(s,4000,P::on,P::on,P::off,P::off);
    CHECK(plan(off,s,4000,{}).remaining == 2000);
    CHECK(plan(off,s,5999,{}).remaining == 1);
    read(s,6000,P::on,P::on,P::off,P::off);
    CHECK(sends(plan(off,s,6000,{}),Device::receiver,P::off));
    CHECK(!s.subB.record(P::off,7000,13000));
    CHECK(s.subB.at(13000) == P::unknown);
    CHECK(s.subB.record(P::off,12500,13000));
    CHECK(s.subB.since() == 13000);
}

void sceneDeadline() {
    // Each change takes exactly one timeout. Both plugs were left on.
    Timing timing{0, 0, 125, false, 1};
    Sequence seq(timing);
    State s;
    seq.start(video, 0, 2);
    read(s,0,P::off,P::off,P::on,P::on);
    CHECK(sends(seq.poll(s,0),Device::subA,P::off));
    read(s,125,P::off,P::off,P::off,P::on);
    CHECK(sends(seq.poll(s,125),Device::subB,P::off));
    read(s,250,P::off,P::off,P::off,P::off);
    CHECK(sends(seq.poll(s,250),Device::receiver,P::on));
    read(s,375,P::on,P::off,P::off,P::off,"AUX");
    CHECK(sends(seq.poll(s,375),Device::tv,P::on));
    read(s,500,P::on,P::on,P::off,P::off,"AUX");
    CHECK(sends(seq.poll(s,500),Device::input));
    read(s,625,P::on,P::on,P::off,P::off);
    CHECK(sends(seq.poll(s,625),Device::subA,P::on));
    read(s,750,P::on,P::on,P::on,P::off);
    CHECK(sends(seq.poll(s,750),Device::subB,P::on));
    read(s,875,P::on,P::on,P::on,P::on);
    CHECK(sends(seq.poll(s,875,"mode"),Device::audio));
    CHECK(sends(seq.poll(s,1000,"compression"),Device::audio));
    auto changed = seq;
    CHECK(seq.poll(s,1125).phase == Phase::ready);
    // A moving target cannot keep starting new actions indefinitely.
    CHECK(changed.poll(s,1125,"mode").phase == Phase::failed);
    CHECK(changed.status().command.device == Device::none);
}

void retries() {
    Timing timing;
    timing.onDelay = 0; // Exercise retry cancellation independently of receiver startup.
    timing.maxAttempts = 2;
    timing.timeout = 500;
    Sequence worker(timing);
    State s;
    read(s,0,P::on,P::on,P::off,P::on);
    worker.start(off,0);
    CHECK(sends(worker.poll(s,0),Device::subB,P::off));
    CHECK(worker.poll(s,499).phase == Phase::confirming);

    // A late confirmation at the timeout wins over another command.
    auto late = worker;
    auto confirmed = s;
    read(confirmed,500,P::on,P::on,P::off,P::off);
    CHECK(late.poll(confirmed,500).phase == Phase::lead);

    read(s,500,P::on,P::on,P::off,P::on);
    CHECK(sends(worker.poll(s,500),Device::subB,P::off));
    CHECK(worker.poll(s,500).phase == Phase::confirming);
    CHECK(worker.status().attempt == 2);

    // Changing the target discards the shutdown and its retry timer.
    auto changed = worker;
    changed.start(video,600);
    CHECK(sends(changed.poll(s,600),Device::subA,P::on));
    read(s,1000,P::on,P::on,P::on,P::on);
    CHECK(changed.poll(s,1000).phase == Phase::ready);
    read(s,1001,P::on,P::on,P::off,P::on);
    CHECK(worker.poll(s,1001).phase == Phase::failed);
    CHECK(worker.status().command.device == Device::subB);
    read(s,1100,P::on,P::on,P::off,P::off);
    CHECK(worker.poll(s,4100).phase == Phase::failed);
    worker.start(off,4100);
    read(s,4100,P::on,P::on,P::off,P::off);
    CHECK(sends(worker.poll(s,4100),Device::receiver,P::off));

    // Audio waits for the route, and each new setting gets its own budget.
    worker.start(video,4200);
    read(s,4200,P::on,P::on,P::on,P::on,"AUX");
    CHECK(sends(worker.poll(s,4200,"mode"),Device::input));
    read(s,4300,P::on,P::on,P::on,P::on);
    CHECK(sends(worker.poll(s,4300,"mode"),Device::audio));
    CHECK(worker.poll(s,4800,"mode").attempt == 2);
    CHECK(worker.poll(s,5300,"compression").attempt == 1);
    CHECK(worker.poll(s,5800,"compression").attempt == 2);
    CHECK(worker.poll(s,6300,"compression").phase == Phase::failed);
    CHECK(worker.poll(s,6301).phase == Phase::failed);
}
} // namespace

int main() {
    try {
        startup();
        shutdown();
        recheck();
        delayedReads();
        sceneDeadline();
        retries();
    } catch (const std::exception& e) {
        std::cerr << "Sequence check failed: " << e.what() << '\n';
        return 1;
    }
}
