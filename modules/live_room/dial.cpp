#include "dial.h"
#include <shortcut_json.h>
#include <display/dial_vectors.h>
#include <button_editor.h>
#include <wheel_files.h>
#include <memory>
#include <sstream>
#include <cstdio>
#include <utility>

namespace live_room {
using namespace puck;
using Json = nlohmann::json;

void Dial::applyKey(Key key) {
    auto& result = pending;
    if (face.view == View::settings && key == Key::restoreDefaults) {
        face.restore = Restore::confirm;
        return;
    }
    if (face.restore == Restore::confirm) {
        if (key == Key::confirmDefaults)
            result["restore"] = true;
        if (key == Key::confirmDefaults || key == Key::cancelDefaults)
            face.restore = Restore::ready;
        return;
    }
    if (key == Key::fullRemote || handsetSlot(key) < handsetKeys.size() ||
        (key == Key::pageBack && face.overlay)) {
        if (face.homeAction(key) != Key::none)
            panel.request(key);
        return;
    }
    if (face.displayKey(key)) {
        if (face.overlay)
            panel.close(face);
        return;
    }
    auto sendToPlayer = [&](const char* command) {
        playerKey = key;
        result["action"] = {{"device", route.device}, {"key", command}, {"routed", true}};
        if (checkTvInput)
            result["action"]["check_tv_input"] = true;
        if (const auto pad = irKeypads.find(route.player); pad != irKeypads.end()) {
            const auto& link = pad->second.link;
            auto& action = result["action"];
            action["destination"] = link.at("destination");
            action["group"] = link.at("device");
            action["command"] = link.at("commands").at(command);
        }
    };
    if (key >= Key::scene1 && key <= Key::scene4) {
        sceneKey = key;
        face.view = View::home;
    } else if (key == Key::off || key == Key::retryOff || key == Key::cancelScene) {
        sceneKey = key;
    } else if (key == Key::mute) {
        result["action"] = {{"device", "denon"}, {"key", "mute"}};
    } else if (key == Key::louder || key == Key::quieter) {
        result["action"] = {{"device", "denon"}, {"key", "turn"}, {"steps", key == Key::louder ? 1 : -1}};
    } else if (const char* command = navigationCommand(key)) {
        if (route && face.playerFilter.allows(key) && (face.onRing() || face.view == View::keypad))
            sendToPlayer(command);
    } else if (face.controls.playback && face.playerFilter.allows(key)) {
        for (const auto& button : playbackButtons)
            if (button.key == key)
                sendToPlayer(button.command);
    }
}

Dial::Dial(lv_obj_t* screen, LoadHandset load, LoadProfile read)
    : config(sim::parseWheel(sim::factorySettings())), panel(std::move(load)), readProfile(std::move(read)),
      widget(screen, 0, 0, [this](Key key) {
          press(key);
          if (widget.touching())
              show();
      }) {
    widget.onSettingsScroll([this](int pixels) {
        face.list.scrollPixels(pixels);
        if (widget.touching())
            show();
    });
    refresh(Json::object(), 0);
    show();
}

void Dial::show() {
    // These fitted drawing commands already go to Webmin. Identical pixels
    // can still hide a different action or a replacement pairing result.
    auto commands = liveVectors(face);
    // A handset also tracks physical highlights between Webmin requests.
    if (panel.viewing() || commands != lastCommands)
        widget.show(face);
    else
        widget.sync(face);
    lastCommands = std::move(commands);
}

void Dial::press(Key key) {
    // Physical input can arrive before the next timer tick.
    if (key == Key::pairEquipment || face.view == View::pairing)
        pairing.press(face, key, pending);
    else if (face.choiceList() || key == Key::shortcuts || equipmentSlot(key) < equipmentKeys.size() ||
             irSlot(key) < irKeys.size())
        tapped = key;
    else
        applyKey(key);
}

void Dial::turn(int steps) {
    if (face.overlay) {
        panel.turn(steps);
        return;
    }
    if (face.view == View::network || face.restore == Restore::confirm)
        return;
    if (face.scrolling()) {
        face.list.turnSettings(steps);
    } else if (steps) {
        if (pending.contains("action") && pending.at("action").at("key") == "turn")
            steps += pending.at("action").at("steps").get<int>();
        pending["action"] = {{"device", "denon"}, {"key", "turn"}, {"steps", steps}};
    }
}

// A tap or a scheduled retry requests a targeted read first. A display
// refresh can never turn an old observation into permission to write.
void Dial::accessory(const Json& data, bool pressed, Millis now, const OutputLog& log) {
    if (!goals.accessories.pending())
        return;
    const auto delivery = data.value("accessory", "");
    if (delivery == "blocked") {
        goals.accessories.cancel(now, log, "Check the link and state");
        return;
    }
    auto check = [&] {
        return Json{{"device", "home_assistant"}, {"key", "check"}, {"target", goals.accessories.role()}};
    };
    if (pressed) {
        pending["action"] = check();
        return;
    }
    if (delivery == "checked") {
        const auto step = goals.accessories.poll(outlets, now, {}, log);
        if (step.phase == av::Phase::send) {
            pending["action"] = {{"device", "home_assistant"},
                                 {"key", "switch"},
                                 {"target", goals.accessories.role()},
                                 {"value", step.command.power == av::Power::on ? "on" : "off"}};
            checkAt = now + config.timing.timeout;
            return;
        }
        if (step.phase == av::Phase::missing)
            goals.accessories.cancel(now, log, "Unavailable");
    } else if (delivery == "sent" || delivery == "uncertain") {
        goals.accessories.sent(now, log, "Home Assistant", delivery == "uncertain");
        if (goals.accessories.matches(outlets, now))
            goals.accessories.poll(outlets, now, {}, log);
    }
    if (goals.accessories.pending()) {
        // Schedule the read itself. Avoid an extra full-frame exchange to ask
        // the board which entity to check when this timer expires.
        pending["recheck"] = check();
        pending["check_ms"] = checkAt > now ? checkAt - now : 0;
    }
}

void Dial::equipment(const Json& data, std::optional<denon::Compression> compression) {
    const auto now = data.value("now", Millis{});
    const OutputLog log(
        [this](const std::string& line) {
            pending["output"].push_back(line);
#ifdef ESP_PLATFORM
            std::printf("OUTPUT %s\n", line.c_str());
#endif
        },
        "LIVE");
    const auto* reading = receiver ? &*receiver : nullptr;
    if (data.contains("player_result") && playerKey != Key::none) {
        const auto& receipt = data.at("player_result");
        if (receipt == "sent")
            log.media(now, route.player, playerKey, route.transport);
        else if (receipt == "uncertain")
            log.line(now, std::string(name(route.player)) +
                              " IR uncertain. Check the screen before pressing again.");
        else
            log.line(now, "Player key skipped. " + receipt.get<std::string>());
        playerKey = Key::none;
    }
    auto key = std::exchange(tapped, Key::none);
    if (key != Key::none && keyboard.press(face, key, now))
        key = Key::none;
    sim::ShortcutPress shortcut;
    if (data.contains("shortcut")) {
        const auto& input = data.at("shortcut");
        const page_config::Trigger trigger{input.at("usage").get<std::uint8_t>(),
                                           input.at("ctrl").get<bool>(), input.at("shift").get<bool>()};
        if (!keyboard.capture(face, trigger))
            shortcut = sim::shortcutPress(face, keyboard.saved(), trigger, now, log);
        if (shortcut.key != Key::none)
            applyKey(shortcut.key);
    }
    const auto* named = shortcut.handset;
    const auto slot = equipmentSlot(key);
    if (face.view == View::favorites && slot < config.pages.buttons.size()) {
        const auto binding = config.pages.favorites.find(slot);
        if (binding != config.pages.favorites.end())
            named = std::get_if<page_config::HandsetPress>(&binding->second);
    } else if (slot < config.pages.buttons.size() && face.view == View::home) {
        const auto* changes = config.pages.findHome(face.homeScene.value_or(""));
        named = std::get_if<page_config::HandsetPress>(&config.pages.buttonAt(slot, changes));
    }
    if (named) {
        compression = selectKey(data, named->role, profileFor(named->role), named->button);
        key = Key::none;
    }
    const bool wasPending = scene.pending();
    if (sceneKey != Key::none) {
        goals.receiver.cancel(now, log, "Scene selected");
        goals.accessories.cancel(now, log, "Scene selected");
        scene.select(std::exchange(sceneKey, Key::none), config, now, log);
    }
    scene.update(data, reading, now, pending);
    if (scene.pending() != wasPending)
        updatePlayer();
    if (face.homeScene && *face.homeScene != config.pages.layoutId(scene.homeScene(observedScene)))
        bindHome();
    // A second goal must not compete for the same receiver or outlet.
    const sim::ButtonState state{scene.pending() ? nullptr : reading, config.switches, outlets,
                                 !scene.pending() && !outlets.switches.empty(), true};
    if (data.contains("delivery")) {
        const auto delivery = data.at("delivery").get<std::string>();
        if (delivery == "sent" || delivery == "uncertain")
            goals.receiver.sent(now, log, "Denon HTTP", delivery == "uncertain");
        else if (delivery == "blocked")
            goals.receiver.cancel(now, log, "Receiver changed or unavailable");
        else if (delivery != "unchanged")
            throw std::invalid_argument("delivery");
    }
    if (data.contains("lighting_result")) {
        using Result = sim::LightingButtons::Result;
        const auto& receipt = data.at("lighting_result");
        goals.lights.finish(receipt == "accepted"  ? Result::accepted
                            : receipt == "refused" ? Result::refused
                                                   : Result::uncertain,
                            now, log);
    }
    const auto request = buttons.press(face, key, shortcut.equipment, state, goals, now, log);
    const bool pressed = request == sim::Request::accessory;
    const bool requested =
        request == sim::Request::compression ||
        (compression && reading && goals.receiver.request(*compression, *reading, now, log));
    if (request == sim::Request::lighting)
        pending["action"] = {
            {"device", "home_assistant"}, {"key", "activate_scene"}, {"target", goals.lights.pending()}};
    else if (pressed)
        goals.receiver.cancel(now, log, "New target");
    else if (requested)
        goals.accessories.cancel(now, log, "New target");
    else if (irSlot(key) < irKeys.size()) {
        ir.press(face, key, now, log);
        if (ir.show(face, now))
            pending["notice_ms"] = ir.noticeRemaining(now);
    }
    accessory(data, pressed, now, log);
    // A frame refresh can settle a prior tap but never initiates a write.
    const bool send = !pending.contains("action") && (requested || data.value("retry", false));
    const auto step = goals.receiver.poll(reading, now, log, send);
    if (step.change) {
        pending["action"] = {
            {"device", "denon"}, {"key", "compression"}, {"value", denon::name(*step.change)}};
    } else if (goals.receiver.pending()) {
        const auto due = goals.receiver.nextCheck();
        pending["check_ms"] = due > now ? due - now : 0;
    }
    volume.handle(data, pending, reading, config.volumeCeilingDb, now, log);
    buttons.show(face, state, goals, now);
    scene.show(face, config, now, pending);
    if (face.view == View::home && face.notice.empty())
        face.notice = routeIssue;
    if (face.view == View::home && face.notice.empty() && reading && reading->zone.volumeDb) {
        if (!config.volumeCeilingDb)
            face.notice = "Set volume limit";
        else if (*reading->zone.volumeDb >= *config.volumeCeilingDb)
            face.notice =
                *reading->zone.volumeDb > *config.volumeCeilingDb ? "Above volume limit" : "Maximum volume";
    }
    if (keyboard.remaining(now))
        pending["notice_ms"] = keyboard.remaining(now);
    if (face.onRing() && goals.lights.noticeRemaining(now))
        pending["notice_ms"] = goals.lights.noticeRemaining(now);
    if (face.onRing() && !pending.contains("notice_ms") && goals.receiver.noticeRemaining(now))
        pending["notice_ms"] = goals.receiver.noticeRemaining(now);
    if (pending.contains("handset_press") && !pending.contains("action"))
        handsetFeedback(compression && step.satisfied ? "Already set"
                                                      : pending.value("feedback", "Check volume limit"),
                        now, log);
    if (data.contains("handset_result") && !handsetKey.empty()) {
        // A matching readback can confirm the level even after a lost HTTP reply.
        const bool confirmed =
            step.satisfied && data.contains("delivery") && data.at("delivery") != "unchanged";
        handsetFeedback(confirmed ? "API confirmed" : data.at("handset_result").get<std::string>(), now, log);
    }
}

static NetworkInfo networkInfo(const Json& wifi) {
    return {wifi.value("ssid", ""), wifi.value("ip", ""), wifi.value("webmin", ""), wifi.value("hint", ""),
            wifi.value("bars", -1)};
}

// The editor runs on a copy. Never feed a preview into the widget, tap queue or retry worker.
Json Dial::editPages(const Json& wheel, const Json& request) {
    const auto* reading = receiver ? &*receiver : nullptr;
    if (!request.contains("draft")) {
        auto editor = wheel_files::buttonEditor(
            wheel.at("pages"), wheel.at("scenes"), config,
            {request.at("denon").get<bool>(), request.at("shield").get<bool>(), reading,
             face.controls.playback, face.controls.navigation, &outlets, sampled, &goals.lights.linked});
        if (const auto pad = irKeypads.find(route.player); pad != irKeypads.end()) {
            auto& target = editor["devices"]["player"];
            target["name"] = std::string("Player / ") + name(route.player);
            for (const auto& command : pad->second.link.at("commands").items())
                target["keys"].push_back(command.key());
        }
        for (const auto& [role, keys] : handsetMenu())
            for (const auto& key : keys)
                editor["devices"]["handsets"][role].push_back(
                    {{"button", key.id}, {"label", key.label}, {"assignment", key.assignment}});
        return editor;
    }
    try {
        const auto checked =
            wheel_files::withSection(wheel, "pages", request.at("draft").get_ref<const std::string&>());
        if (!request.at("preview").get<bool>())
            return checked.at("pages");

        const auto draft = sim::parseWheel(checked);
        auto copy = std::make_unique<Face>(face);
        copy->overlay = nullptr;
        copy->closeChoices();
        showPages(*copy, draft.pages);
        if (request.contains("network"))
            copy->network = networkInfo(request.at("network"));
        copy->notice.clear();
        sim::EquipmentActions previewGoals(draft.timing);
        previewGoals.lights.linked = goals.lights.linked;
        const sim::ButtonState state{reading, draft.switches, outlets, !outlets.switches.empty(), true};
        const HomePreview preview{draft.pages, state, previewGoals, sampled, true};
        auto frames = Json::parse(dialVectors(*copy, preview));
        const auto remotesPreview = std::make_unique<RemotePanel>(*copy);
        copy->overlay = remotesPreview.get();
        frames["Handsets"].push_back(Json::parse(liveVectors(*copy)));
        remotesPreview->previewControls();
        frames["Viewer"].push_back(Json::parse(liveVectors(*copy)));
        return frames;
    } catch (const std::exception&) {
        return nullptr;
    }
}

Json Dial::advance(const Json& data, bool deferLevel) {
    if (data.contains("page") || data.contains("wheel"))
        panel.close(face);
    if (data.contains("wheel")) {
        config = sim::parseWheel(data.at("wheel"));
        profiles.clear();
        remotes = data.at("wheel").value("remotes", Json::object());
        // Parse installed button maps once during setup. Keep SVG loading
        // lazy, and keep decompression off the first Webmin key press.
        for (const auto& entry : remotes.items())
            profileFor(entry.key());
        loadIrKeypads(data.at("wheel"));
        panel.configure(remotes, config.policy.remoteMinButtonPx, config.pages.bindings);
        handsetKey.clear();
        goals = sim::EquipmentActions(config.timing);
        buttons = {};
        observedScene.clear();
        routeIssue.clear();
        outlets = {};
        volume = {};
        scene = {};
        sceneKey = Key::none;
        receiver.reset();
        tapped = Key::none;
        player = {};
        route = {};
        checkTvInput = false;
        playerKey = Key::none;
        face = Face{};
        pending = Json::object();
    }
    if (data.contains("readings"))
        refresh(data.at("readings"), data.value("now", Millis{}));
    face.handsets = panel.installed();
    if (data.contains("wheel")) {
        keyboard.configure(
            face, config, config.pages.shortcuts,
            [this](const auto& shortcuts) {
                pending["shortcuts"] = page_config::writeShortcuts(shortcuts);
                return true; // The controller saves the validated wheel outside LVGL.
            },
            true, [this] { return handsetMenu(); });
    }
    if (data.contains("network"))
        face.network = networkInfo(data.at("network"));
    if (data.contains("pairing"))
        pairing.update(face, data.at("pairing"));
    keyboard.tick(face, data.value("now", Millis{}));
    if (data.contains("guide"))
        keyboard.guide(face, data.at("guide").get<bool>());
    if (data.value("restore_failed", false))
        face.restore = Restore::failed;
    if (data.contains("page")) {
        face.restore = Restore::ready;
        keyboard.close(face);
        pairing.close(face, pending);
        face.closeChoices();
        const auto page = data.at("page").get<std::string>();
        face.openPage(page == "favorites"  ? View::favorites
                      : page == "network"  ? View::network
                      : page == "settings" ? View::settings
                      : page == "scenes"   ? View::scenes
                      : page == "keypad"   ? View::keypad
                                           : View::home);
        face.list = {0, face.list.count};
        if (page == "pairing")
            pairing.open(face);
        if (page == "shortcuts") {
            face.view = View::settings;
            keyboard.press(face, Key::shortcuts, data.value("now", Millis{}));
        }
    }
    if (panel.viewing() && data.contains("readings"))
        panel.feedback("");
    face.notice.clear();
    face.detail.clear();
    face.warning = false;
    // Physical touch callbacks draw immediately between exchanges. Here the
    // display is locked until we have the final state, including feedback.
    if (widget.touching() || data.contains("gesture"))
        widget.sync(face);

    std::optional<denon::Compression> compression;
    if (data.contains("follow")) {
        config.pages.bindings.followPlayer = face.pages.followPlayer = data.at("follow").get<bool>();
    } else if (data.contains("usage")) {
        const auto key = keyboardNavigation(face, data.at("usage").get<unsigned>());
        if (key != Key::none)
            press(key);
    } else if (data.contains("handset")) {
        const auto role = data.at("handset").get<std::string>();
        compression = selectKey(data, role, profileFor(role));
    } else if (data.contains("remote")) {
        const auto device = data.at("remote").get<std::string>();
        if (device != "shield" && device != "tv")
            throw std::invalid_argument("remote");
        pending["action"] = {{"device", device}, {"key", data.at("key").get<std::string>()}};
    } else if (data.contains("gesture")) {
        std::istringstream input(data.at("gesture").get<std::string>());
        std::string verb;
        int steps, x, y, toX, toY;
        input >> verb;
        if (verb == "turn" && input >> steps && steps >= -6 && steps <= 6)
            turn(steps);
        else if (verb == "touch" && input >> x >> y >> toX >> toY)
            widget.gesture(x, y, toX, toY);
        else
            throw std::invalid_argument("gesture");
    }

    if (const auto tap = panel.takePress(data))
        compression = selectKey(*tap, tap->at("handset").get<std::string>(), &panel.profile());
    // A fresh gesture may arrive during the previous guard or readback.
    // Keep relative input until the dial can use a confirmed starting level.
    Json gesture;
    if (deferLevel && pending.contains("action")) {
        auto& action = pending.at("action");
        if (action.at("device") == "denon" && (action.at("key") == "turn" || action.at("key") == "mute")) {
            gesture = std::move(action);
            pending.erase("action");
        }
    }
    equipment(data, compression);
    panel.updateView(face, data);
    show();
    auto result = std::exchange(pending, Json::object());
    if (!gesture.is_null() && !result.contains("stop_turns") && face.onRing())
        pending["action"] = std::move(gesture);
    const auto display = sim::displaySettings(face.settings);
    if (display != sim::displaySettings(config.policy)) {
        result["display"] = display;
        config.policy = face.settings;
    }
    return result;
}

Json Dial::exchange(const Json& data, bool deferLevel) {
    widget.acknowledgeInput();
    auto result = advance(data, deferLevel);
    result["follow"] = face.pages.followPlayer;
    if (castReady())
        result["cast_ready"] = true;
    // The keyboard hint covers plain navigation, not chapter or playback buttons.
    const auto pad = irKeypads.find(route.player);
    const bool navigation = route && (pad == irKeypads.end() || pad->second.navigation);
    result["navigation"] =
        navigation ? std::string(name(route.player)) + " / " + route.transport : "No player";
    if (navigation && pad != irKeypads.end()) {
        for (const auto& button : playerButtons)
            if (face.playerFilter.allows(button.key))
                result["navigation_keys"].push_back(button.command);
    }
    result["page"] = face.view == View::pairing     ? "pairing"
                     : face.view == View::shortcuts ? "shortcuts"
                     : face.view == View::choices   ? "choices"
                     : face.view == View::favorites ? "favorites"
                     : face.view == View::network   ? "network"
                     : face.view == View::settings  ? "settings"
                     : face.view == View::scenes    ? "scenes"
                     : face.view == View::keypad    ? "keypad"
                                                    : "home";
    // Include this position in the input version, even between rows.
    result["row"] = double(face.list.position()) / ListWindow::rowHeight;
    if (face.choiceList())
        result["revision"] = face.listRevision;
    if (face.overlay)
        panel.describe(result);
    result["commands"] = Json::parse(lastCommands);
    return result;
}
} // namespace live_room
