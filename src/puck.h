#pragma once
#include "media.h"
#include "ui/actions.h"
#include "ui/theme.h"

#include <algorithm>
#include <array>
#include <cstdint>
#include <optional>
#include <string>
#include <vector>

namespace puck {
namespace ui {
struct Overlay;
}
enum class Screen { awake, dark, asleep };
enum class View {
    home,
    favorites,
    scenes,
    settings,
    network,
    browser,
    step,
    playback,
    remote,
    keypad,
    switches,
    choices,
    shortcuts,
    pairing
};
enum class RemoteState { unpaired, saved, ready, active };
struct SceneTile {
    std::string label; // Empty positions are invisible and have no tap action.
    Scene icon = Scene::off;
    bool selected = false;
};

enum class DisplaySave { hidden, ready, saved, failed };
enum class Restore { hidden, ready, confirm, failed };

struct Settings {
    Millis darkAfter = 60000;
    Millis sleepAfter = 14400000;
    bool elapsed = false, volumeRing = true, showAudio = true, showVideo = true;
    int remoteMinButtonPx = 58;
    Theme theme;
};

struct ListWindow {
    static constexpr int visible = 4, rowHeight = 60;
    int first = 0, count = 0;
    int offset = 0; // Offset in a 60-unit row, independent of a page's pixel height.
    int pixelOffset(int height) const { return offset * height / rowHeight; }
    int pixelPosition(int height) const { return first * height + pixelOffset(height); }
    int last() const { return count > visible ? count - visible : 0; }
    int position() const { return first * rowHeight + offset; }
    int limit() const { return last() * rowHeight; }
    void scrollPixels(int pixels);
    void scroll(int rows);
    void turnSettings(int detents) { scrollPixels(-detents * (rowHeight / 3)); }
};

struct MenuRow {
    std::string title, note;
    bool opens = false;
    bool localOnly = false;
    std::string id{}; // Opaque for discovery. Static rows use their position within a revision.
};

struct Menu {
    std::string title;
    std::array<MenuRow, ListWindow::visible> rows;
    MenuSource source = MenuSource::ir;
};

// A short list of values. The controller owns the typed commands behind the labels.
struct ValueList {
    std::string title;
    std::vector<MenuRow> rows;
    int current = -1;
    ListWindow previous;
    int cursor = -1;
    std::string back = "Back";
    View origin = View::home;
};

class Power {
public:
    Screen screen = Screen::awake;
    bool allowSleep = true; // Hosts without a power key can still blank the screen.
    void update(Millis now, bool roomActive, const Settings& cfg);
    // A wake tap is consumed. A detent still reaches the current page.
    bool accept(Millis now, Key key, bool detent = false);

private:
    Millis lastInput = 0, lastActivity = 0;
};

struct SettingsList {
    std::array<Key, settingsKeys.size() + sectionKeys.size() - 1> rows{};
    int count = 0;
    int confirmRow(const ListWindow& list) const;
};

// Display data only. A URL is present only while the listener is available.
struct NetworkInfo {
    std::string ssid, ip, webmin, hint;
    int bars = -1; // 0-4, or unavailable until the station reports signal strength.
};

struct Face {
    std::array<bool, handsetRoles.size()> handsets{};
    bool hasHandsets() const {
        return std::any_of(handsets.begin(), handsets.end(), [](bool set) { return set; });
    }
    ui::Overlay* overlay = nullptr; // Non-owning. The dial owns the open panel.

