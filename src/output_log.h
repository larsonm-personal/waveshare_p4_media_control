#pragma once
#include "media.h"
#include <functional>
#include <utility>

namespace puck {
enum class Key;

// Hosts choose where each line goes. The default logger discards events.
class OutputLog {
public:
    using Sink = std::function<void(const std::string&)>;
    OutputLog() = default;
    explicit OutputLog(Sink sink, const char* mode = "SIM") : write(std::move(sink)), mode(mode) {}
    static OutputLog serial(const char* mode);

    void line(Millis now, const std::string& message) const;
    void volume(Millis now, double before, double after, const char* channel = "room model") const;
    void mute(Millis now, bool muted, const char* channel = "room model") const;
    void media(Millis now, Scene player, Key key, const char* channel = "player model") const;

private:
    Sink write;
    std::string mode = "SIM";
};
} // namespace puck
