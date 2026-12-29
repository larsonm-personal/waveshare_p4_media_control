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

std::vector<uint32_t> Dial::observeSwitches(const std::vector<PkObservation>& samples, uint64_t generation,
                                            Millis now) {
    direct.assistantSource = generation;
    auto power = switches.accept(session, config.switches, samples, generation, now);
    switches.bind(outlets, config.switches);
    sampled = now;
    return power;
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
    auto choices = std::move(face.choices);
    auto network = std::move(face.network);
    const auto revision = face.listRevision;
    const auto restore = face.restore;
    face = Face{};
    face.restore = restore;
    face.listRevision = revision;
    face.settings = config.policy;
    showPages(face, config.pages);
    face.view = view;
    face.overlay = overlay;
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
    switches.bind(outlets, config.switches);
    scene.follow(receiver ? &*receiver : nullptr, tv, shield, player.source, outlets, now, pending);
    updatePlayer();
    bindHome();
    direct.linked = devices.value("lighting_scenes", std::set<std::string>{});
}

void Dial::updatePlayer() {
    const auto keys = [&](Scene source) {
        const auto pad = irKeypads.find(source);
        return player.irReady && pad != irKeypads.end() ? pad->second.commands : 0u;
    };
    const uint32_t flags =
        (scene.pending() ? PK_ROUTEFLAG_CHANGING : 0u) | (player.tvOff ? PK_ROUTEFLAG_TV_OFF : 0u) |
        (player.source.app ? PK_ROUTEFLAG_APP : 0u) | (player.inputExpired ? PK_ROUTEFLAG_EXPIRED : 0u) |
        (player.shieldOn ? PK_ROUTEFLAG_AWAKE : 0u) | (player.shieldHasApp ? PK_ROUTEFLAG_FOREGROUND : 0u);
    navigation = routing.resolve(player.input, player.source.input, scene.row(), flags, keys(Scene::disc),
                                 keys(Scene::roku));
    checkTvInput = navigation.check_tv != 0;
    face.active = static_cast<Scene>(navigation.active);
    observedScene = navigation.observed ? config.targets.at(navigation.observed - 1).id : "";
    sim::showSceneTiles(face, config.targets, observedScene);
    routeIssue = !navigation.mismatch  ? ""
                 : player.inputExpired ? "Input expired"
                                       : sim::tvIssue(player.source);
    const auto pad = irKeypads.find(face.active);
    route = navigation.commands ? navigationFor(face.active, true, true) : Navigation{};
    face.controls.navigation = static_cast<bool>(route);
    face.playerFilter = route && pad != irKeypads.end() ? pad->second.keys : PlayerKeyFilter{};
    face.controls.playback = (navigation.commands & ~Routing::arrows) != 0;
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
    return navigation.cast != 0;
}
} // namespace live_room
