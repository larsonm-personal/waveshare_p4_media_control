#pragma once
#include "equipment.h"
#include <denon/trace.h>

namespace live_room {
class Dial;
// Capture completed reads from the ordinary receiver task. A HEOS comparison
// uses a separate, read-only connection and cannot supply equipment feedback.
class Capture {
public:
    void attach(Dial& controller) { dial = &controller; }
    void start(const std::string& user, const std::string& address, bool heos);
    void observe(const Observation& sample, Time now);
    void tick(Time now);
    Json status(const std::string& user) const;
    Time deadline() const { return active() ? (finished() ? window.expires : window.until) : 0; }
    bool active() const { return !owner.empty(); }
    bool owns(const std::string& user) const { return owner == user; }
    void finish();
    void discard();
    std::string download() const;

private:
    Worker monitor;
    bool started = false;
    Dial* dial{};
    PkMonitoring window{};
    bool finished() const { return window.phase == PK_CAPTURE_FINISHED; }
    void apply(uint32_t event, Time now, Time sampled = 0, uint32_t value = 0);
    void stopComparison();
    std::string owner, compare;
    sim::DenonTraceEncoder encoder;
    std::vector<std::string> samples;
    Json changes = Json::array(), last;
    Time lastAt{};
    void flush();
};
} // namespace live_room
