#pragma once
#include "keyboard_probe.h"
#include <hid_dial.h>
#include <string_view>
#include <utility>

namespace trial {
// UART inputs model the keyboard, radio peers and local test controls.
class HidPanel {
    sim::HidDial model;

public:
    explicit HidPanel(puck::OutputLog log = {}, puck::Millis now = 0) : model(std::move(log), now) {
        refresh(now);
    }
    void press(puck::Key key, puck::Millis now) {
        model.press(key, now);
        refresh(now);
    }
    bool turn(int steps, puck::Millis now) {
        if (!model.turn(steps, now))
            return false;
        refresh(now);
        return true;
    }
    bool tick(puck::Millis now) {
        if (!model.update(now))
            return false;
        refresh(now);
        return true;
    }
    bool event(std::string_view line, puck::Millis now) {
        if (line.substr(0, 4) == "kbd ") {
            if (const auto usage = keyboard.event(line.substr(4)))
                model.keyboard(*usage, now);
            refresh(now);
            return true;
        }
        using Event = sim::HidEvent;
        static constexpr struct {
            std::string_view name;
            Event event;
        } inputs[] = {
            {"match", Event::pairRequest}, {"wrong", Event::badCode},     {"play", Event::testPlay},
            {"next", Event::testNext},     {"prev", Event::testPrevious}, {"volume", Event::testVolume},
            {"tap", Event::clickerTap},    {"hold", Event::holdKey},      {"clicker", Event::clickerLink},
            {"player", Event::playerLink}, {"lan", Event::lan},           {"receiver", Event::receiver},
            {"handheld", Event::handheld}, {"keypad", Event::keypad},     {"follow", Event::followPlayer},
            {"ignore", Event::keyboardOff}};
        for (const auto& input : inputs) {
            if (input.name != line)
                continue;
            model.simulate(input.event, now);
            refresh(now);
            return true;
        }
        return false;
    }

    KeyboardProbe keyboard;
    puck::Face face;
    sim::HidState state{};
    bool dirty = false;

private:
    void refresh(puck::Millis now) {
        state = model.show(face, now);
        dirty = true;
    }
};
} // namespace trial
