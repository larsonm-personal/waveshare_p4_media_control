#pragma once
#include "content.h"
#include <memory>
#include "keypad.h"
#include <array>
#include <cstddef>
#include <string>

namespace puck {
enum class Key {
    none,
    home,
    scenes,
    settings,
    off,
    scene1,
    scene2,
    scene3,
    scene4,
    mute,
    previous,
    next,
    play,
    quieter,
    louder,
    motion,
    power,
    wake,
    scrollUp,
    scrollDown,
    screenTimeout,
    sleepTimeout,
    timeDisplay,
    volumeTicks,
    audioInfo,
    videoInfo,
    remotes,
    back,
    row1,
    row2,
    row3,
    row4,
    row5,
    saveDisplay,
    connectRemote,
    useRemote,
    controlShield,
    screenOff,
    navUp,
    navDown,
    navLeft,
    navRight,
    navBack,
    navHome,
    select,
    playOnly,
    pauseOnly,
    irTop,
    irRight,
    irBottom,
    irLeft,
    equipmentTop,
    equipmentRight,
    equipmentBottom,
    equipmentLeft,
    restoreDefaults,
    confirmDefaults,
    cancelDefaults,
    switches,
    shortcuts,
    playerKeypad,
    retryOff,
    armStep,
    cancelStep,
    pairEquipment,
    networkInfo,
    pageBack,
    displayRows,
    closeMenu,
    cancelScene
};

using ButtonSet = std::array<Key, 4>;
inline constexpr ButtonSet playerKeys{Key::mute, Key::next, Key::scenes, Key::previous};
inline constexpr std::array<const char*, 4> homeSlots{"top", "right", "bottom", "left"};
inline constexpr ButtonSet irKeys{Key::irTop, Key::irRight, Key::irBottom, Key::irLeft};
constexpr std::size_t irSlot(Key key) {
    return static_cast<std::size_t>(key) - static_cast<std::size_t>(Key::irTop);
}
inline constexpr ButtonSet equipmentKeys{Key::equipmentTop, Key::equipmentRight, Key::equipmentBottom,
                                         Key::equipmentLeft};
constexpr std::size_t equipmentSlot(Key key) {
    return static_cast<std::size_t>(key) - static_cast<std::size_t>(Key::equipmentTop);
}
inline constexpr ButtonSet sceneKeys{Key::scene1, Key::scene2, Key::scene3, Key::scene4};
constexpr std::size_t sceneSlot(Key key) {
    return static_cast<std::size_t>(key) - static_cast<std::size_t>(Key::scene1);
}

// Key::play is the original play/pause button. Discrete commands never reverse a repeated tap.
constexpr bool changesPlayback(Key key, bool playing) {
    return key == Key::play || (key == Key::playOnly && !playing) || (key == Key::pauseOnly && playing);
}

using SettingRows = std::array<Key, 6>;
inline constexpr SettingRows settingsKeys{Key::screenTimeout, Key::sleepTimeout, Key::timeDisplay,
                                          Key::volumeTicks,   Key::audioInfo,    Key::videoInfo};
inline constexpr int baseSettings = static_cast<int>(settingsKeys.size());
using SettingsSections = std::array<Key, 8>;
inline constexpr SettingsSections sectionKeys{Key::displayRows,   Key::switches,       Key::shortcuts,
                                              Key::pairEquipment, Key::networkInfo,    Key::remotes,
                                              Key::saveDisplay,   Key::restoreDefaults};

// Each list keeps its own controller. The template only decides how to interact with it.
enum class MenuSource { switches, ir, compression, shortcuts, pairing, bluetooth, count };
inline constexpr std::array<const char*, static_cast<std::size_t>(MenuSource::count)> menuNames{
    "switches", "ir", "compression", "shortcuts", "pairing", "bluetooth"};
struct MenuBindings {
    bool select = true;
    Key back = Key::back;
};
using MenuTemplates = std::array<MenuBindings, menuNames.size()>;

// Shared across frames. Loading a new configuration replaces the entire layout.
struct PageContent {
    ui::HomeLayout home;
    ui::PlaybackLayout playback;
    ui::ReceiverLayout receiver;
    ui::ObserverLayout observer;
    ui::RemoteLayout remote;
    ui::StepLayout step;
    ui::SettingsLayout settings;
    std::array<ui::ListLayout, menuNames.size()> menus;
};

// A host can supply these values directly. No file format or display library is required.
struct PageBindings {
    std::shared_ptr<const PageContent> layout;
    const PageContent& content() const {
        if (layout)
            return *layout;
        static const PageContent standard;
        return standard;
    }
    struct Home {
        ui::RingRegions regions;
        ButtonSet ring = playerKeys; // Clockwise from the top.
        Key center = Key::play;
        std::array<std::string, 4> labels{}; // IR and equipment captions. Commands stay with the host.
    } home;
    struct Scenes {
        ui::RingRegions regions = ui::tileRegions;
        ui::Rectangle topBar = ui::topBar, bottomBar = ui::bottomBar;
        Key retry = Key::retryOff, cancel = Key::cancelScene;
        ButtonSet tiles = sceneKeys; // Top row then bottom row.
        Key top = Key::home, center = Key::off, bottom = Key::settings;
    } scenes;
    bool followPlayer = true;
    struct Keypad {
        ui::KeypadRegions regions;
        std::array<Key, ui::keypadSlots.size()> keys{Key::navBack,  Key::navUp,   Key::navHome,
                                                     Key::navLeft,  Key::select,  Key::navRight,
                                                     Key::previous, Key::navDown, Key::next};
        Key done = Key::home, transport = Key::play;
    } keypad;
    struct Receiver {
        ui::RingRegions regions;
        ButtonSet ring{Key::mute, Key::louder, Key::screenOff, Key::quieter};
    } receiver;
    struct Remote {
        ui::RingRegions regions;
        Key top = Key::controlShield, left = Key::previous, right = Key::next;
        Key bottom = Key::settings, exit = Key::back;
        Key unpaired = Key::settings, saved = Key::connectRemote, ready = Key::useRemote, active = Key::play;
    } remote;
    struct Step {
        ui::RingRegions regions;
        Key arm = Key::armStep, cancel = Key::cancelStep, bottom = Key::quieter;
    } step;
    struct Observer {
        ui::Rectangle bar = ui::bottomBar;
        Key bottom = Key::settings;
    } observer;
    MenuTemplates menus{};
    struct Settings {
        SettingRows rows = settingsKeys;
        SettingsSections sections = sectionKeys;
        Key bottom = Key::scenes;

        int count() const {
            int n = 0;
            while (n < baseSettings && rows[n] != Key::none)
                ++n;
            return n;
        }
    } settings;
};
} // namespace puck
