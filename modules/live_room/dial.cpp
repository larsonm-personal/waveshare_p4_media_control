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
    if (face.displayKey(key))
        return;
    auto sendToPlayer = [&](const char* command) {
        playerKey = key;
        result["action"] = {{"device", route.device}, {"key", command}, {"routed", true}};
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
        if (route && (face.view == View::home || face.view == View::keypad))
            sendToPlayer(command);
    } else if (face.controls.playback) {
        static const std::pair<Key, const char*> keys[] = {{Key::play, "toggle"},
                                                           {Key::playOnly, "play"},
                                                           {Key::pauseOnly, "pause"},
                                                           {Key::previous, "previous"},
                                                           {Key::next, "next"}};
        for (const auto& [button, name] : keys)
            if (button == key)
                sendToPlayer(name);
    }
}

Dial::Dial(lv_obj_t* screen)
    : config(sim::parseWheel(sim::factorySettings())), widget(screen, 0, 0, [this](Key key) { press(key); }) {
    widget.onSettingsScroll([this](int pixels) {
        face.list.scrollPixels(pixels);
        widget.show(face);
    });
    refresh(Json::object(), 0);
    widget.show(face);
}

void Dial::press(Key key) {
    // Physical input can arrive before the next UART exchange supplies its timestamp.
    if (key == Key::pairEquipment || face.view == View::pairing)
        pairing.press(face, key, pending);
    else if (face.choiceList() || key == Key::shortcuts || equipmentSlot(key) < equipmentKeys.size() ||
             irSlot(key) < irKeys.size())
        tapped = key;
    else
        applyKey(key);
    widget.show(face);
}

