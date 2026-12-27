#include "shield_remote.h"
#include "denon/denon_view.h"
#include <iterator>
#include <algorithm>
#include <utility>

namespace sim {
using namespace puck;
namespace {
constexpr Millis feedExpiry = 3000;
constexpr Millis inputCheckTimeout = 1000;

struct Button {
    Key key{};
    const char* action{};
    const char* label{};
    bool media = false;
};
constexpr Button buttons[] = {{Key::navUp, "up", "Up"},
                              {Key::navDown, "down", "Down"},
                              {Key::navLeft, "left", "Left"},
                              {Key::navRight, "right", "Right"},
                              {Key::select, "select", "OK"},
                              {Key::back, "back", "Back"},
                              {Key::home, "home", "Home"},
                              {Key::play, "toggle", "Play / Pause", true},
                              {Key::previous, "previous", "Previous", true},
                              {Key::next, "next", "Next", true}};

const Button* buttonFor(Key key) {
    const auto* found = std::find_if(std::begin(buttons), std::end(buttons),
                                     [key](const Button& button) { return button.key == key; });
    return found == std::end(buttons) ? nullptr : found;
}

std::string request(unsigned revision, const Button& button) {
    return std::to_string(revision) + " " + button.action + "\n";
}

void navigate(DemoTv& tv, Key key) {
    if (key == Key::back || key == Key::home) {
        tv.opened = tv.playing = false;
    } else if (!tv.opened) {
        switch (key) {
        case Key::navUp:
            tv.focus &= 1;
            break;
        case Key::navDown:
            tv.focus |= 2;
            break;
        case Key::navLeft:
            tv.focus &= 2;
            break;
        case Key::navRight:
            tv.focus |= 1;
            break;
        case Key::select:
            tv.opened = true;
            tv.playing = true;
            tv.clip = 1;
            break;
        default:
            break;
        }
    } else {
        switch (key) {
        case Key::navLeft:
        case Key::previous:
            tv.clip = std::max(1, tv.clip - 1);
            break;
        case Key::navRight:
        case Key::next:
            ++tv.clip;
            break;
        case Key::select:
        case Key::play:
            tv.playing = !tv.playing;
            break;
        default:
            break;
        }
    }
}
} // namespace

ShieldRemote::ShieldRemote(bool simulated, std::string input, OutputLog log)
    : output(std::move(log)), requiredInput(simulated ? "MPLAY" : std::move(input)) {
    output.line(0, simulated ? "Shield keypad model ready" : "Waiting for Android TV client");
    if (simulated) {
        demo.emplace();
        currentInput = requiredInput;
    }
}

void ShieldRemote::feed(std::string_view bytes, Millis now) {
    reports.feed(bytes, now, [&](nlohmann::json update, Millis started) {
        auto result = reportText(update, "result");
        if (!result.empty()) {
            if (awaitingClient) {
                if (result == "Key submitted")
                    output.line(now, "Shield key submitted via Android TV Remote");
                else if (result == "Preview only")
                    output.line(now, "Shield preview. No key sent.");
                else
                    output.line(now, "Shield key unavailable or screen changed");
            }
            awaitingClient = false;
            feedback = result;
        } else if (report.is_object() && update.is_object() &&
                   report.value("revision", 0u) != update.value("revision", 0u)) {
            last = Key::none;
            feedback = heldKey ? "Screen changed" : "";
            heldKey.reset();
        }
        report = std::move(update);
        received = started;
    });
}

std::string ShieldRemote::press(Key key, Tool tool, Millis now) {
    if (demo && tool != Tool::none) {
        if (tool == Tool::link)
            demo->online = !demo->online;
        if (tool == Tool::standby)
            demo->awake = !demo->awake;
        if (tool == Tool::input)
            demo->otherInput = !demo->otherInput;
        if (tool == Tool::loss)
            demo->receiverOnline = !demo->receiverOnline;
        currentInput = !demo->receiverOnline ? "" : demo->otherInput ? "BD" : requiredInput;
        last = Key::none;
        return {};
    }
    const auto* button = buttonFor(key);
    if (!button || awaitingClient || heldKey)
        return {};
    const auto frame = snapshot(now);
    if (!demo && (!shownRevision || shownRevision != frame.shieldRevision))
        return {};
    const auto controls = frame.face.controls;
    if (!(button->media ? controls.playback : controls.navigation))
        return {};
    last = key;
    pressed = now;
    if (demo) {
        navigate(*demo, key);
        output.media(now, Scene::shield, key, "Android TV model");
        return {};
    }
    output.line(now, std::string("Requested Shield ") + button->label + " via Android TV client");
    auto line = request(*shownRevision, *button);
    if (!requiredInput.empty()) {
        heldKey = std::move(line);
        return {};
    }
    awaitingClient = true;
    return line;
}

std::string ShieldRemote::updateInput(const DenonMonitor& receiver, Millis now) {
    const auto* zone = receiver.currentZone(now);
    standby = zone && zone->power == denon::Power::standby;
    const auto input = zone && zone->power == denon::Power::on ? zone->input : "";
    if (input != currentInput) {
        feedback.clear();
        last = Key::none;
        currentInput = input;
    }
    if (!heldKey)
        return {};
    if (currentInput != requiredInput || closed || now - received >= feedExpiry ||
        now - pressed >= inputCheckTimeout) {
        heldKey.reset();
        feedback = "Tap cancelled";
        output.line(now, "Shield tap cancelled during Denon input check. No key sent.");
        return {};
    }
    // A poll that was already running when the user tapped cannot approve it.
    if (receiver.zoneStarted() <= pressed)
        return {};
    auto line = std::move(*heldKey);
    heldKey.reset();
    awaitingClient = true;
    return line;
}

Dashboard ShieldRemote::snapshot(Millis now) const {
    Dashboard d;
    auto& face = d.face;
    face.view = View::keypad;
    face.standaloneKeypad = true;
    d.tvScreen = demo;
    const bool fresh = !closed && report.is_object() && report.contains("revision") &&
                       report.at("revision").is_number_unsigned() && now - received < feedExpiry;
    d.connected = demo ? demo->online : fresh;
    const bool live = fresh && report.value("live", false);
    const bool known = demo || (fresh && report.contains("is_on") && report.at("is_on").is_boolean());
    const bool awake = demo ? demo->awake : known && report.at("is_on").get<bool>();
    const auto app = awake ? reportText(report, "app_id") : "";
    const bool matches = requiredInput.empty() || currentInput == requiredInput;
    face.controls.navigation = d.connected && awake && matches;
    if (!demo && face.controls.navigation)
        d.shieldRevision = report.at("revision").get<unsigned>();
    face.controls.playback = face.controls.navigation && (demo ? demo->opened : !app.empty());
    face.source = demo ? "SHIELD DEMO" : !fresh ? "SHIELD" : live ? "SHIELD LIVE" : "SHIELD PREVIEW";
    face.warning = !face.controls.navigation;
    if (face.controls.navigation && now - pressed < 280)
        face.highlight = last;
    const auto* button = buttonFor(last);
    const std::string label = button ? button->label : "";
    if (!requiredInput.empty()) {
        d.extraRows[0] = {"Denon input", standby                ? "Standby"
                                         : currentInput.empty() ? "Unknown"
                                                                : currentInput};
        d.extraRows[1] = {"Shield input", requiredInput};
    }

    if (demo) {
        d.hint = demo->opened ? "Try Play / Pause or Next. Back returns to the apps."
                              : "Use the arrows and OK to open a sample app.";
        d.status = demo->opened ? (demo->playing ? "Playing" : "Paused") : "Choose an app";
        d.note = label.empty() ? "Simulated device" : "Last button    " + label;
    } else {
        d.hint = live ? "Keys go directly to the paired device. Check the TV for results."
                      : "Preview only. No keys go to the paired device.";
        const auto model = fresh ? reportText(report, "model") : "";
        d.rows = {PanelRow{"Model", model.empty() ? "--" : model},
                  {"Power", !known  ? "Unknown"
                            : awake ? "On"
                                    : "Standby"},
                  {"Foreground", app.empty() ? "--" : app},
                  {"Last button", label.empty() ? "--" : label}};
        d.status = awaitingClient ? "Waiting for client" : feedback.empty() ? "Ready" : feedback;
        d.note = live ? "Check the picture for the result" : "Keys stay on this computer";
        if (!awaitingClient && (feedback == "Tap cancelled" || feedback == "Screen changed"))
            d.note = "No key sent";
    }
    if (heldKey) {
        d.status = "Checking input";
        d.note = "Waiting for a new Denon reading";
    }
    if (!d.connected) {
        d.status = demo               ? "Offline"
                   : closed           ? "Disconnected"
                   : report.is_null() ? "Connecting"
                                      : "Feed expired";
        d.note = demo ? "Reconnect to use the remote" : "No keys available";
        d.hint =
            demo ? "The demo drops taps while offline." : "The remote waits for a fresh Android TV report.";
    } else if (!awake) {
        d.status = known ? "Standby" : "Power unknown";
        d.note = "Remote disabled";
        d.hint = "This remote never requests wake.";
    } else if (!matches) {
        d.status = standby ? "Denon standby" : currentInput.empty() ? "Input unknown" : "Other input";
        d.note = "Shield keys disabled";
        d.hint = !demo                  ? "Waiting for the Shield input. Taps are discarded."
                 : currentInput.empty() ? "Restore the AVR link to check its input."
                                        : "Select Shield to return to the remote.";
    }
    return d;
}
} // namespace sim
