#pragma once

#include <cstdint>
#include <string>

namespace puck {
using Millis = std::uint64_t;
enum class Scene { off, disc, shield, roku, phone };
const char* name(Scene scene);
enum class Screen { awake, dark, asleep };
enum class Key { none, scenes, off, disc, shield, roku, phone, mute, previous, next, play, motion, power };

constexpr int diameter = 466;
constexpr int radius = diameter / 2;
constexpr int hub = 137;
constexpr int menuHub = 76;

// All coordinates are local to the square containing the round panel.
Key hit(int x, int y, bool menu, bool canTurnOff);

struct Settings {
    Millis darkAfter = 60000;
    Millis sleepAfter = 14400000;
};

class Power {
public:
    Screen screen = Screen::awake;
    void update(Millis now, bool roomActive, const Settings& cfg);
    // A touch only wakes a dark screen. A detent also adjusts volume.
    bool accept(Millis now, Key key, bool detent = false);
private:
    Millis lastInput = 0, lastActivity = 0;
};

// Times use the same monotonic millisecond clock. A zero duration has no known end.
struct Playback {
    Millis position = 0, duration = 0, sampledAt = 0;
    bool playing = false;
    Millis positionAt(Millis now) const;
    void toggle(Millis now);
};

struct Controls {
    bool volume = false;
    bool playback = false;
};

std::string dbText(double db);

struct Face {
    Screen screen = Screen::awake;
    bool menu = false, canTurnOff = false;
    std::string observer; // A nonempty label replaces the interactive sectors.
    bool readOnly() const { return !observer.empty(); }
    bool volumeOnly = false;
    Controls controls;
    bool muted = false, playing = false;
    std::string notice;
    bool warning = false;
    std::string source, volume = "--", units, audio, detail, time;
    int level = 0;      // Normalized for the outer volume ring.
    int progress = -1;  // Percent, absent if duration is unknown.

    void showDb(double db, double maximum = 18);
    void showPlayback(const Playback& sample, Millis now);
};

Key hit(int x, int y, const Face& face);
} // namespace puck
