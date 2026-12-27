#include "media.h"
#include <algorithm>
#include <cstdio>

namespace puck {
const char* name(Scene scene) {
    switch (scene) {
    case Scene::disc:
        return "Blu-ray";
    case Scene::shield:
        return "Shield";
    case Scene::roku:
        return "Roku";
    case Scene::phone:
        return "Phone";
    default:
        return "Off";
    }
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
} // namespace puck
