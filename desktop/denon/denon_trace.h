#pragma once
#include "denon_view.h"
#include <filesystem>
#include <fstream>
#include <map>
#include <vector>

namespace sim {
// The native recorder and Webmin export use the same aliases for a whole session.
class DenonTraceEncoder {
public:
    std::string line(const std::optional<denon::Reading>& reading, puck::Millis started, puck::Millis at,
                     bool combined = false);

private:
    std::map<std::string, std::string> aliases;
};

class DenonRecorder {
public:
    explicit DenonRecorder(const std::filesystem::path& file);
    void append(const std::optional<denon::Reading>& reading, puck::Millis started, puck::Millis at);
    void label(Dashboard& dashboard) const;

private:
    std::ofstream out;
    DenonTraceEncoder encoder;
    size_t count = 0;
};

class DenonReplay {
public:
    explicit DenonReplay(std::istream& source);
    Dashboard snapshot(puck::Millis now, const puck::Settings& settings = {});
    void toggle(puck::Millis now);
    void step(int delta, puck::Millis now);
    void restart(puck::Millis now);

    // A read-only consumer can inspect completed polls without a wall clock.
    struct Frame {
        puck::Millis at{}, readMs{};
        DenonMonitor monitor;
    };
    const std::vector<Frame>& samples() const { return frames; }

private:
    void advance(puck::Millis now);
    std::vector<Frame> frames;
    size_t next = 0;
    puck::Millis position = 0, last = 0;
    bool paused = false;
};
} // namespace sim
