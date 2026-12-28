#pragma once
#include "equipment.h"
#include <denon/trace.h>

namespace live_room {
// Capture completed reads from the ordinary receiver task. A HEOS comparison
// uses a separate, read-only connection and cannot supply equipment feedback.
class Capture {
public:
    void start(const std::string& user, const std::string& address, bool heos);
    void observe(const Observation& sample, Time now);
    void tick(Time now);
    Json status(const std::string& user) const;
    bool active() const { return !owner.empty(); }
    bool owns(const std::string& user) const { return owner == user; }
    void finish();
    void discard();
    std::string download() const;

private:
    Worker monitor;
    bool started = false, finished = false;
    std::string owner, compare;
    sim::DenonTraceEncoder encoder;
    std::vector<std::string> samples;
    Json changes = Json::array(), last;
    unsigned count = 0;
    Time until{}, origin{}, expire{}, lastAt{};
    void flush();
};
} // namespace live_room
