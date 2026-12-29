#include "denon_demo.h"
#include <denon/avr.h>
#include <algorithm>

namespace sim {
namespace {
constexpr puck::Millis replyMs = 300;
using puck::dbText;
using puck::Key;
using puck::Screen;
using puck::abi::adjust;
} // namespace

DenonDemo::DenonDemo(puck::OutputLog log) : output(std::move(log)) {
    adjust(*owner, PK_ENCODER_SELECT, 0, 0, {}, -80, ceilingDb);
    dial = adjust(*owner, PK_ENCODER_POLL, 0, 0, receiver);
    output.line(0, "Denon HTTP model ready. Volume changes are batched.");
}

void DenonDemo::waitForReply(puck::Millis now) {
    awaiting = true;
    sentAt = now;
    lost = dropNext;
    dropNext = false;
}

void DenonDemo::clearPending(puck::Millis now) {
    dial = adjust(*owner, PK_ENCODER_CLEAR, now);
    awaiting = dropNext = lost = false;
    message = online ? "Reading state" : "Disconnected";
    note = "Pending turns cleared";
}

void DenonDemo::togglePower(puck::Millis now) {
    if (!online)
        return;
    powered = !powered;
    encoded = *denon::commandPath(powered ? denon::Power::on : denon::Power::standby);
    output.line(now, powered ? "Sent Denon power on via HTTP model" : "Sent Denon standby via HTTP model");
    ++requests;
    clearPending(now);
}

void DenonDemo::toggleLink(puck::Millis now) {
    online = !online;
    output.line(now, online ? "Denon link restored" : "Denon disconnected. Cleared pending requests.");
    clearPending(now);
}

void DenonDemo::toggleLoss() {
    if (powered && online)
        dropNext = !dropNext;
}

void DenonDemo::turn(int steps, puck::Millis now) {
    if (!steps)
        return;
    const bool dark = panel.screen == Screen::dark;
    if (!panel.accept(now, Key::none, true) || !online || !powered)
        return;
    if (dark) {
        if (awaiting)
            return;
        dial = adjust(*owner, PK_ENCODER_WAKE, now, steps);
        if (dial.accepted) {
            waitForReply(now);
            message = lost ? "Read lost" : "Checking level";
            output.line(now, "Checking Denon volume after wake");
            note = "No volume request sent yet";
        }
        return;
    }
    dial = adjust(*owner, PK_ENCODER_TURN, now, steps);
    if (dial.wake)
        return;
    if (dial.accepted) {
        if (!dial.waiting && dial.target->db == dial.seen->db) {
            message = "No change";
            note = "Opposite turns cancelled";
        } else if (!dial.waiting) {
            message = "Collecting turns";
            note = "One request per batch";
        }
    } else if (dial.seen) {
        message = "Limit reached";
        note = "Excess steps discarded";
    }
}

void DenonDemo::press(Key key, puck::Millis now) {
    const bool dark = panel.screen == Screen::dark;
    if (!panel.accept(now, key)) {
        if (dark && !awaiting && !dial.pending)
            dial = adjust(*owner, PK_ENCODER_CLEAR, now);
        return;
    }
    if (key == Key::screenOff)
        panel.screen = Screen::dark;
    if (key == Key::mute && dial.target)
        dial = adjust(*owner, PK_ENCODER_TOGGLE, now);
}

void DenonDemo::remote(puck::Millis now) {
    if (!powered)
        return;
    // Another controller has the last word. Its report supersedes a delayed
    // response, including one with the same level as the last confirmed read.
    receiver.db = std::max(-80.0, receiver.db - 2);
    output.line(now, "Remote changed Denon volume to " + dbText(receiver.db) + " dB");
    if (panel.screen == Screen::dark && !awaiting && !dial.pending)
        return;
    clearPending(now);
    if (online) {
        message = "Remote override";
        note = "Pending turns cleared";
    }
}

void DenonDemo::cycle(Setting setting, puck::Millis now) {
    if (setting == Setting::input && dial.wake)
        clearPending(now);
    if (!online || !powered || awaiting)
        return;
    auto next = [](auto value, auto last) {
        return static_cast<decltype(value)>(value == last ? 0 : static_cast<int>(value) + 1);
    };
    switch (setting) {
    case Setting::input:
        dial = adjust(*owner, PK_ENCODER_CLEAR, now); // Never carry a queued turn to a different source.
        apply(next(actual.input, denon::Input::tuner), now);
        break;
    case Setting::mode:
        apply(next(actual.mode, denon::SoundMode::pureDirect), now);
        break;
    case Setting::compression:
        apply(next(actual.compression, denon::Compression::automatic), now);
        break;
    case Setting::dynamicVolume:
        apply(next(actual.dynamicVolume, denon::DynamicVolume::heavy), now);
        break;
    }
}

void DenonDemo::apply(const denon::Command& command, puck::Millis now) {
    const auto path = denon::commandPath(command);
    if (!path) {
        clearPending(now);
        message = "Invalid request";
        return;
    }
    encoded = *path;
    if (auto v = std::get_if<denon::SetVolume>(&command)) {
        output.volume(now, receiver.db, v->db, "HTTP model");
        receiver.db = v->db;
        note = "Set volume to " + dbText(v->db) + " dB";
    } else if (auto m = std::get_if<denon::SetMute>(&command)) {
        output.mute(now, m->muted, "HTTP model");
        receiver.muted = m->muted;
        note = m->muted ? "Set mute on" : "Set mute off";
    } else if (auto i = std::get_if<denon::Input>(&command)) {
        actual.input = *i;
        note = std::string("Input   /   ") + denon::name(*i);
    } else if (auto mode = std::get_if<denon::SoundMode>(&command)) {
        actual.mode = *mode;
        note = std::string("Sound mode   /   ") + denon::name(*mode);
    } else if (auto c = std::get_if<denon::Compression>(&command)) {
        actual.compression = *c;
        note = std::string("Compression   /   ") + denon::name(*c);
    } else if (auto dv = std::get_if<denon::DynamicVolume>(&command)) {
        actual.dynamicVolume = *dv;
        note = std::string("Dynamic Volume   /   ") + denon::name(*dv);
    }
    if (!std::holds_alternative<denon::SetVolume>(command) &&
        !std::holds_alternative<denon::SetMute>(command))
        output.line(now, "Sent Denon " + note + " via HTTP model");
    ++requests;
    waitForReply(now);
    message = lost ? "Reply lost" : "Awaiting receiver";
}

bool DenonDemo::update(puck::Millis now) {
    if (!online || !powered)
        return false;
    // Suspend idle polling while dark. Finish any request already in progress.
    if (panel.screen == Screen::dark && !awaiting && !dial.pending)
        return false;
    bool changed = false;
    if (awaiting) {
        const bool checking = dial.wake;
        if (now - sentAt >= PK_ENCODER_TIME_TIMEOUT) {
            clearPending(now);
            message = checking ? "Turn expired" : "Timed out";
            note = checking ? "No volume request sent" : "Refreshing without retry";
            output.line(now,
                        "Denon timed out after " + std::to_string(PK_ENCODER_TIME_TIMEOUT) + " ms. " + note);
            return true;
        }
        if (!lost && now - sentAt >= replyMs) {
            awaiting = false;
            reported = actual;
            dial = adjust(*owner, PK_ENCODER_POLL, now, 0, receiver);
            changed = true;
            message = checking ? "Level checked" : "Confirmed";
            output.line(now, checking ? "Denon level checked" : "Denon confirmed the change");
            if (checking)
                note = "No volume change";
        }
    } else {
        const bool recovering = !dial.seen;
        reported = actual;
        dial = adjust(*owner, PK_ENCODER_POLL, now, 0, receiver);
        if (recovering && dial.seen) {
            changed = true;
            if (message == "Reading state")
                message = "Reconnected";
            if (message == "Timed out") {
                message = "Recovered";
                note = "Reply lost, refreshed without retry";
            }
        }
    }
    if (awaiting)
        return changed;
    if (dial.change) {
        apply(*dial.change, now);
        changed = true;
    }
    return changed;
}

Dashboard DenonDemo::snapshot() const {
    Dashboard d;
    auto& face = d.face;
    d.connected = online;
    d.dialDemo = DialIndicators{powered, dropNext, requests};
    face.screen = panel.screen;
    face.volumeOnly = true;
    face.source = online && powered ? denon::name(reported.input) : "Main zone";
    const auto& seen = dial.seen;
    const auto& target = dial.target;
    const bool changing = dial.pending;
    face.controls.volume = seen.has_value();
    if (seen) {
        face.showDb(seen->db);
        face.muted = seen->muted;
    }
    face.audio = !online                ? "Offline"
                 : !powered             ? "Standby"
                 : dial.wake            ? "Reading level"
                 : awaiting || changing ? "Pending"
                 : !seen                ? "Refreshing"
                                        : denon::name(reported.mode);
    if (dial.wake) {
        const double delta = dial.delta;
        face.detail = delta == 0 ? "Turn cancelled"
                                 : std::string("Turn  ") + (delta > 0 ? "+" : "") + dbText(delta) + " dB";
        d.hint = "Keep turning to adjust. A missing reading cancels the change.";
    } else if (changing)
        face.detail = "Target  " + dbText(target->db) + " dB";
    else if (seen)
        face.detail = "Limit  " + dbText(ceilingDb) + " dB";
    const bool show = powered && online;
    d.rows = {PanelRow{"Input", show ? denon::name(reported.input) : "--"},
              {"Sound mode", show ? denon::name(reported.mode) : "--"},
              {"Compression", show ? denon::name(reported.compression) : "--"},
              {"Dynamic Vol", show ? denon::name(reported.dynamicVolume) : "--"}};
    d.status = !online ? "Disconnected" : !powered ? "Standby" : message;
    if (panel.screen == Screen::dark) {
        d.status = "Screen off";
        d.note = dropNext ? "Next response will be lost" : "Turn to adjust or tap to wake";
    } else
        d.note = dropNext ? "Next response will be lost" : note;
    return d;
}
} // namespace sim
