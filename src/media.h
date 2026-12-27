#pragma once
#include <cstdint>
#include <string>

namespace puck {
using Millis = std::uint64_t;
// Built-in playback profiles. Several scenes can share a profile.
enum class Scene { off, disc, shield, roku, phone };
const char* name(Scene scene);

// Times use the same monotonic millisecond clock. A zero duration has no known end.
struct Playback {
    Millis position = 0, duration = 0, sampledAt = 0;
    bool playing = false;
    Millis positionAt(Millis now) const;
    bool playingAt(Millis now) const { return playing && (!duration || positionAt(now) < duration); }
    void toggle(Millis now);
};

struct Controls {
    bool volume = false;
    bool playback = false;
    bool navigation = false;
};

std::string dbText(double db);

// A navigation press has exactly one destination. A verified IR button
// needs a confirmed input but does not need a player clock.
struct Navigation {
    Scene player = Scene::off;
    const char* device = "";
    const char* transport = "";
    explicit operator bool() const { return player != Scene::off; }
};

inline Navigation navigationFor(Scene selected, bool shieldReady, bool selectedIrReady) {
    if (selected == Scene::shield && shieldReady)
        return {selected, "shield", "Android TV Remote"};
    if (selected == Scene::roku && selectedIrReady)
        return {selected, "roku", "IR"};
    if (selected == Scene::disc && selectedIrReady)
        return {selected, "disc", "IR"};
    return {};
}
} // namespace puck
