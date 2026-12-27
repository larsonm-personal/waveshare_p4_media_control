#pragma once
#include "hid_panel.h"
#include "esp_idf/console.h"
#include <cstdio>

namespace trial {
class BoardHid {
public:
    explicit BoardHid(puck::Millis now) : dial(puck::OutputLog::serial("SIM"), now) { report(); }
    bool tick(puck::Millis now) {
        const auto* line = console.poll();
        const bool input = line && dial.event(line, now);
        const bool redraw = dial.tick(now) || input;
        if (dial.dirty)
            report();
        return redraw;
    }

    HidPanel dial;

private:
    dial_test::Console console;
    std::string previous;

    void report() {
        dial.dirty = false;
        if (!dial.keyboard.status.empty()) {
            std::puts(dial.keyboard.status.c_str());
            dial.keyboard.status.clear();
        }
        const auto& h = dial.state;
        std::string message = h.lan ? "HID online" : "HID offline";
        if (dial.face.view == puck::View::browser)
            message += " setup";
        if (!h.receiver)
            message += " receiver-off";
        if (h.shieldLink)
            message += " shield-link";
        if (h.shieldKeys)
            message += " shield-keys";
        if (h.requesting)
            message += " request";
        if (h.testing)
            message += " test";
        if (h.held)
            message += " held";
        if (h.clickerSaved)
            message += " clicker";
        if (h.clickerOn)
            message += " clicker-on";
        if (h.playerSaved)
            message += " player";
        if (h.playerOn)
            message += " player-on";
        message += "|" + h.peer + "|" + h.comparison + "|" + h.target + "|" + h.status + "|" + h.note;
        const auto& face = dial.face;
        const bool available = face.view == puck::View::home || face.view == puck::View::keypad;
        message += "|";
        if (!face.pages.followPlayer)
            message += "Off";
        else if (!available)
            message += "Local menu";
        else if (!face.controls.navigation)
            message += "No player";
        else if (h.shieldKeys)
            message += "Shield / Bluetooth";
        else
            message += puck::name(face.active);
        if (previous != message)
            std::puts(message.c_str());
        previous = std::move(message);
    }
};
} // namespace trial
