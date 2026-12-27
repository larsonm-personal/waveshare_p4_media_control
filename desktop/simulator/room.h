#pragma once
#include "panel/dashboard.h"
#include "ir/ir_browser.h"
#include <dial_actions.h>
#include <scene_config.h>
#include <functional>
#include <memory>

namespace sim {
using puck::Key;
using puck::Power;
using puck::Screen;
using puck::View;
TvLink parseTvLink(std::string_view value);

class Room {
public:
    using DisplayWriter = std::function<void(const Settings&)>;
    using DefaultsLoader = std::function<Config()>;
    explicit Room(Config initial, DisplayWriter writer = {}, TvLink link = TvLink::independent,
                  DefaultsLoader loader = {}, puck::OutputLog output = {}, Millis start = 0,
                  MockPlayer::Clock clock = MockPlayer::Clock::elapsed);
    // A headless rehearsal selects a target directly and ticks the same worker.
    void select(std::string_view id, Millis now) { actions().select(config.sceneIndex(id), now); }
    void setPlugTest(MockEquipment::PlugTest test) { devices.setPlugTest(test); }
    void setPlugTest(MockEquipment::PlugTest test, size_t slot) { devices.setPlugTest(test, slot); }
    void setSwitch(size_t slot, av::Power state) { devices.setSwitch(slot, state); }
    const SceneRun& sceneRun() const { return worker; }
    const av::Decision& decision() const { return worker.status(); }
    void update(Millis now);
    void press(Key key, Millis now);
    // An external remote can reach a player even if the room cannot be polled.
    void mediaKey(Scene destination, Key key, Millis now);
    void browseRemotes(std::unique_ptr<RemoteMenu> browser);
    void linkedButton(size_t slot, const ir_button::Button& button);
    void blank() {
        if (power.screen == Screen::awake)
            power.screen = Screen::dark;
    }
    void turn(int steps, Millis now);
    void remoteQuieter(Millis now) {
        devices.remoteQuieter(now, worker.output);
        update(now);
    }
    void remoteInput(Millis now) {
        devices.remoteInput(now, worker.output);
        update(now);
    }
    void toggleConnection(Millis now) {
        worker.setConnected(!worker.connected(), now);
        update(now);
    }
    void dropLevelReply(Millis now) { devices.dropLevelReply(now, worker.output); }
    void openPicker();
    void movePicker(bool next);
    void closePicker() { selection.reset(); }
    void applyTest(MockEquipment::PlugTest mode, Millis now);
    void retry(Millis now);
    Dashboard snapshot(Millis now) const;

    const av::State& seen() const { return worker.seen(); }
    bool tvChangedReceiver() const { return devices.tvChangedReceiver(); }
    const denon::Reading& receiver() const { return devices.receiver(); }
    Screen screen() const { return power.screen; }
    Scene confirmedPlayer(Millis now) const {
        return worker.controls(now).playback ? worker.attachedPlayer() : Scene::off;
    }
    bool playing(Millis now) const { return worker.playing(now); }
    bool menuOpen() const { return display.view == View::scenes; }
    bool keypadOpen() const { return display.view == View::keypad; }

private:
    void startDisplay(Millis start);
    void showSwitchTest(Dashboard& d, Millis now) const;
    SwitchMenu switches;
    IrPreview ir;
    Buttons buttons;
    DialActions actions() { return {config, worker, devices, level, display, switches, ir, buttons}; }

    Config config;
    SceneRun worker;
    MockEquipment devices;
    std::optional<size_t> selection;
    Power power;
    puck::Face display;
    std::unique_ptr<RemoteMenu> remotes;
    DisplayWriter writeDisplay;
    DefaultsLoader loadDefaults;
    HomeVolume level;
};
} // namespace sim