    Screen screen = Screen::awake;
    View view = View::home;
    std::vector<View> history; // Only local page links, never a modal or an equipment action.
    void openPage(View next);
    RemoteState remote = RemoteState::unpaired;
    Key highlight = Key::none;
    Scene active = Scene::off; // Confirmed playback profile.
    std::string preset;        // Explicit, completed scene for this player. Empty when following the room.
    bool canTurnOff = false;
    bool canRetryOff = false;
    bool scenePending = false;
    // Present on scene-aware layouts. An empty ID means the ordinary Home bindings.
    std::optional<std::string> homeScene;
    Settings settings;
    struct TimerStarts {
        Millis screen = 0, sleep = 0;
    } timerStarts;
    std::optional<NetworkInfo> network;
    DisplaySave displaySave = DisplaySave::hidden;
    Restore restore = Restore::hidden;
    bool resetStockFiles = false;
    ListWindow list{0, baseSettings};
    Menu menu;
    ValueList choices;
    std::uint32_t listRevision = 0;
    MenuSource menuSource() const;
    MenuBindings menuBindings() const { return pages.menus[static_cast<size_t>(menuSource())]; }
    const ui::ListLayout& listLayout() const {
        const auto& layout = pages.content();
        if (view == View::settings)
            return layout.settings;
        return layout.menus[static_cast<size_t>(menuSource())];
    }
    const MenuRow* visibleRow(int slot) const;
    int selectedRow(Key key) const;
    void closeChoices() {
        if (view == View::choices) {
            list = choices.previous;
            view = choices.origin;
            choices = {};
        }
    }
    bool hasShortcuts = false;
    bool hasPairing = false;
    bool hasSwitches = false, hasRemotes = false;
    SettingsList settingsList() const;
    void syncSettings();
    bool choiceList() const {
        return view == View::choices || view == View::shortcuts || view == View::pairing;
    }
    bool smoothList() const { return view == View::settings || choiceList(); }
    bool scrolling() const { return smoothList() || view == View::browser || view == View::switches; }
    bool observerSettings = false; // Allow local display changes on an otherwise read-only dial.
    std::string observer;          // A nonempty label replaces the interactive sectors.
    std::string mediaFormat;       // Optional labeled player format for the observer ring.
    bool readOnly() const { return !observer.empty(); }
    Key stepAction = Key::none; // Optional rehearsal control at the top of the step page.
    bool volumeOnly = false;
    bool standaloneKeypad = false; // Dedicated desktop remote has no other pages.
    Controls controls;
    PlayerKeyFilter playerFilter;
    PageBindings pages;
    bool onRing() const { return view == View::home || view == View::favorites; }
    const PageBindings::Ring& activeRing() const {
        if (view == View::favorites)
            return pages.favorites;
        return pages.home;
    }
    // A null reason enables a configured equipment button.
    std::array<const char*, 4> equipmentBlock{"No link", "No link", "No link", "No link"};
    void setIrButton(std::size_t slot, const std::string& label) {
        pages.home.labels.at(slot) = label;
        pages.home.ring[slot] = irKeys[slot];
    }
    std::array<SceneTile, 4> sceneTiles{};
    Key homeAction(Key key) const;
    Key sceneAction(Key key) const {
        if (key < Key::scene1 || key > Key::scene4)
            return Key::none;
        return sceneTiles[sceneSlot(key)].label.empty() ? Key::none : key;
    }
    bool muted = false, playing = false, playbackKnown = false;
    // A toggle can name the next action only with playback feedback.
    Key playbackLabel(Key action) const {
        if (action != Key::play || !playbackKnown)
            return action;
        return playing ? Key::pauseOnly : Key::playOnly;
    }
    std::string notice;
    bool warning = false;
    std::string source, volume = "--", units, audio, video, detail, time;
    int level = 0; // Normalized for the outer volume ring.
    // Keep the sampled times so a display preference can change without advancing playback.
    Millis elapsedSeconds = 0, remainingSeconds = 0;
    int progress = -1; // Percent, absent if duration is unknown.

    void showDb(double db, double maximum = 18, double minimum = -80);
    void showPlayback(const Playback& sample, Millis now);
    void refreshPlaybackTime();
    // Local navigation and display preferences, available even on a read-only dial.
    bool displayKey(Key key);
};

} // namespace puck
