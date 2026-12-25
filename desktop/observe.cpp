#include "observe.h"
#include <cmath>

namespace sim {
namespace {
bool active(const std::string& state) {
    return state == "on" || state == "idle" || state == "playing" || state == "paused" ||
           state == "buffering";
}

std::string source(const ha::State& state) {
    return active(state.state) && !state.source.empty() ? state.source : state.state;
}

void showReceiver(Dashboard& d, const ha::State& state) {
    d.rows[0].value = source(state);
    d.note = "Main zone   /   " + state.state;
    auto& face = d.face;
    if (!active(state.state)) {
        face.audio = state.state;
        return;
    }
    face.source = source(state);
    if (state.volume) {
        face.level = static_cast<int>(std::round(*state.volume * 100));
        face.volume = std::to_string(face.level);
        face.units = "%";
    }
    face.muted = state.muted.value_or(false);
    face.audio = state.soundMode.empty() ? "" : "Mode  " + state.soundMode;
}

const char* label(Role role) {
    switch (role) {
    case Role::receiver: return "Denon";
    case Role::tv: return "LG";
    case Role::player: return "Player";
    case Role::plug: return "Tapo";
    }
    return "";
}
} // namespace

Dashboard observed(const Endpoint& ep, ha::Millis now) {
    Dashboard d{};
    d.face.observer = "HOME ASSISTANT";
    d.face.source = "Denon";
    d.face.audio = "No data";
    d.rows = {PanelRow{"Denon","Unknown"}, {"LG webOS","Unknown"}, {"Player","Not set"}, {"Tapo subs","Not set"}};
    d.status = "Connecting";
    d.note = "No device commands sent";

    unsigned plugs = 0, on = 0;
    bool plugsKnown = true, pending = false;
    const Source* failed = nullptr;
    for (const auto& item : ep.sources) {
        const auto& entity = item.entity;
        const auto* reading = entity.current(now);
        if (entity.outcome() == ha::Outcome::pending) pending = true;
        else if (!reading && (!failed || entity.outcome() == ha::Outcome::stopSession)) failed = &item;
        if (reading) d.connected = true;
        if (entity.exhausted()) d.retry = true;
        switch (item.role) {
        case Role::receiver:
            if (reading) showReceiver(d, *reading);
            break;
        case Role::tv:
            if (reading) d.rows[1].value = source(*reading);
            break;
        case Role::player:
            d.rows[2].value = reading ? reading->state : "Unknown";
            if (reading && active(reading->state)) d.face.detail = reading->title;
            break;
        case Role::plug:
            ++plugs;
            if (!reading || (reading->state != "on" && reading->state != "off")) plugsKnown = false;
            else if (reading->state == "on") ++on;
            break;
        }
    }
    if (plugs)
        d.rows[3].value = plugsKnown ? std::to_string(on) + " / " + std::to_string(plugs) + " on" : "Unknown";

    if (failed) {
        d.fault = true;
        const auto& entity = failed->entity;
        const std::string why = entity.reason().empty() ? "Reading expired" : entity.reason();
        if (entity.outcome() == ha::Outcome::stopSession) {
            d.connected = false;
            d.retry = false;
            d.status = why;
            d.note = "Polling stopped. Check settings.";
        } else {
            d.status = std::string(label(failed->role)) + " unavailable";
            d.note = why;
            if (entity.outcome() == ha::Outcome::retry)
                d.note += "  /  Try " + std::to_string(entity.failures()+1) + " of " +
                          std::to_string(ha::Entity::maxAttempts);
            if (entity.exhausted()) d.note += "  /  " + std::to_string(entity.failures()) + " attempts";
            else if (entity.outcome() == ha::Outcome::stopEntity) d.note += "  /  Read stopped";
        }
        d.face.notice = d.status;
        d.face.warning = true;
    } else if (pending) {
        d.face.notice = "Connecting";
    } else {
        d.status = "Connected";
    }
    return d;
}
} // namespace sim
