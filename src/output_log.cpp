#include "output_log.h"
#include "ui/actions.h"
#include <cstdio>

namespace puck {
OutputLog OutputLog::serial(const char* mode) {
    return OutputLog([](const std::string& line) { std::printf("OUTPUT %s\n", line.c_str()); }, mode);
}

void OutputLog::line(Millis now, const std::string& message) const {
    if (write)
        write("[" + std::to_string(now) + " ms] " + mode + "  " + message);
}

void OutputLog::volume(Millis now, double before, double after, const char* channel) const {
    if (before == after) {
        line(now, "Volume limit at " + dbText(after) + " dB. No command sent.");
        return;
    }
    const auto delta = (after > before ? "+" : "") + dbText(after - before);
    line(now, "Sent Denon volume " + delta + " dB to " + dbText(after) + " dB via " + channel);
}

void OutputLog::mute(Millis now, bool muted, const char* channel) const {
    line(now, std::string("Sent Denon mute ") + (muted ? "on" : "off") + " via " + channel);
}

void OutputLog::media(Millis now, Scene player, Key key, const char* channel) const {
    const char* action;
    switch (key) {
    case Key::play:
        action = "Play/Pause";
        break;
    case Key::playOnly:
        action = "Play";
        break;
    case Key::pauseOnly:
        action = "Pause";
        break;
    case Key::previous:
        action = "Previous";
        break;
    case Key::next:
        action = "Next";
        break;
    case Key::navUp:
        action = "Up";
        break;
    case Key::navDown:
        action = "Down";
        break;
    case Key::navLeft:
        action = "Left";
        break;
    case Key::navRight:
        action = "Right";
        break;
    case Key::select:
        action = "OK";
        break;
    case Key::navHome:
    case Key::home:
        action = "Home";
        break;
    case Key::navBack:
    case Key::back:
        action = "Back";
        break;
    default:
        return;
    }
    line(now, std::string("Sent ") + action + " to " + name(player) + " via " + channel);
}
} // namespace puck
