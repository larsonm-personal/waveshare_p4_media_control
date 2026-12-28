#include "dial.h"
#include <scenes/scene_tiles.h>
#include <denon/signal_json.h>
#include <denon/signal_text.h>
#include <home/home_source.h>
#include <player/playback_json.h>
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

void Dial::showPages(Face& face, const page_config::Definition& pages) {
    face.pages = pages.bindings;
    face.hasShortcuts = true;
    face.hasPairing = true;
    face.resetStockFiles = true;
    if (face.restore == Restore::hidden)
        face.restore = Restore::ready;
    face.network.emplace();
    face.list = {};
    face.syncSettings();
}

void Dial::bindHome() {
    const auto id = scene.homeScene(observedScene);
    buttons.bindHome(face, ir, config.pages.bindings.home, config.pages, id, true);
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

void Dial::refresh(const Json& devices, Millis now) {
    // Replace the hardware state while preserving the open page and scroll position.
    const auto view = face.view;
    const auto overlay = face.overlay;
    const auto list = face.list;
    const auto timerStarts = face.timerStarts;
    auto choices = std::move(face.choices);
    auto history = std::move(face.history);
    auto network = std::move(face.network);
    const auto revision = face.listRevision;
    const auto restore = face.restore;
    face = Face{};
    face.restore = restore;
    face.listRevision = revision;
    face.settings = config.policy;
    face.timerStarts = timerStarts;
    showPages(face, config.pages);
    face.view = view;
    face.overlay = overlay;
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
    player.input = showReceiver(face, config, devices, receiver);
    // Partial readings can identify a player but cannot authorize a receiver command.
    if (receiver && receiver->zone.power == denon::Power::on && !complete(receiver->zone))
        receiver.reset();
    const auto shield = devices.value("shield", Json::object());
    const auto tv = devices.value("tv", Json::object());
    const auto expired = devices.value("expired_inputs", Json::object());
    player.source = expired.empty() ? tvSource(tv) : av::TvSource{};
    player.inputExpired = expired.contains("denon");
    player.tvOff = !tv.value("on", true);
    player.shieldOn = shield.value("on", false);
    player.shieldHasApp = !shield.value("app_id", "").empty();
    player.cast.reset();
    if (const auto cast = devices.find("cast"); cast != devices.end() && !castInactive(*cast))
        player.cast = playbackClock(cast->value("playback", Json{}), now);
    player.irReady = devices.value("ir_ready", false);

    sampled = now;
    outlets = readOutlets(config, devices, now);
    scene.follow(receiver ? &*receiver : nullptr, tv, shield, player.source, outlets, now, pending);
    updatePlayer();
    bindHome();
    goals.lights.linked = devices.value("lighting_scenes", std::set<std::string>{});
}

void Dial::updatePlayer() {
    const sim::PlayerRoutes routes(config);
    const auto& input = player.input;
    // If the route works without a TV reading, an aging TV sample must
    // not interrupt the adapter's receiver check during a keypress.
    checkTvInput = !routes.acceptsTv(input, {}, scene.selected());
    const bool matched = !checkTvInput || routes.acceptsTv(input, player.source, scene.selected());
    face.active = matched ? routes.lookup(input) : Scene::off;
    observedScene = matched ? sim::PlayerRoutes::uniqueScene(config, input) : std::string_view{};
    sim::showSceneTiles(face, config.targets, observedScene);
    routeIssue = matched ? "" : player.inputExpired ? "Input expired" : sim::tvIssue(player.source);

    // The receiver can still confirm the previous input while a scene is
    // changing. Keep routed presses out of both players until it settles.
    const auto pad = irKeypads.find(face.active);
    const bool hasIr = player.irReady && pad != irKeypads.end();
    route =
        scene.pending() || player.tvOff ? Navigation{} : navigationFor(face.active, player.shieldOn, hasIr);
    // Only a routed player can open the keypad. A disc with just chapter
    // keys still has a route, with its unmapped arrows blocked individually.
    face.controls.navigation = static_cast<bool>(route);
    face.playerFilter = route && hasIr ? pad->second.keys : PlayerKeyFilter{};
    face.controls.playback =
        route && hasIr ? pad->second.playback : route.player == Scene::shield && player.shieldHasApp;
    if (!castReady())
        player.cast.reset();
    // Display only the measured position. Timing updates do not change the
    // Android Play/Pause key or displace the receiver's signal readouts.
    if (player.cast)
        face.showPlayback(*player.cast, player.cast->sampledAt);
    else
        face.progress = -1;
    face.playbackKnown = false;
}

bool Dial::castReady() const {
    return route.player == Scene::shield && face.controls.playback && !player.source.app &&
           !player.inputExpired;
}
} // namespace live_room
