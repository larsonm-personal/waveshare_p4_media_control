#include "dial.h"
#include <paint.h>
#include <puck_menu.inc>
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

Json Dial::commands() const {
    return drawCommands(presenter);
}

void Dial::applyKey(Key key) {
    auto& result = pending;
    if (face.restore != Restore::confirm &&
        (key == Key::fullRemote || handsetSlot(key) < handsetKeys.size() ||
         (key == Key::pageBack && face.overlay))) {
        if (abi::homeKey(session, face, key) != Key::none)
            panel.request(key);
        return;
    }
    const auto edit = abi::navigate(session, face, PK_MENU_PRESS, key);
    if (edit.consumed) {
        if (edit.reset)
            result["restore"] = true;
        if (face.overlay)
            panel.close(face, session);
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
        abi::navigate(session, face, PK_MENU_OPEN);
    } else if (key == Key::off || key == Key::retryOff || key == Key::cancelScene) {
        sceneKey = key;
    } else if (key == Key::mute) {
        result["action"] = {{"device", "denon"}, {"key", "mute"}};
    } else if (key == Key::louder || key == Key::quieter) {
        result["action"] = {{"device", "denon"}, {"key", "turn"}, {"steps", key == Key::louder ? 1 : -1}};
    } else if (Routing::command(key) & navigation.commands) {
        // Recheck the published capability against the fresh route below.
        if (const char* command = navigationCommand(key)) {
            sendToPlayer(command);
            return;
        }
        for (const auto& button : playbackButtons)
            if (button.key == key)
                sendToPlayer(button.command);
    }
}

namespace {
// Keep the contact ring out of the shared picture and the browser cache.
// It means the puck felt a press, never that equipment acted on it.
constexpr int cueRadius = 39;
lv_area_t cueBounds(const ui::TouchSurface::Sample& p) {
    return {p.x - cueRadius, p.y - cueRadius, p.x + cueRadius, p.y + cueRadius};
}
} // namespace
void Dial::clearCue() {
    if (cue) {
        widget.invalidate(cueBounds(*cue));
        cue.reset();
    }
}

Dial::Dial(lv_obj_t* screen, LoadHandset load)
    : config(sim::parseWheel(sim::factorySettings())), panel(std::move(load)),
      widget(screen, 0, 0, [this](Key key) { press(key); }) {
    widget.onSample([this](lv_event_code_t edge, int x, int y) { surface.record(edge, x, y); });
    widget.onDraw([this](lv_layer_t* layer, int left, int top) {
        presenter.draw(layer, left, top);
        if (cue) {
            const Paint paint{layer, left, top};
            paint.arc(cue->x, cue->y, cueRadius, 5, 0, 360, 0x0a1219);
            paint.arc(cue->x, cue->y, cueRadius - 1, 3, 0, 360, face.settings.theme.accent);
        }
    });
    routing.configure(config);
    refresh(Json::object(), 0);
    show();
}

void Dial::show() {
    // Identical pixels can still hide a new action or a replacement pairing
    // result. Always refresh hit targets before deciding what needs repaint.
    const bool changed = presenter.record(face, &surface);
    widget.onOverlay(face.overlay);
    if (cue && (!surface.current(*cue) || face.overlay))
        clearCue();
    if (!changed)
        return;
    if (face.overlay)
        widget.invalidate();
    else
        presenter.invalidate(widget);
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
        panel.turn(steps, session);
        return;
    }
    motion(surface.event(PK_EDGE_TURN, 0, 0, 0, 0, std::clamp(steps, -32767, 32767)));
}

void Dial::drain() {
    // A complete tap can already be queued. Publish only a hold that
    // survives this batch, so a tap requests just its destination frame.
    std::optional<ui::TouchSurface::Sample> start;
    while (surface.waiting()) {
        const auto point = surface.take();
        if (panel.viewing()) {
            const auto code = point.kind == PK_EDGE_DOWN   ? LV_EVENT_PRESSED
                              : point.kind == PK_EDGE_UP   ? LV_EVENT_RELEASED
                              : point.kind == PK_EDGE_MOVE ? LV_EVENT_PRESSING
                                                           : LV_EVENT_PRESS_LOST;
            panel.pointer(code, point.x, point.y);
        } else {
            const auto result = surface.event(point.kind, point.x, point.y);
            if (point.kind == PK_EDGE_DOWN || !result.pressed) {
                clearCue();
                start.reset();
                if (result.pressed && !result.key)
                    start = point;
            }
            motion(result);
        }
        // A release can change page. Reconcile it before admitting another.
        if (point.kind == PK_EDGE_UP)
            break;
    }
    if (start) {
        cue = start;
        widget.invalidate(cueBounds(*start));
    }
}

void Dial::motion(const PkMotion& input) {
    if (input.key) {
        if (face.overlay)
            panel.request(Key(input.key));
        else
            press(Key(input.key));
    }
    if (input.pixels || input.rows)
        abi::navigate(session, face, PK_MENU_SCROLL, Key::none, View::home,
                      input.pixels - input.rows * ListWindow::rowHeight);
    if (int steps = input.steps) {
        if (pending.contains("action") && pending.at("action").at("key") == "turn")
            steps += pending.at("action").at("steps").get<int>();
        pending["action"] = {{"device", "denon"}, {"key", "turn"}, {"steps", steps}};
    }
}