void Dial::turn(int steps) {
    if (face.view == View::network)
        return;
    if (face.scrolling()) {
        face.list.turnSettings(steps);
        widget.show(face);
    } else if (steps) {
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

void Dial::equipment(const Json& data) {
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
    if (sceneKey != Key::none) {
        goals.receiver.cancel(now, log, "Scene selected");
        goals.accessories.cancel(now, log, "Scene selected");
        scene.select(std::exchange(sceneKey, Key::none), config, now, log);
    }
    scene.update(data, reading, now, pending);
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
    const bool requested = request == sim::Request::compression;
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
    if (const auto change = goals.receiver.poll(reading, now, log, send)) {
        pending["action"] = {{"device", "denon"}, {"key", "compression"}, {"value", denon::name(*change)}};
    } else if (goals.receiver.pending()) {
        const auto due = goals.receiver.nextCheck();
        pending["check_ms"] = due > now ? due - now : 0;
    }
    volume.handle(data, pending, reading, config.volumeCeilingDb, now, log);
    buttons.show(face, state, goals, now);
    scene.show(face, config, now, pending);
    if (face.view == View::home && face.notice.empty() && reading && reading->zone.volumeDb) {
        if (!config.volumeCeilingDb)
            face.notice = "Set volume limit";
        else if (*reading->zone.volumeDb >= *config.volumeCeilingDb)
            face.notice =
                *reading->zone.volumeDb > *config.volumeCeilingDb ? "Above volume limit" : "Maximum volume";
    }
    if (keyboard.remaining(now))
        pending["notice_ms"] = keyboard.remaining(now);
    if (face.view == View::home && goals.lights.noticeRemaining(now))
        pending["notice_ms"] = goals.lights.noticeRemaining(now);
    if (face.view == View::home && !pending.contains("notice_ms") && goals.receiver.noticeRemaining(now))
        pending["notice_ms"] = goals.receiver.noticeRemaining(now);
    if (data.contains("handset") && !pending.contains("action"))
        handsetFeedback(pending.value("feedback", "Check volume limit"), now, log);
    if (data.contains("handset_result") && !handsetKey.empty())
        handsetFeedback(data.at("handset_result").get<std::string>(), now, log);
}

// The editor runs on a copy. Never feed a preview into the widget, tap queue or retry worker.
Json Dial::editPages(const Json& wheel, const Json& request) const {
    const auto* reading = receiver ? &*receiver : nullptr;
    if (!request.contains("draft")) {
        return wheel_files::buttonEditor(wheel, config,
                                         {request.at("denon").get<bool>(), request.at("shield").get<bool>(),
                                          reading, face.controls.playback, face.controls.navigation, &outlets,
                                          sampled, &goals.lights.linked});
    }
    try {
        const auto checked =
            wheel_files::withSection(wheel, "pages", request.at("draft").get_ref<const std::string&>());
        if (!request.at("preview").get<bool>())
            return checked.at("pages");

        const auto draft = sim::parseWheel(checked);
        auto copy = std::make_unique<Face>(face);
        copy->closeChoices();
        sim::IrPreview previewIr;
        showPages(*copy, draft.pages, previewIr);
        copy->notice.clear();
        sim::Buttons preview;
        preview.configure(draft.pages.equipmentSlots());
        sim::EquipmentActions previewGoals(draft.timing);
        previewGoals.lights.linked = goals.lights.linked;
        preview.show(*copy, {reading, draft.switches, outlets, !outlets.switches.empty(), true}, previewGoals,
                     sampled);
        return Json::parse(dialVectors(*copy));
    } catch (const std::exception&) {
        return nullptr;
    }
}

Json Dial::exchange(const Json& data, const image_remote::Profile* handset) {
    if (data.contains("editor"))
        return {{"editor", editPages(data.at("wheel"), data.at("editor"))}};
    if (data.contains("wheel")) {
        config = sim::parseWheel(data.at("wheel"));
        remotes = data.at("wheel").value("remotes", Json::object());
        handsetKey.clear();
        goals = sim::EquipmentActions(config.timing);
        buttons.configure(config.pages.equipmentSlots());
        outlets = {};
        volume = {};
        scene = {};
        sceneKey = Key::none;
        receiver.reset();
        tapped = Key::none;
        route = {};
        playerKey = Key::none;
        face = Face{};
        pending = Json::object();
    }
    if (data.contains("readings"))
        refresh(data.at("readings"), data.value("now", Millis{}));
    if (data.contains("wheel")) {
        keyboard.configure(face, config, config.pages.shortcuts, [this](const auto& shortcuts) {
            pending["shortcuts"] = page_config::writeShortcuts(shortcuts);
            return true; // The host validates the record, or reloads the last saved wheel.
        });
    }
    if (data.contains("network")) {
        const auto& wifi = data.at("network");
        face.network = NetworkInfo{wifi.value("ssid", ""), wifi.value("ip", ""), wifi.value("webmin", ""),
                                   wifi.value("hint", ""), wifi.value("bars", -1)};
    }
    if (data.contains("pairing"))
        pairing.update(face, data.at("pairing"));
    keyboard.tick(face, data.value("now", Millis{}));
    if (data.contains("guide"))
        keyboard.guide(face, data.at("guide").get<bool>());
    if (data.contains("page")) {
        keyboard.close(face);
        pairing.close(face, pending);
        face.closeChoices();
        const auto page = data.at("page").get<std::string>();
        face.openPage(page == "settings" ? View::settings
                      : page == "scenes" ? View::scenes
                      : page == "keypad" ? View::keypad
                                         : View::home);
        face.list = {0, face.list.count};
        if (page == "pairing")
            pairing.open(face);
        if (page == "shortcuts") {
            face.view = View::settings;
            keyboard.press(face, Key::shortcuts, data.value("now", Millis{}));
        }
    }
    face.notice.clear();
    face.detail.clear();
    face.warning = false;
    widget.show(face);

    if (data.contains("follow")) {
        config.pages.bindings.followPlayer = face.pages.followPlayer = data.at("follow").get<bool>();
    } else if (data.contains("usage")) {
        const auto key = keyboardNavigation(face, data.at("usage").get<unsigned>());
        if (key != Key::none)
            press(key);
    } else if (data.contains("handset")) {
        selectKey(data, handset);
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

    equipment(data);
    widget.show(face);
    auto result = std::exchange(pending, Json::object());
    const auto display = sim::displaySettings(face.settings);
    if (display != sim::displaySettings(config.policy)) {
        result["display"] = display;
        config.policy = face.settings;
    }
    result["follow"] = face.pages.followPlayer;
    result["navigation"] = route ? std::string(name(route.player)) + " / " + route.transport : "No player";
    result["page"] = face.view == View::pairing     ? "pairing"
                     : face.view == View::shortcuts ? "shortcuts"
                     : face.view == View::choices   ? "choices"
                     : face.view == View::network   ? "network"
                     : face.view == View::settings  ? "settings"
                     : face.view == View::scenes    ? "scenes"
                     : face.view == View::keypad    ? "keypad"
                                                    : "home";
    // The host includes this position in its input version, even between rows.
    result["row"] = double(face.list.position()) / ListWindow::rowHeight;
    if (face.choiceList())
        result["revision"] = face.listRevision;
    result["commands"] = Json::parse(liveVectors(face));
    return result;
}
} // namespace live_room
