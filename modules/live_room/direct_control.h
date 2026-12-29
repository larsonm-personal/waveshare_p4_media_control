#pragma once
#include <puck_session.hpp>
#include <home/buttons.h>
#include <nlohmann/json.hpp>

namespace live_room {
// The controller owns attempts, deadlines, receipt identity and notice duration.
// The adapter retains the binding, original display sample and presentation text.
class DirectControl {
    using Json = nlohmann::json;
    using Millis = puck::Millis;
    using Log = puck::OutputLog;
    struct Binding {
        std::optional<denon::Compression> level;
        std::optional<denon::Reading> previous;
        std::string role;
        size_t slot{};
        bool on{};
        std::string description() const;
    };
    puck::abi::Session& session;
    Binding active;
    std::string lighting, lightNotice, compressionNotice;
    PkDirectReport status{};
    uint64_t avrSource = 1;
    std::optional<Millis> signalAt;
    uint64_t timeout = 4000;
    uint32_t limit = 3;
    void step(PkDirect request, Millis now);
    void sample(PkDirect& request, const Binding& b, const sim::ButtonState& state, Millis now,
                std::string& blocked) const;
    void stopped(Millis now, const Log& log, const std::string& why) const;
    void finish(Millis now, const Log& log, const std::string& blocked);
    void sent(Millis now, const Log& log, bool lost, uint32_t attempt) const;

public:
    explicit DirectControl(puck::abi::Session& owner) : session(owner) {}
    std::set<std::string> linked;
    uint64_t assistantSource = 1;
    void supply(uint64_t source, Millis started) {
        avrSource = source;
        signalAt = started;
    }
    void configure(const av::Policy& timing, Millis now);
    bool busy() const { return status.operation != 0; }
    uint64_t operation() const { return status.operation; }
    uint64_t light() const { return status.light; }
    sim::ButtonFeedback feedback() const;
    void cancel(Millis now, const Log& log);
    bool update(const sim::Selection& choice, const sim::ButtonState& state, const Json& data, Json& pending,
                Millis now, const Log& log);
    void show(const puck::Face& face, Json& pending) const;
};
} // namespace live_room
