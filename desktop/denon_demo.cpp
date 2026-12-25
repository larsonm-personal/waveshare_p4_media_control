#include "denon_demo.h"
#include <denon/avr.h>
#include <algorithm>

namespace sim {
namespace {
constexpr puck::Millis replyMs = 300;
using puck::dbText;
} // namespace

DenonDemo::DenonDemo() { dial.observe(receiver,0,0); }

void DenonDemo::clearPending(puck::Millis now) {
    dial.reset(now);
    awaiting = dropNext = lost = false;
    message = online ? "Reading state" : "Disconnected";
    note = "Pending turns cleared";
}

void DenonDemo::togglePower(puck::Millis now) {
    if (!online) return;
    powered = !powered;
    encoded = *denon::commandPath(powered ? denon::Power::on : denon::Power::standby);
    ++requests;
    clearPending(now);
}

void DenonDemo::toggleLink(puck::Millis now) {
    online = !online;
    clearPending(now);
}

void DenonDemo::toggleLoss() {
    if (powered && online) dropNext = !dropNext;
}

void DenonDemo::turn(int steps, puck::Millis now) {
    if (!online || !powered || !steps) return;
    if (dial.turn(steps,now)) {
        if (!dial.waiting() && dial.target()->db == dial.confirmed()->db) {
            message = "No change";
            note = "Opposite turns cancelled";
        } else if (!dial.waiting()) {
            message = "Collecting turns";
            note = "One request per batch";
        }
    } else if (dial.confirmed()) {
        message = "Limit reached";
        note = "Excess steps discarded";
    }
}

void DenonDemo::mute(puck::Millis now) {
    if (dial.target()) dial.setMuted(!dial.target()->muted,now);
}

void DenonDemo::remote(puck::Millis now) {
    if (!powered) return;
    // Another controller has the last word. Its report supersedes a delayed
    // response, including one with the same level as the last confirmed read.
    receiver.db = std::max(-80.0, receiver.db - 2);
    clearPending(now);
    if (online) {
        message = "Remote override";
        note = "Pending turns cleared";
    }
}

void DenonDemo::cycle(Setting setting, puck::Millis now) {
    if (!online || !powered || awaiting) return;
    auto next = [](auto value, auto last) {
        return static_cast<decltype(value)>(value == last ? 0 : static_cast<int>(value) + 1);
    };
    switch (setting) {
    case Setting::input:
        dial.reset(now); // Never carry a queued turn to a different source.
        apply(next(actual.input,denon::Input::tuner),now);
        break;
    case Setting::mode: apply(next(actual.mode,denon::SoundMode::pureDirect),now); break;
    case Setting::compression: apply(next(actual.compression,denon::Compression::automatic),now); break;
    case Setting::dynamicVolume: apply(next(actual.dynamicVolume,denon::DynamicVolume::heavy),now); break;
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
        receiver.db = v->db;
        note = "Set volume to " + dbText(v->db) + " dB";
    } else if (auto m = std::get_if<denon::SetMute>(&command)) {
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
    awaiting = true;
    sentAt = now;
    ++requests;
    lost = dropNext;
    dropNext = false;
    message = lost ? "Reply lost" : "Awaiting receiver";
}

bool DenonDemo::update(puck::Millis now) {
    if (!online || !powered) return false;
    bool changed = false;
    if (awaiting) {
        if (now - sentAt >= volume::Dial::timeoutMs) {
            clearPending(now);
            message = "Timed out";
            note = "Refreshing without retry";
            return true;
        }
        if (!lost && now - sentAt >= replyMs) {
            awaiting = false;
            reported = actual;
            dial.observe(receiver,now,now);
            changed = true;
            message = "Confirmed";
        }
    } else {
        const bool recovering = !dial.confirmed();
        reported = actual;
        dial.observe(receiver,now,now);
        if (recovering && dial.confirmed()) {
            changed = true;
            if (message == "Reading state") message = "Reconnected";
            if (message == "Timed out") {
                message = "Recovered";
                note = "Reply lost, refreshed without retry";
            }
        }
    }
    if (awaiting) return changed;
    if (auto command = dial.next(now)) {
        if (auto level = std::get_if<volume::SetVolume>(&*command))
            apply(denon::SetVolume{level->db},now);
        else
            apply(denon::SetMute{std::get<volume::SetMute>(*command).muted},now);
        changed = true;
    }
    return changed;
}

Dashboard DenonDemo::snapshot() const {
    Dashboard d;
    auto& face = d.face;
    d.connected = online;
    d.dialDemo = DialIndicators{powered, dropNext, requests};
    face.volumeOnly = true;
    face.source = online && powered ? denon::name(reported.input) : "Main zone";
    const auto& seen = dial.confirmed();
    const auto& target = dial.target();
    const bool pending = seen && target && (dial.waiting() ||
        seen->db != target->db || seen->muted != target->muted);
    face.controls.volume = seen.has_value();
    if (seen) {
        face.showDb(seen->db);
        face.muted = seen->muted;
    }
    face.audio = !online ? "Offline" : !powered ? "Standby" :
                 awaiting || pending ? "Pending" : !seen ? "Refreshing" : denon::name(reported.mode);
    face.detail = pending ? "Target  " + dbText(target->db) + " dB" :
                  seen ? "Limit  " + dbText(ceilingDb) + " dB" : "";
    const bool show = powered && online;
    d.rows = {PanelRow{"Input",show ? denon::name(reported.input) : "--"},
              {"Sound mode",show ? denon::name(reported.mode) : "--"},
              {"Compression",show ? denon::name(reported.compression) : "--"},
              {"Dynamic Vol",show ? denon::name(reported.dynamicVolume) : "--"}};
    d.status = !online ? "Disconnected" : !powered ? "Standby" : message;
    d.note = dropNext ? "Next response will be lost" : note;
    return d;
}
} // namespace sim
