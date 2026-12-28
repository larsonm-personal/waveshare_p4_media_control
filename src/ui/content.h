#pragma once
#include "radial.h"
#include <array>
#include <string>
#include <vector>

namespace puck::ui {
// A zero width hides a readout. The field's data and styling stay with its renderer.
struct Readout {
    int x, y, width;
    Readout shifted(int dy) const { return {x, y + dy, width}; }
};

struct HandsetLayout {
    struct Role {
        std::string label, icon;
    };
    std::array<Role, 4> roles{
        {{"Denon", "volume"}, {"LG TV", "image"}, {"Blu-ray", "video"}, {"Shield", "play"}}};
    std::string back = "Back", missing = "Not set";
};

// Shared by the artwork, its protected controls and the saved-view limits.
struct ViewerLayout {
    std::string back = "Back";
    Readout title{0, -156, 88};
    int headerHeight = 108;
    Rectangle left{-96, -156, 100, 48}, right{96, -156, 100, 48};
    Rectangle feedback{0, 140, 274, 44}, track{214, 0, 8, 156};

    // Reserve the edge strip, including one pixel for the outline.
    int trackEdge() const { return std::abs(track.x) - track.width / 2 - 1; }
    int windowHeight() const { return diameter - headerHeight; }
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

struct FavoritesLayout {
    Readout heading{0, -58, 210}, notice{0, 62, 208};
    std::string title = "Favorites", back = "Back";
};

struct NetworkLayout {
    Readout heading{0, -172, 248}, wifi{-19, -126, 52}, signal{25, -126, 26};
    Readout checking{0, -80, 380}, ssid{0, -97, 380}, ip{0, -62, 374}, top_rule{0, -34, 328};
    Readout off{0, 0, 360}, hint{0, 34, 400};
    Readout instructions{0, -6, 386}, webmin{0, 26, 410}, login{0, 56, 384};
    Readout bottom_rule{0, 85, 294}, build{0, 114, 346};
    std::string title = "Network info", wireless = "Wi-Fi", waiting = "Checking connection...",
                disconnected = "Disconnected", address = "IP", no_address = "No IP address",
                disabled = "Webmin is off", open = "Open Webmin on this Wi-Fi",
                sign_in = "Tap puck to show password", back = "Back";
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
    // The shared layout holds choices. The running timers live in Settings.
    std::vector<int> screenSeconds, sleepMinutes;
    SettingsLayout();
};
} // namespace puck::ui
