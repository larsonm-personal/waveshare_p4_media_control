#include "room.h"
#include <algorithm>
#include <exception>
#include <stdexcept>
#include <utility>

namespace sim {
TvLink parseTvLink(std::string_view value) {
    if (auto link = tvLinkFromName(value); link && *link != TvLink::independent)
        return *link;
    throw std::invalid_argument("Use --tv-link standby or --tv-link both.");
}

Room::Room(Config initial, DisplayWriter writer, TvLink link, DefaultsLoader loader, puck::OutputLog output,
           Millis start, MockPlayer::Clock clock)
    : config(std::move(initial)), worker(config, std::move(output), link != TvLink::independent),
      devices(config, link, clock), writeDisplay(std::move(writer)), loadDefaults(std::move(loader)),
      level(config.volume) {
    startDisplay(start);
}

void Room::startDisplay(Millis start) {
    switches.configure(config, std::move(config.outlets), std::move(config.saveDraft));
    actions().configure(config.policy, config.pages.bindings,
                        writeDisplay ? puck::DisplaySave::ready : puck::DisplaySave::hidden,
                        loadDefaults ? puck::Restore::ready : puck::Restore::hidden);
    display.hasRemotes = bool(remotes);
    display.syncSettings();
    buttons = {};
    buttons.bindHome(display, ir, config.pages.bindings.home, config.pages, {});
    selection.reset();
    power.accept(start, Key::wake);
    update(start);
}

void Room::update(Millis now) {
    actions().tick(power, now);
    if (display.homeScene) {
        const auto id = worker.homeScene(config, now);
        if (*display.homeScene != config.pages.layoutId(id))
            buttons.bindHome(display, ir, config.pages.bindings.home, config.pages, id);
    }
    // Snapshots render a copy. Invalidate an open list on the input model as well.
    if (display.view == View::choices)
        buttons.show(display, buttonState(worker, receiver(), now), worker.goals, now);
}

void Room::openPicker() {
    if (!config.switches.empty())
        selection = devices.testSwitch();
}

void Room::movePicker(bool next) {
    const auto count = config.switches.size();
    if (selection)
        *selection = (*selection + (next ? 1 : count - 1)) % count;
}

void Room::applyTest(MockEquipment::PlugTest mode, Millis now) {
    if (config.switches.empty())
        return;
    devices.setPlugTest(mode, selection.value_or(devices.testSwitch()));
    closePicker();
    worker.output.line(now, devices.testLabel(config));
    update(now);
}

void Room::retry(Millis now) {
    if (power.screen != Screen::asleep && worker.retry(now))
        update(now);
}

void Room::browseRemotes(std::unique_ptr<RemoteMenu> browser) {
    remotes = std::move(browser);
    display.hasRemotes = bool(remotes);
    display.syncSettings();
    // This browser can open directly at launch. Return to its configured Settings row.
    const auto settings = display.settingsList();
    const auto link = std::find(settings.rows.begin(), settings.rows.end(), Key::remotes);
    display.list.first =
        link == settings.rows.end() ? 0 : std::min(int(link - settings.rows.begin()), display.list.last());
    display.list.offset = 0;
    display.view = View::browser;
}

void Room::linkedButton(size_t slot, const ir_button::Button& button) {
    config.pages.bind(slot, button);
    buttons.bindHome(display, ir, config.pages.bindings.home, config.pages, display.homeScene.value_or(""));
    display.view = View::home;
}

void Room::mediaKey(Scene destination, Key key, Millis now) {
    devices.player.press(destination, key, now);
}

void Room::press(Key key, Millis now) {
    if (!power.accept(now, key))
        return;
    if (actions().press(key, now)) {
        update(now);
        return;
    }
    switch (key) {
    case Key::confirmDefaults:
        if (display.restore != puck::Restore::confirm)
            break;
        try {
            auto next = loadDefaults();
            devices.reconfigure(config, next);
            config = std::move(next);
            actions().resetGoal(now);
            startDisplay(now);
        } catch (const std::exception&) {
            display.restore = puck::Restore::failed;
            worker.output.line(now, "Restore defaults failed");
        }
        return;
    case Key::saveDisplay:
        actions().saveDisplay(now, [this](const Settings& settings) {
            try {
                writeDisplay(settings);
                return true;
            } catch (const std::exception&) {
                return false;
            }
        });
        break;
    case Key::remotes:
        if (remotes)
            display.view = View::browser;
        break;
    case Key::row1:
    case Key::row2:
    case Key::row3:
    case Key::row4:
        if (display.view == View::browser) {
            ++display.listRevision;
            remotes->open(key);
        }
        break;
    case Key::closeMenu:
    case Key::back:
        if (display.view == View::browser) {
            ++display.listRevision;
            if (key == Key::closeMenu) {
                // Unwind any pending link or picker step before the next visit.
                while (remotes->back()) {
                }
            } else if (remotes->back()) {
                break;
            }
            display.view = View::settings;
        }
        break;
    case Key::scrollUp:
    case Key::scrollDown:
        if (display.view == View::browser)
            remotes->scroll(key == Key::scrollDown ? 1 : -1);
        break;
    default:
        break;
    }
    update(now);
}

void Room::turn(int steps, Millis now) {
    const bool waking = power.screen == Screen::dark;
    if (!steps || !power.accept(now, Key::none, true))
        return;
    if (display.view == View::browser) {
        remotes->scroll(-steps);
        return;
    }
    actions().turn(steps, waking, now);
    update(now);
}

Dashboard Room::snapshot(Millis now) const {
    Dashboard d{};
    auto& face = d.face;
    face = display;
    face.screen = power.screen;
    if (face.view == View::browser)
        remotes->show(face);
    auto home = showHome(face, worker, config.targets, receiver(), now, buttons);
    std::string states;
    for (std::size_t i = 0; i < config.switches.size(); ++i) {
        if (!states.empty())
            states += "  /  ";
        states += switchReading(worker, i, now);
    }
    d.rows = {PanelRow{"Denon", std::move(home.input)},
              {"LG webOS", home.tv},
              {"Playback", home.playback},
              {"Switches", states.empty() ? "None" : states}};
    d.status = std::move(home.status);
    d.note = std::move(home.note);
    d.retry = worker.status().phase == av::Phase::failed;
    if (d.note.empty()) {
        if (!face.controls.playback)
            d.note = "Choose a scene on the dial";
        else if (face.active == Scene::phone)
            d.note = std::string("Up next   ") + devices.player.nextTitle();
        else
            d.note = face.source + "   /   Chapter " + std::to_string(devices.player.chapter());
    }

    if (devices.tvLink() != TvLink::independent) {
        d.rows[1].value += "  /  Linked";
        d.hint = std::string("Simulated HDMI-CEC. ") + tvLinkDescription(devices.tvLink());
    }
    d.audioSummary = std::move(home.audioSummary);
    if (const auto slot = ir.show(face, now)) {
        const auto* changes = config.pages.findHome(face.homeScene.value_or(""));
        const auto& button = std::get<ir_button::Button>(config.pages.buttonAt(*slot, changes));
        if (const auto key = std::get_if<ir_button::CatalogKey>(&button.source)) {
            d.note = key->button;
            d.hint = key->profile + "  /  OpenInfrared " + key->revision.substr(0, 8) + "  /  No signal sent";
        } else {
            const auto& signal = std::get<ir_button::Signal>(button.source);
            d.note = std::to_string(signal.carrierHz) + " Hz  /  " + std::to_string(signal.timingsUs.size()) +
                     " timings";
            d.hint = "Embedded IR frame   /   No signal sent";
        }
    }
    level.show(face);
    showSwitchTest(d, now);
    return d;
}

void Room::showSwitchTest(Dashboard& d, Millis now) const {
    d.plugTest = devices.testLabel(config);
    d.fault = devices.test() != MockEquipment::PlugTest::normal;
    if (selection) {
        const auto count = config.switches.size();
        const auto mode = *selection == devices.testSwitch() ? testName(devices.test()) : "normal";
        d.switchPicker = SwitchPicker{count > 1, mode};
        d.rows = {PanelRow{"Switch", std::to_string(*selection + 1) + " of " + std::to_string(count)},
                  {"Name", config.switches[*selection].label},
                  {"Reading", switchReading(worker, *selection, now)},
                  {"Current test", d.fault ? d.plugTest : "None"}};
    }
}
} // namespace sim
