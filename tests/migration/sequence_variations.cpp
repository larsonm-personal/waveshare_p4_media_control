// Seeded trajectories supplement the hand-written sequence corpus. Feed
// identical interrupted, expired and coalesced observations to each worker.
#include "sequence_compare.h"
#include <random>
int main() {
    std::minstd_rand rng(1873);
    unsigned steps = 0;
    using av::Power;
    auto coin = [&] { return rng() % 2 != 0; };
    auto on = [&] { return coin() ? Power::on : Power::off; };
    for (unsigned i = 0; i < 1500; ++i) {
        const av::Policy options{
            {{0, false, true, 0, 0}}, unsigned(rng() % 500), 125, coin(), unsigned(rng() % 3 + 1)};
        av::Target target{coin() ? av::Goal::on : av::Goal::off, av::Goal(rng() % 3), "", {}};
        if (target.receiver == av::Goal::on && coin())
            target.input = "BD";
        if (target.tv == av::Goal::on && coin())
            target.tvInput = "HDMI1";
        if (coin())
            target.switches.before.push_back({1, false, coin(), 0, 0});
        if (coin())
            target.switches.afterRoute.push_back({1, true, coin(), unsigned(rng() % 250), 1});
        Sequence seq(options);
        av::Millis now = 5'000'000'000ULL;
        av::State seen;
        seen.switches.resize(2);
        try {
            av::Command waiting;
            seq.start(target, now, 2);
            for (unsigned j = 0; j < 28; ++j) {
                now += rng() % 174;
                auto at = now - (rng() % 4 == 0 ? rng() % 5200 : 0);
                if (coin())
                    seen.receiver.record(on(), at, now);
                if (coin())
                    seen.tv.record(on(), at, now);
                if (coin())
                    seen.input.record(coin() ? "BD" : "AUX", at, now);
                if (coin())
                    seen.tvSource.record({coin() ? "HDMI1" : "HDMI2"}, at, now);
                for (auto& sw : seen.switches)
                    if (coin())
                        sw.record(on(), at, now);
                if (coin())
                    waiting = {};
                if (j == 10 && coin())
                    seq.start(target, now, 2);
                const auto step = seq.poll(seen, now, coin() ? "mode" : "", waiting);
                ++steps;
                if (step.phase == av::Phase::send && coin())
                    waiting = step.command;
                if (step.phase == av::Phase::ready || step.phase == av::Phase::failed)
                    break;
            }
        } catch (const std::exception& e) {
            std::cerr << "trajectory " << i << " poll " << steps << " at " << now << " " << e.what() << '\n';
            return 1;
        }
    }
    std::cout << steps << " decisions agreed\n";
}
