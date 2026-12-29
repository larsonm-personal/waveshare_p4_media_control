// The same cases run against the actual import on both linked targets.
#include <puck_session.hpp>
#include <array>
#include <cstdio>
#include <memory>
#include <string>
#ifndef ESP_PLATFORM
#include <algorithm>
#include <numeric>
#include <chrono>
#endif

namespace {
using namespace puck::abi;
using namespace denon;
#define CHECK(x)                                                                                             \
    do {                                                                                                     \
        if (!(x))                                                                                            \
            return __LINE__;                                                                                 \
    } while (false)

int compare(Session& session, Reading* current, const Reading* previous) {
    const std::array<Command, 10> commands{
        Power::on,        Input::bluRay,  SoundMode::stereo, Compression::automatic, DynamicVolume::light,
        SetVolume{-40.5}, SetMute{false}, SetLoudness{true}, SetDynamicEq{false},    MenuKey::enter};
    std::array<PkOption, 10> options{};
    for (size_t i = 0; i < options.size() - 1; ++i)
        options[i] = option(commands[i]);
    options.back() = {token("select"), PK_PROP_KEY, 0};
    options[1].token = token("bD");
    Evaluation<10> results;
    CHECK(evaluate(session, current, previous, options, results) == PK_STATUS_OK);
    CHECK(results.facts.count == 10);
    CHECK(results.facts.readable == uint32_t(current && canReadSignal(current->zone)));
    CHECK(results.facts.same_source ==
          uint32_t(previous && current && sameSignalSource(previous->zone, current->zone)));
    CHECK(results.facts.same_control ==
          uint32_t(previous && current && sameControlState(previous->zone, current->zone)));
    CHECK(view(results.verdicts[1].canonical) == "Blu-ray");
    for (size_t i = 0; i < options.size(); ++i) {
        const auto& verdict = results.verdicts[i];
        CHECK(verdict.known == 1);
        const auto direct = current ? matches(*current, commands[i]) : std::optional<bool>();
        CHECK(verdict.matched == tri(direct));
        if (i == 3 && current) {
            const char* reason = compressionBlock(*current, Compression::automatic);
            CHECK(view(verdict.blocked) == (reason ? reason : ""));
        }
    }
    return 0;
}

int cases(Session& session) {
    Reading r{{Power::on, "BD", -40.5, false, "Stereo"}, Signal{}};
    auto& signal = *r.signal;
    signal.codec = "Dolby Digital";
    signal.compression = Compression::automatic;
    signal.dynamicVolume = DynamicVolume::heavy;
    signal.dynamicEq = false;
    signal.loudness = true;
    const Reading before = r;
    CHECK(compare(session, nullptr, nullptr) == 0);
    CHECK(compare(session, &r, &before) == 0);
    signal.codec = "PCM";
    CHECK(compare(session, &r, &before) == 0);
    signal.codec = "DTS-HD";
    CHECK(compare(session, &r, &before) == 0);
    r.zone.listeningMode = "Unknown";
    CHECK(compare(session, &r, &before) == 0);
    r.zone.input = "MPLAY";
    r.zone.muted.reset();
    r.signal.reset();
    CHECK(compare(session, &r, &before) == 0);
    r.zone.power = Power::standby;
    CHECK(compare(session, &r, nullptr) == 0);
    Evaluation<0> facts;
    CHECK(evaluate(session, &r, nullptr, std::array<PkOption, 0>{}, facts) == PK_STATUS_OK);
    r.zone.volumeDb = -40.25;
    CHECK(evaluate(session, &r, nullptr, std::array<PkOption, 0>{}, facts) == PK_STATUS_INVALID);
    auto verdicts = std::make_unique<Evaluation<64>>();
    std::array<PkOption, 64> full;
    full.fill({token("invalid"), PK_PROP_INPUT, 0});
    CHECK(evaluate(session, nullptr, nullptr, full, *verdicts) == PK_STATUS_OK);
    CHECK(verdicts->facts.count == 64 && !verdicts->verdicts[63].known);
    full[1] = {token(std::string_view("bad\0token", 9)), PK_PROP_INPUT, 0};
    CHECK(evaluate(session, nullptr, nullptr, full, *verdicts) == PK_STATUS_INVALID);
    full[1] = {token("\xc0\x80"), PK_PROP_INPUT, 0};
    CHECK(evaluate(session, nullptr, nullptr, full, *verdicts) == PK_STATUS_INVALID);
    full[1] = {{}, PK_PROP_VOLUME, -161};
    CHECK(evaluate(session, nullptr, nullptr, full, *verdicts) == PK_STATUS_OK &&
          !verdicts->verdicts[1].known);
    // Invalid native decoding after constructing the current reading must not
    // leak a partial result or unwind into Rust.
    PkEvaluation request{receiver(&before), receiver(&before), {}};
    request.previous.compression = token("bad");
    PkFacts output{};
    output.count = 123;
    CHECK(session.exchange(PK_EVENT_RECEIVER, 0, request, output) == PK_STATUS_INVALID);
    CHECK(output.count == 123);
    request.previous = {};
    CHECK(session.exchange(PK_EVENT_RECEIVER, 0, request, output) == PK_STATUS_OK);
    CHECK(output.count == 0);
    PkBatch b{};
    b.kind = PK_EVENT_RECEIVER;
    b.payload = borrowed(request);
    b.output = writable(output);
    PkReply reply{};
    --b.output.bytes;
    CHECK(session.tryStep(b, reply) == PK_STATUS_CAPACITY);
    b.output = writable(output);
    request.current.mode = borrowed(output);
    CHECK(session.tryStep(b, reply) == PK_STATUS_INVALID);
    request.current = receiver(&before);
    request.choices = bytes(full.data(), sizeof(PkOption) * 65);
    CHECK(session.tryStep(b, reply) == PK_STATUS_INVALID);
    b.output = writable(request);
    CHECK(session.tryStep(b, reply) == PK_STATUS_INVALID);
    return 0;
}

#ifndef ESP_PLATFORM
// A diagnostic run is separate from the short regression benchmarks.
template <size_t N> int timing(Session& s, const Reading& reading) {
    std::array<PkOption, N> options;
    for (size_t i = 0; i < N; ++i)
        options[i] = option(static_cast<Compression>(i % 5));
    std::array<double, 11> batched{}, single{};
    unsigned sum = 0;
    for (size_t pass = 0; pass < batched.size(); ++pass) {
        for (int order = 0; order < 2; ++order) {
            const bool batch = (pass + order) % 2 == 0;
            const auto start = std::chrono::steady_clock::now();
            for (int i = 0; i < 1024; ++i) {
                if (batch) {
                    Evaluation<N> out;
                    CHECK(evaluate(s, &reading, &reading, options, out) == PK_STATUS_OK);
                    sum = std::accumulate(out.verdicts.begin(), out.verdicts.end(), sum,
                                          [](unsigned total, const auto& v) { return total + v.known; });
                } else {
                    Evaluation<1> out;
                    for (const auto& item : options) {
                        CHECK(evaluate(s, &reading, &reading, std::array{item}, out) == PK_STATUS_OK);
                        sum += out.verdicts[0].known;
                    }
                }
            }
            (batch ? batched : single)[pass] =
                std::chrono::duration<double, std::micro>(std::chrono::steady_clock::now() - start).count() /
                1024;
        }
    }
    CHECK(sum == 2 * N * 1024 * single.size());
    std::sort(batched.begin(), batched.end());
    std::sort(single.begin(), single.end());
    std::printf("%u choices, us/menu single %.3f batch %.3f\n", unsigned(N), single[5], batched[5]);
    return 0;
}
#endif
} // namespace

int checkReceiverAdapter() {
    auto session = std::make_unique<puck::abi::Session>();
    const auto code = cases(*session);
    std::printf("Receiver adapter self-test %d\n", code);
    return code;
}
#ifndef ESP_PLATFORM
int main(int argc, char**) {
    if (int error = checkReceiverAdapter())
        return error;
    if (argc > 1) {
        puck::abi::Session s;
        denon::Reading r{{denon::Power::on, "BD", -40.5, false, "Stereo"}, denon::Signal{}};
        r.signal->codec = "DTS-HD";
        r.signal->compression = denon::Compression::low;
        if (int error = timing<5>(s, r))
            return error;
        return timing<15>(s, r);
    }
    return 0;
}
#endif
