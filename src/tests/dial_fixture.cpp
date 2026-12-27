#include "dial_fixture.h"
#include <room_console.h>
#include <algorithm>
#include <cstdlib>
#include <utility>

namespace dial_test {
using namespace puck;
Dial::Dial(OutputLog output, sim::MockPlayer::Clock clock, DisplayStore* storage,
           sim::DemoDial::DraftOutput exportDraft)
    : model(std::move(output), now, clock, storage, sim::factoryDial(), exportDraft),
      screen(frame, [this](Key key) {
          model.press(key, now);
          touched = true;
      }) {
    model.power.allowSleep = false; // The test surface has no power key.
    screen.onSettingsScroll([this](int pixels) {
        model.power.accept(now, Key::none);
        model.face.list.scrollPixels(pixels);
        touched = true;
    });
    screen.show(model.face);
}

const char* Dial::page() const {
    if (model.face.screen == Screen::dark)
        return "Dark";
    if (model.face.view == View::keypad)
        return "Keypad";
    if (model.face.view == View::scenes)
        return "Scenes";
    if (model.face.view == View::settings)
        return "Settings";
    if (model.face.view == View::choices)
        return "Choices";
    if (model.face.view == View::switches)
        return "Switches";
    return "Home";
}

const char* Dial::source() const {
    if (!model.worker.connected())
        return "Offline";
    if (model.face.active == Scene::off && !model.worker.off(now) && !model.worker.pending())
        return model.worker.controls(now).volume ? "Receiver" : "Unknown";
    return name(model.face.active);
}

bool Dial::reading() const {
    return model.worker.connected() &&
           (model.devices.player.waiting(now) || model.devices.inFlight().device != av::Device::none);
}

const char* Dial::phase() const {
    if (model.worker.goals.receiver.pending())
        return "reading";
    if (!model.worker.pending() && reading())
        return "reading";
    if (!model.worker.pending() && model.level.pending())
        return "volume";
    switch (decision().phase) {
    case av::Phase::ready:
        return model.previewingIr(now) ? "preview" : "ready";
    case av::Phase::send:
        return "send";
    case av::Phase::confirming:
        return "confirming";
    case av::Phase::missing:
        return "missing";
    case av::Phase::settling:
        return "settling";
    case av::Phase::lead:
        return "lead";
    case av::Phase::finishing:
        return "finishing";
    case av::Phase::skipped:
        return "skipped";
    case av::Phase::failed:
        return "failed";
    }
    return "unknown";
}

void Dial::retryTest(std::string_view argument) {
    if (!model.worker.connected() || pending())
        return;
    std::optional<sim::SwitchTest> test;
    if (argument == "f" && !switches().empty())
        test = sim::SwitchTest{testSwitch(), sim::MockEquipment::PlugTest::stuck};
    else if (argument.substr(0, 2) == "f ")
        test = sim::switchTest(argument.substr(2), switches().size());
    if (!test) {
        model.worker.output.line(now, "Retry test unavailable. Choose a configured switch and mode.");
        return;
    }
    sim::runSwitchTrial(model.defaults, model.devices, test->slot, test->mode, now, model.worker.output);
    // Time spent fast-forwarding a separate room is not user inactivity.
    if (model.face.screen == Screen::awake)
        model.power.accept(now, Key::wake);
    if (model.tick(now))
        screen.show(model.face);
}

void Dial::command(const char* line) {
    const char code = *line;
    if (code == 'w') {
        const long elapsed = std::strtol(line + 1, nullptr, 10);
        now += elapsed > 0 ? elapsed : sim::DemoDial::tickMs;
        if (model.tick(now))
            screen.show(model.face);
        return;
    }
    ++now;
    if (code == 'k') {
        const int delta = int(std::clamp(std::strtol(line + 1, nullptr, 10), -240L, 240L));
        if (model.turn(delta, now))
            screen.show(model.face);
        return;
    }
    if (code == 'f') {
        retryTest(line);
        return;
    } else if (sim::roomEvent(model, line, now)) {
        if (model.tick(now))
            screen.show(model.face);
        return;
    } else if (code == 'b') {
        model.power.screen = Screen::dark;
    } else if (code == 'r') {
        if (model.face.screen != Screen::awake)
            return;
        if (model.face.view != View::home && model.face.view != View::keypad)
            return;
        model.press(model.face.view == View::home ? Key::playerKeypad : Key::home, now);
        screen.show(model.face);
        return;
    } else {
        touched = false;
        screen.touchCommand(line);
        // Both LVGL callbacks can set touched during touchCommand.
        // cppcheck-suppress knownConditionTrueFalse
        if (touched)
            screen.show(model.face);
        return;
    }
    model.refresh(now);
    screen.show(model.face);
}
} // namespace dial_test
