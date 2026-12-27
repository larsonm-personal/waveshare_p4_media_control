#pragma once
#include "denon/denon_view.h"
#include "feed.h"
#include <string_view>

namespace sim {
// Each webOS report describes the TV only. Never select an AVR source from it.
class TvView {
public:
    void feed(std::string_view bytes, puck::Millis now);
    void finish() { stopped = true; }
    Dashboard snapshot(const DenonMonitor& receiver, puck::Millis now,
                       const puck::Settings& settings = {}) const;

private:
    ReportReader reports;
    nlohmann::json latest;
    puck::Millis sampled = 0;
    bool stopped = false;
};

class TvViewDemo {
public:
    Dashboard snapshot(puck::Millis now, const puck::Settings& settings = {});

private:
    DenonMonitor receiver;
    TvView tv;
    puck::Millis next = 0;
};
} // namespace sim
