#include "puck.h"
#include <algorithm>
#include <cstdio>
#include <cstdlib>

namespace puck {
const char* name(Scene scene) {
    switch (scene) {
    case Scene::disc: return "Blu-ray";
    case Scene::shield: return "Shield";
    case Scene::roku: return "Roku";
    case Scene::phone: return "Phone";
    default: return "Off";
    }
}

Key hit(int x, int y, bool menu, bool canTurnOff) {
    if (x < 0 || y < 0 || x >= diameter || y >= diameter) return Key::none;
    x -= radius;
    y -= radius;
    const int r2 = x*x + y*y;
    if (r2 >= radius*radius) return Key::none;
    if (menu) {
        if (r2 < menuHub*menuHub) return canTurnOff ? Key::off : Key::none;
        if (y < 0) return x < 0 ? Key::disc : Key::shield;
        return x < 0 ? Key::roku : Key::phone;
    }
    if (r2 < hub*hub) return Key::scenes;
    if (std::abs(y) > std::abs(x)) return y < 0 ? Key::mute : Key::play;
    return x < 0 ? Key::previous : Key::next;
}

Key hit(int x, int y, const Face& f) {
    if (f.readOnly() || f.screen != Screen::awake) return Key::none;
    const auto key = hit(x, y, f.menu, f.canTurnOff);
    if (f.volumeOnly && (key == Key::scenes || key == Key::play)) return Key::none;
    if (key == Key::mute && !f.controls.volume) return Key::none;
    if (key == Key::previous || key == Key::next || key == Key::play) {
        // The Denon demo uses the two side sectors for level changes.
        if (!(f.volumeOnly ? f.controls.volume : f.controls.playback)) return Key::none;
    }
    return key;
}

Millis Playback::positionAt(Millis now) const {
    const auto elapsed = playing && now > sampledAt ? now - sampledAt : 0;
    return duration ? std::min(duration, position + elapsed) : position + elapsed;
}

void Playback::toggle(Millis now) {
    position = positionAt(now);
    sampledAt = now;
    if (duration && position == duration) {
        position = 0;
        playing = true;
    } else {
        playing = !playing;
    }
}

std::string dbText(double db) {
    char text[24];
    std::snprintf(text, sizeof text, "%.1f", db);
    return text;
}

void Face::showDb(double db, double maximum) {
    volume = dbText(db);
    units = "dB";
    level = std::clamp(static_cast<int>((db + 80) * 100 / (maximum + 80)), 0, 100);
}

void Face::showPlayback(const Playback& sample, Millis now) {
    const auto position = sample.positionAt(now);
    playing = sample.playing && (!sample.duration || position < sample.duration);
    if (!sample.duration) {
        time.clear();
        progress = -1;
        return;
    }
    const auto seconds = (sample.duration - position + 999) / 1000;
    time = "-" + std::to_string(seconds / 60) + (seconds % 60 < 10 ? ":0" : ":") +
           std::to_string(seconds % 60);
    progress = static_cast<int>(100.0 * position / sample.duration);
}

void Power::update(Millis now, bool roomActive, const Settings& cfg) {
    if (screen == Screen::asleep) return;
    if (roomActive) lastActivity = now;
    if (now - lastActivity >= cfg.sleepAfter) screen = Screen::asleep;
    else if (now - lastInput >= cfg.darkAfter) screen = Screen::dark;
}

bool Power::accept(Millis now, Key key, bool detent) {
    if (screen == Screen::asleep && key != Key::power) return false;
    const bool lit = screen == Screen::awake;
    screen = Screen::awake;
    lastInput = lastActivity = now;
    return detent || (lit && key != Key::power && key != Key::motion);
}
} // namespace puck
