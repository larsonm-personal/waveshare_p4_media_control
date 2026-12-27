#pragma once
#include "radial.h"
#include <array>
#include <string>

namespace puck::ui {
// A zero width hides a readout. The field's data and styling stay with its renderer.
struct Readout {
    int x, y, width;
    Readout shifted(int dy) const { return {x, y + dy, width}; }
};

struct LevelLayout {
    Readout source{0, -104, 148}, volume{0, -56, 180};
    std::string muted = "Muted";
};

struct ProgressLayout {
    Readout progress{0, 86, 154}, percent{-37, 104, 64}, time{30, 104, 78};
};

struct HomeLayout : LevelLayout, ProgressLayout {
    Readout audio{0, 36, 248}, video{0, 59, 224}, notice{0, 59, 222};
    std::string play = "Play", pause = "Pause";
};

struct ReceiverLayout : LevelLayout, ProgressLayout {
    Readout audio{0, -5, 248}, detail{0, 23, 240}, notice{0, 56, 225}, video{0, 52, 222}, badge{0, 96, 114};
    std::string status = "Simulated";
};

struct ObserverLayout : ReceiverLayout {
    Readout observer{0, -179, 208}, format{0, 164, 230}, header{0, -163, 230}, mode{0, 177, 165};
    ObserverLayout() { status = "Read only"; }
};

struct RemoteLayout {
    Readout heading{0, -88, 180}, source{0, -44, 222}, notice{0, 77, 212};
    std::string title = "Bluetooth";
};

struct StepLayout : LevelLayout {
    Readout audio{0, 4, 252}, detail{0, 38, 236}, zone{0, 85, 198};
    std::string status = "Main zone";
};

struct PlaybackLayout {
    Readout observer{0, -147, 244}, source{0, -91, 300}, percent{0, -36, 250}, time{0, 12, 220},
        detail{0, 57, 328}, audio{0, 91, 285}, video{0, 116, 270}, badge{0, 176, 162};
    std::string status = "Read only", unavailable = "--";
};

// Four visible rows. Scroll state stays in logical rows when pages use different heights.
struct ListGeometry {
    int y = 0, width = 332, height = 60;
    Rectangle exit = bottomBar;
    int top() const { return y - 2 * height; }
    int bottom() const { return y + 2 * height; }
    int center(int row) const { return top() + row * height + height / 2; }
};

struct ListLayout {
    ListGeometry geometry;
    std::string title, exitLabel; // Empty follows the controller's current title or navigation action.
};

struct SettingsLayout : ListLayout {
    std::string screen = "Screen off", sleep = "Deep sleep", playback = "Playback time",
                volume = "Volume ring", audio = "Audio format", video = "Video format",
                pairing = "Pair equipment", network = "Network info", shortcuts = "Shortcuts",
                switches = "Switches", ir = "IR remotes", browse = "Browse", save = "Save display",
                restore = "Restore defaults";
    SettingsLayout() { title = "Settings"; }
};
} // namespace puck::ui