void Dial::stamp(Json& action, bool handset) {
    // Labels travel with the immutable worker request. A delayed response
    // must not borrow a different player's transport or the next key name.
    if (handset)
        action["origin"] = {{"label", std::exchange(handsetKey, {})}, {"show", notifyDial}};
    if (action.value("routed", false))
        action["origin"] = {
            {"player", route.player}, {"key", std::exchange(playerKey, Key::none)}, {"via", route.transport}};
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
    if (data.contains("player_result")) {
        const auto& receipt = data.at("player_result");
        const auto src = data.find("player_origin");
        const auto playerId = src == data.end() ? route.player : src->at("player").get<Scene>();
        const auto original =
            src == data.end() ? std::exchange(playerKey, Key::none) : src->at("key").get<Key>();
        const std::string via = src == data.end() ? route.transport : src->at("via").get<std::string>();
        if (original != Key::none) {
            if (receipt == "sent")
                log.media(now, playerId, original, via.c_str());
            else if (receipt == "uncertain")
                log.line(now, std::string(name(playerId)) + " " + via +
                                  " uncertain. Check the screen before pressing again.");
            else
                log.line(now, "Player key skipped. " + receipt.get<std::string>());
        }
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
            shortcut = sim::shortcutAction(session, face, keyboard.find(session, face, trigger), now, log);
        if (shortcut.key != Key::none)
            applyKey(shortcut.key);
    }
    const auto* named = shortcut.handset;
    const auto slot = equipmentSlot(key);
    const auto* binding = routing.binding(face, config.pages, slot);
    if (binding)
        named = std::get_if<page_config::HandsetPress>(binding);
    const auto* equipment = binding ? std::get_if<equipment_button::Button>(binding) : shortcut.equipment;
    if (slot < config.pages.buttons.size() && !binding && face.onRing())
        key = Key::none;
    if (named) {
        compression = selectKey(data, named->role, named->button);
        key = Key::none;
    }
    const bool wasPending = scene.pending();
    if (sceneKey != Key::none) {
        direct.cancel(now, log);
        scene.select(session, std::exchange(sceneKey, Key::none), config, now, log);
    }
    scene.update(data, reading, now, pending);
    if (scene.pending() != wasPending)
        updatePlayer();
    if (face.homeScene && *face.homeScene != config.pages.layoutId(scene.homeScene(observedScene)))
        bindHome();
    // A second goal must not compete for the same receiver or outlet.
    const sim::ButtonState state{scene.pending() ? nullptr : reading, config.switches, outlets,
                                 !scene.pending() && !outlets.switches.empty(), true};
    auto choice = buttons.resolve(face, key, equipment, state, direct.feedback(), now, log);
    if (compression && reading)
        choice = {*compression};
    if (std::holds_alternative<std::monostate>(choice.command) && irSlot(key) < irKeys.size()) {
        ir.press(face, key, now, log);
        if (ir.show(face, now))
            pending["notice_ms"] = ir.noticeRemaining(now);
    }
    const bool satisfied = direct.update(choice, state, data, pending, now, log);
    volume.handle(data, pending, reading, config.volumeCeilingDb, now, log);
    buttons.show(face, state, direct.feedback(), now);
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
    direct.show(face, pending);
    if (pending.contains("handset_press") && !pending.contains("action"))
        handsetFeedback(compression && satisfied ? "Already set"
                                                 : pending.value("feedback", "Check volume limit"),
                        now, log);
    if (const auto origin = data.find("handset_origin"); origin != data.end()) {
        handsetKey = origin->at("label").get<std::string>();
        notifyDial = origin->at("show").get<bool>();
    }
    if (data.contains("handset_result") && !handsetKey.empty()) {
        // A matching readback can confirm the level even after a lost HTTP reply.
        const bool confirmed = satisfied && data.contains("delivery") && data.at("delivery") != "unchanged";
        handsetFeedback(confirmed ? "API confirmed" : data.at("handset_result").get<std::string>(), now, log);
    }
}

static NetworkInfo networkInfo(const Json& wifi) {
    return {wifi.value("ssid", ""), wifi.value("ip", ""), wifi.value("webmin", ""), wifi.value("hint", ""),
            wifi.value("bars", -1)};
}

