#include "observe.h"
#include <cmath>
#include <ctime>
#include <iomanip>
#include <sstream>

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
    face.audio = face.settings.showAudio && !state.soundMode.empty() ? "Mode  " + state.soundMode : "";
}

// HA can keep the same media_position across many polls. Advance from its
// UTC sample, never from the HTTP request time. Unrecognized dates stay static.
ha::Millis ageOfPosition(const std::string& stamp, std::chrono::system_clock::time_point utc) {
    std::istringstream input(stamp);
    std::tm value{};
    if (!(input >> std::get_time(&value, "%Y-%m-%dT%H:%M:%S")))
        return 0;
    if (input.peek() == '.') {
        input.get();
        while (input.peek() >= '0' && input.peek() <= '9')
            input.get();
    }
    std::string zone;
    input >> zone;
    if (zone != "Z" && zone != "+00:00")
        return 0;
#ifdef _WIN32
    const auto time = _mkgmtime(&value);
#else
    const auto time = timegm(&value);
#endif
    const auto now = std::chrono::system_clock::to_time_t(utc);
    return time >= 0 && time < now ? 1000ULL * (now - time) : 0;
}

void showPlayer(puck::Face& face, const ha::State& state, std::chrono::system_clock::time_point utc) {
    if (active(state.state))
        face.detail = state.title;
    const bool playing = state.state == "playing";
    if (!state.media || (!playing && state.state != "paused" && state.state != "buffering"))
        return;
    const auto& media = *state.media;
    const auto age = playing ? ageOfPosition(media.updatedAt, utc) : 0;
    face.showPlayback({media.position, media.duration, 0, playing}, age);
}

const char* label(Role role) {
    switch (role) {
    case Role::receiver:
        return "Denon";
    case Role::tv:
        return "LG";
    case Role::player:
        return "Player";
    case Role::plug:
        return "Switch";
    }
    return "";
}
} // namespace

Dashboard observed(const Endpoint& ep, ha::Millis now, std::chrono::system_clock::time_point utc,
                   const puck::Settings& settings) {
    Dashboard d{};
    d.face.settings = settings;
    d.face.observer = "HOME ASSISTANT";
    d.face.source = "Denon";
    d.face.audio = "No data";
    d.rows = {PanelRow{"Denon", "Unknown"},
              {"LG webOS", "Unknown"},
              {"Player", "Not set"},
              {"Subwoofers", "Not set"}};
    d.status = "Connecting";
    d.note = "No device commands sent";

    unsigned plugs = 0, on = 0;
    bool plugsKnown = true, pending = false;
    const Source* failed = nullptr;
    for (const auto& item : ep.sources) {
        const auto& entity = item.entity;
        const auto* reading = entity.current(now);
        if (entity.outcome() == ha::Outcome::pending)
            pending = true;
        else if (!reading && (!failed || entity.outcome() == ha::Outcome::stopSession))
            failed = &item;
        if (reading)
            d.connected = true;
        if (entity.exhausted())
            d.retry = true;
        switch (item.role) {
        case Role::receiver:
            if (reading)
                showReceiver(d, *reading);
            break;
        case Role::tv:
            if (reading)
                d.rows[1].value = source(*reading);
            break;
        case Role::player:
            d.rows[2].value = reading ? reading->state : "Unknown";
            if (reading)
                showPlayer(d.face, *reading, utc);
            break;
        case Role::plug:
            ++plugs;
            if (!reading || (reading->state != "on" && reading->state != "off"))
                plugsKnown = false;
            else if (reading->state == "on")
                ++on;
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
                d.note += "  /  Try " + std::to_string(entity.failures() + 1) + " of " +
                          std::to_string(ha::Entity::maxAttempts);
            if (entity.exhausted())
                d.note += "  /  " + std::to_string(entity.failures()) + " attempts";
            else if (entity.outcome() == ha::Outcome::stopEntity)
                d.note += "  /  Read stopped";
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
