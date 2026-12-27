#include "dial.h"
#include <scenes/scene_tiles.h>
#include <denon/signal_json.h>
#include <denon/signal_text.h>
#include <home/home_source.h>
#include <set>
#include <utility>

namespace live_room {
using namespace puck;
using Json = nlohmann::json;

static av::State readOutlets(const sim::Config& config, const Json& readings, Millis now) {
    av::State result;
    if (!readings.contains("home_assistant"))
        return result;
    const auto& states = readings.at("home_assistant");
    result.switches.resize(config.switches.size());
    for (size_t i = 0; i < config.switches.size(); ++i) {
        const auto entry = states.find(config.switches[i].id);
        if (entry == states.end() || !entry->is_object())
            continue;
        const auto state = entry->value("state", "");
        if (state == "on" || state == "off")
            result.switches[i].record(state == "on" ? av::Power::on : av::Power::off, now, now);
    }
    return result;
}

void Dial::showPages(Face& face, const page_config::Definition& pages, sim::IrPreview& ir) {
    face.pages = pages.bindings;
    face.hasShortcuts = true;
    face.hasPairing = true;
    face.network.emplace();
    face.list = {};
    face.syncSettings();
    for (size_t i = 0; i < pages.buttons.size(); ++i) {
        if (const auto* button = std::get_if<ir_button::Button>(&pages.buttons[i]))
            ir.bind(face, i, button->label, ir_button::catalogReference(*button));
    }
}

static bool complete(const denon::Zone& zone) {
    return !zone.input.empty() && zone.volumeDb && zone.muted;
}

static std::string showReceiver(Face& face, const sim::Config& config, const Json& devices,
                                const std::optional<denon::Reading>& receiver) {
    std::string input;
    if (!receiver) {
        face.source = "Denon";
        const auto expired = devices.contains("denon") && devices.at("denon").value("stale", false);
        face.audio = expired ? "Reading expired" : "No receiver data";
    } else if (receiver->zone.power == denon::Power::standby) {
        face.source = "Standby";
        face.audio = "Receiver off";
    } else {
        const auto& zone = receiver->zone;
        input = sim::PlayerRoutes::key(zone.input);
        face.source = input.empty() ? "Denon" : input;
        face.controls.volume = config.volumeCeilingDb && complete(zone);
        if (zone.volumeDb)
            face.showDb(*zone.volumeDb, config.volumeCeilingDb.value_or(18));
        face.muted = zone.muted.value_or(false);
        if (receiver->signal) {
            // A listening mode describes processing, never the input format.
            const auto& signal = *receiver->signal;
            if (face.settings.showAudio)
                face.audio = audioSignal(signal);
            face.video = hdmiSignal(signal.hdmiIn, signal.hdrIn);
        }
    }

    return input;
}

// Different presets can share a player. Only highlight an unambiguous scene.
static std::string selectedScene(const sim::Config& config, const std::string& input) {
    if (input.empty())
        return {};
    std::string selected;
    for (const auto& target : config.targets) {
        if (input != sim::PlayerRoutes::key(target.equipment.input))
            continue;
        if (!selected.empty())
            return {};
        selected = target.id;
    }
    return selected;
}

void Dial::refresh(const Json& devices, Millis now) {
    // Replace the hardware state while preserving the open page and scroll position.
    const auto view = face.view;
    const auto list = face.list;
    auto choices = std::move(face.choices);
    auto history = std::move(face.history);
    auto network = std::move(face.network);
    const auto revision = face.listRevision;
    face = Face{};
    face.listRevision = revision;
    face.settings = config.policy;
    showPages(face, config.pages, ir);
    face.view = view;
    face.history = std::move(history);
    if (network)
        face.network = std::move(network);
    if (face.choiceList()) {
        face.list = list;
        face.choices = std::move(choices);
    } else {
        face.list.scrollPixels(list.position());
    }

    receiver = sim::readDenon(devices);
    const auto input = showReceiver(face, config, devices, receiver);
    // Partial readings can identify a player but cannot authorize a receiver command.
    if (receiver && receiver->zone.power == denon::Power::on && !complete(receiver->zone))
        receiver.reset();
    face.active = sim::PlayerRoutes(config).lookup(input);
    sim::showSceneTiles(face, config.targets, selectedScene(config, input));
    const auto shield = devices.value("shield", Json::object());
    const auto tv = devices.value("tv", Json::object());
    sampled = now;
    outlets = readOutlets(config, devices, now);
    scene.follow(receiver ? &*receiver : nullptr, tv, shield, outlets, now);
    const auto roku = devices.value("roku", Json::object());
    route = tv.value("on", true)
                ? navigationFor(face.active, shield.value("on", false), roku.value("ir_ready", false))
                : Navigation{};
    face.controls.navigation = static_cast<bool>(route);
    face.controls.playback = route.player == Scene::shield && !shield.value("app_id", "").empty();

    goals.lights.linked = devices.value("lighting_scenes", std::set<std::string>{});
}
} // namespace live_room