Json Dial::buttonForm(const Json& wheel, const Json& request) {
    const auto* reading = receiver ? &*receiver : nullptr;
    auto editor = wheel_files::buttonEditor(
        wheel.at("pages"), wheel.at("scenes"), config,
        {request.at("denon").get<bool>(), request.at("shield").get<bool>(), reading, face.controls.playback,
         face.controls.navigation, &outlets, sampled, &direct.linked});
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

Dial::PageDraft::PageDraft(const Dial& dial)
    : face(dial.face), receiver(dial.receiver), outlets(dial.outlets), sampled(dial.sampled),
      lights(dial.direct.linked) {
    face.overlay = nullptr;
}

Json Dial::PageDraft::evaluate(const Json& wheel, const Json& request, const WithDisplay& measure) const {
    const auto* reading = receiver ? &*receiver : nullptr;
    try {
        const auto base = request.value("base", uint64_t{0});
        const auto checked = wheel_files::withSection(
            wheel, "pages", request.at("draft").get_ref<const std::string&>(), base, base);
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
        const sim::ButtonFeedback feedback{lights, false, {}};
        const sim::ButtonState state{reading, draft.switches, outlets, !outlets.switches.empty(), true};
        const HomePreview preview{draft.pages, state, feedback, sampled, true, base};
        const auto remotesPreview = std::make_unique<RemotePanel>(*copy);
        return previewCommands(*copy, preview, nullptr, measure, [&](bool viewer) -> const Face& {
            copy->overlay = remotesPreview.get();
            if (viewer)
                remotesPreview->previewControls();
            return *copy;
        });
    } catch (const std::exception&) {
        return nullptr;
    }
}

Json Dial::advance(const Json& data, bool deferLevel) {
    if (data.contains("page") || data.contains("wheel")) {
        surface.invalidate();
        panel.close(face, session);
    }
    if (data.contains("wheel")) {
        config = sim::parseWheel(data.at("wheel"));
        remotes = data.at("wheel").value("remotes", Json::object());
        // Parse installed button maps once during setup. Keep SVG loading
        // lazy, and keep decompression off the first Webmin key press.
        panel.configure(remotes, config.policy.remoteMinButtonPx, config.pages.bindings, session);
        routing.configure(config);
        loadIrKeypads(data.at("wheel"));
        handsetKey.clear();
        direct.configure(config.timing, data.value("now", Millis{}));
        buttons = {};
        observedScene.clear();
        routeIssue.clear();
        outlets = {};
        volume.reset(data.value("now", Millis{}));
        scene = {};
        sceneKey = Key::none;
        receiver.reset();
        tapped = Key::none;
        player = {};
        route = {};
        navigation = {};
        checkTvInput = false;
        playerKey = Key::none;
        face = Face{};
        abi::navigate(session, face, PK_MENU_RESET);
        pending = Json::object();
    }
    if (data.contains("readings"))
        refresh(data.at("readings"), data.value("now", Millis{}));
    face.handsets = panel.installed();
    if (data.contains("wheel")) {
        keyboard.configure(
            session, face, config, config.pages.shortcuts,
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
        abi::navigate(session, face, PK_MENU_OPEN, Key::none,
                      page == "favorites"  ? View::favorites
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
    // Resolve the current target before applying a held or browser gesture.
    // The owner publishes one complete visual result including feedback.
    if (surface.waiting() || data.contains("gesture")) {
        presenter.controls(face, surface);
        drain();
    }

    std::optional<denon::Compression> compression;
    if (data.contains("follow")) {
        config.pages.bindings.followPlayer = face.pages.followPlayer = data.at("follow").get<bool>();
    } else if (data.contains("usage")) {
        const auto key = keyboardNavigation(face, data.at("usage").get<unsigned>());
        if (key != Key::none)
            press(key);
    } else if (data.contains("handset")) {
        const auto role = data.at("handset").get<std::string>();
        compression = selectKey(data, role);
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
        else if (verb == "touch" && input >> x >> y >> toX >> toY) {
            if (panel.viewing() && !widget.touching()) {
                panel.pointer(LV_EVENT_PRESSED, x, y);
                panel.pointer(LV_EVENT_RELEASED, toX, toY);
            } else if (!widget.touching())
                motion(surface.event(PK_EDGE_BROWSER, x, y, toX, toY));
        } else
            throw std::invalid_argument("gesture");
    }

    panel.process(session);
    if (const auto tap = panel.takePress(data))
        compression = selectKey(*tap, tap->at("handset").get<std::string>());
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
    if (const auto action = pending.find("action");
        action != pending.end() && action->value("routed", false)) {
        if (action->at("device") != route.device ||
            !routing.playerKey(playerKey, navigation.commands, face.onRing() || face.view == View::keypad)) {
            pending.erase(action);
            playerKey = Key::none;
        }
    }
    panel.updateView(face, data, session);
    if (data.value("settings_failed", false)) {
        face.notice = "Settings not saved";
        pending["notice_ms"] = 4000;
    }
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

Json Dial::update(const Json& data, bool deferLevel) {
    widget.acknowledgeInput();
    auto result = advance(data, deferLevel);
    result["follow"] = face.pages.followPlayer;
    if (castReady())
        result["cast_ready"] = true;
    // The keyboard hint covers plain navigation, not chapter or playback buttons.
    const auto pad = irKeypads.find(route.player);
    const bool navEnabled = (navigation.commands & Routing::arrows) != 0;
    result["navigation"] =
        navEnabled ? std::string(name(route.player)) + " / " + route.transport : "No player";
    if (navEnabled && pad != irKeypads.end()) {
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
    return result;
}

Json Dial::exchange(const Json& data, bool deferLevel) {
    auto result = update(data, deferLevel);
    prepareViewer();
    result["commands"] = commands();
    return result;
}
} // namespace live_room
