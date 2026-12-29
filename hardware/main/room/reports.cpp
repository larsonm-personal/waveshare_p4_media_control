#include "room.h"
#include "wake.h"
#ifdef PUCK_BOARD_RELEASE
#include "updates/session.h"
#endif
#include <ctime>
#include <sstream>

namespace live_room {
namespace {
bool oneOf(const std::string& key, std::initializer_list<const char*> values) {
    return std::find(values.begin(), values.end(), key) != values.end();
}
// Only these fields can come from the browser. In particular the browser
// cannot submit readings, a transport, an equipment action or a receipt.
Json control(const Json& form) {
    if (form.contains("handset")) {
        const auto role = form.at("handset").get<std::string>();
        const auto x = form.at("x").get<double>(), y = form.at("y").get<double>();
        if (oneOf(role, {"receiver", "tv", "shield", "disc"}) && x >= 0 && x <= 65535 && y >= 0 && y <= 65535)
            return {{"handset", role}, {"x", x}, {"y", y}};
    } else if (form.contains("page")) {
        const auto page = form.at("page").get<std::string>();
        if (oneOf(page,
                  {"home", "favorites", "keypad", "settings", "scenes", "shortcuts", "pairing", "network"}))
            return {{"page", page}};
    } else if (form.contains("remote")) {
        const auto remote = form.at("remote").get<std::string>();
        const auto key = form.at("key").get<std::string>();
        if (oneOf(remote, {"tv", "shield"}) &&
            oneOf(key, {"up", "down", "left", "right", "select", "back", "home", "toggle", "settings"}))
            return {{"remote", remote}, {"key", key}};
    } else if (form.contains("guide"))
        return {{"guide", form.at("guide").get<bool>()}};
    else if (form.contains("follow"))
        return {{"follow", form.at("follow").get<bool>()}};
    else if (form.contains("usage")) {
        const auto value = form.at("usage").get<int>();
        if (form.contains("modifier")) {
            const auto mod = form.at("modifier").get<std::string>();
            if (value >= 4 && value <= 101 && (mod == "ctrl" || mod == "alt"))
                return {
                    {"shortcut",
                     {{"usage", value}, {"ctrl", mod == "ctrl"}, {"shift", form.at("shift").get<bool>()}}}};
        } else if (value == 0x28 || value == 0x29 || value == 0x4a || (value >= 0x4f && value <= 0x52) ||
                   value == 0x58)
            return {{"usage", value}};
    } else if (form.contains("gesture")) {
        const auto gesture = form.at("gesture").get<std::string>();
        if (gesture.size() <= 64) {
            std::istringstream parser(gesture);
            std::string command;
            int n;
            parser >> command;
            if (command == "turn" && parser >> n && n && -6 <= n && n <= 6 && parser.eof())
                return {{"gesture", gesture}};
            if (command == "touch") {
                for (int i = 0; i < 4; ++i)
                    if (!(parser >> n) || n < 0 || n >= 466)
                        throw Problem{"Tap outside the dial."};
                if (parser.eof())
                    return {{"gesture", gesture}};
            }
        }
    }
    throw Problem{"Invalid input."};
}
} // namespace

Json Room::dialView() const {
    // The room owner keeps this revision stable through the copy. Only
    // font measurement and access to LVGL state require the display lock.
    if (prepared != picture) {
        if (!dial->reuseViewer()) {
            DisplayLock lock;
            dial->prepareViewer();
        }
        timing::Span encode("commands");
        commands = dial->commands();
        prepared = picture;
    }
    auto view = frame;
    view["commands"] = commands;
    view["version"] = std::to_string(version);
    view["serial"] = published;
    view["paint"] = picture;
    view["handsets"] = settings.handsets();
    return view;
}

Json Room::state(const Browser& browser) const {
    Json connected = Json::object(), checked = Json::object(), addresses = Json::object();
    const auto now = nowMs();
    for (auto name : {"denon", "tv", "shield", "home_assistant"}) {
        const auto it = devices.find(name);
        const bool bound = it != devices.end() && it->second.linked();
        connected[name] = bound;
        if (!bound)
            continue;
        const auto& device = it->second;
        const auto& config = device.config;
        addresses[name] = config.value("host", config.value("origin", ""));
        if (device.sample.sampled)
            checked[name] = std::time(nullptr) - int((now - device.sample.sampled) / 1000);
    }
    auto view = dialView();
    view["output"] = output;
    view["hasSceneHistory"] = !history.empty();
    view["colors"] =
        settings.wheel.at("display").value("theme", Json::object()).value("colors", Json::object());
    Json result{{"connected", std::move(connected)},
                {"readings", readings},
                {"checked", std::move(checked)},
                {"watch", {{"active", watch}}},
                {"cast", {{"active", !castRoute.is_null()}, {"message", castMessage}}},
                {"dial", std::move(view)},
                {"pairing", browser.setup},
                {"message", message},
                {"remoteError", settings.warning}};
    if (capture.active())
        result["denonRecording"] = capture.status(browser.id);
    if (browser.setup) {
        const auto origin = addresses.value("home_assistant", "");
        result["profile"]["ha"] = {{"origin", origin}, {"enrolled", !origin.empty()}};
        result["savedAddresses"] = std::move(addresses);
        result["pairingSeconds"] = {{"tv", 120}, {"shield", 90}, {"home_assistant", 300}};
        result["volumeLimit"] = volumeLimit();
        auto roles = Json::object();
        for (const auto& role : settings.roles().switches)
            roles[role.id] = role.label;
        result["roles"] = std::move(roles);
    }
    return result;
}
Json Room::input(const Browser& browser, const Json& form) {
    if (form.value("version", "") != std::to_string(version))
        throw Problem{"The room changed. Tap again.", 409};
    if (form.contains("handset") && form.value("revision", "") != settings.revision)
        throw Problem{"Reopen the remote.", 409};
    auto event = control(form);
    if (frame.at("page") == "pairing" && !browser.setup && !event.contains("page"))
        throw Problem{"Unlock setup first.", 403};
    advance(std::move(event), 0, &browser.id);
    // Never make acknowledgement wait for an SVG projection or a copy
    // of the equipment reports. Read the newest public image independently.
    auto receipt = frame;
    receipt["version"] = std::to_string(version);
    receipt["serial"] = published;
    Json result{{"dial", std::move(receipt)}, {"message", message}, {"pairing", browser.setup}};
    if (!openForm.empty())
        result["setupDevice"] = openForm;
    result["inputVersion"] = result.at("dial").at("version");
    return result;
}
Json Room::volumeLimit() const {
    const auto receiver = settings.saved.get("denon");
    if (receiver.empty())
        return nullptr;
    return {{"host", receiver.at("host")},
            {"model", receiver.at("model")},
            {"db", settings.wheel.at("volume_ceiling_db")}};
}
void Room::remember(Json& result, bool follow) {
    timing::Span save("localSave");
    if (result.contains("display") && !result.contains("shortcuts") && !follow) {
        timing::Span check("encodeWheel");
        auto edit = Settings::Edit::display(settings.wheel, result.at("display"));
        check.finish();
        settings.install(std::move(edit));
        message = "Settings saved.";
        return;
    }
    auto edited = settings.wheel;
    if (result.contains("display"))
        edited["display"].update(result.at("display"));
    if (result.contains("shortcuts"))
        edited["pages"]["shortcuts"] = result.at("shortcuts");
    if (follow)
        edited["pages"]["keypad"]["keyboard"] = result.at("follow").get<bool>() ? "follow player" : "off";
    settings.apply(std::move(edited));
    message = "Settings saved.";
}

Json Room::buttons(const Json& form, bool post, std::unique_lock<std::mutex>& lock, timing::Span& span) {
    // Bind a draft to this boot, the complete saved wheel (including local
    // edits) and the equipment used to build the button choices. A new
    // screen timeout need not invalidate the browser's cached handset art.
    const auto draftVersion = [this] {
        return settings.revision + "-" + std::to_string(settings.generation) + "-" +
               std::to_string(editorGeneration);
    };
    if (!post) {
        DisplayLock display;
        auto editor = dial->buttonForm(settings.wheel, {{"denon", !settings.saved.get("denon").empty()},
                                                        {"shield", !settings.saved.get("shield").empty()}});
        editor["revision"] = draftVersion();
        return editor;
    }
    if (form.at("revision") != draftVersion())
        throw Problem{"Reopen Edit buttons.", 409};
    const auto action = form.at("action").get<std::string>();
    if ((action != "preview" && action != "apply") ||
        form.at("draft").get_ref<const std::string&>().size() > 16384)
        throw Problem{"Check the page definition."};

    // One HTTPS handler owns the request. A preview sees a point-in-time
    // public copy. The owner can continue with local touches, worker replies
    // and deadlines while we validate or build a multi-page preview.
    const auto generation = editorGeneration;
    const Json request{{"draft", form.at("draft")},
                       {"preview", action == "preview"},
                       {"network", network},
                       {"base", generation}};
    auto base = settings.wheel;
    std::unique_ptr<Dial::PageDraft> draft;
    {
        DisplayLock display;
        draft = std::make_unique<Dial::PageDraft>(*dial);
    }
    span.finish();
    lock.unlock();
    Json result;
    {
        timing::Span preview("editor");
        result = draft->evaluate(base, request, [](const auto& measure) {
            DisplayLock display;
            measure();
        });
    }
    draft.reset();
    if (result.is_null())
        throw Problem{"Check the page actions and exits. Saved buttons are unchanged."};

    std::optional<Settings::Edit> edit;
    if (action == "apply") {
        auto wheel = base;
        wheel["pages"] = std::move(result);
        edit = Settings::validate(base, std::move(wheel));
    }
    timing::Span publish("publish");
    lock.lock();
    publish.acquired();
#ifdef PUCK_BOARD_RELEASE
    if (maintenance::screen != maintenance::Screen::room)
        throw Problem{"Finish setup on the puck.", 409};
#endif
    if (form.at("revision") != draftVersion() || base != settings.wheel)
        throw Problem{"Reopen Edit buttons.", 409};
    if (!edit)
        return result;
    settings.install(std::move(*edit));
    settings.changed();
    configure();
    return Json::object();
}

Json Room::limit(const Browser& browser, const Json& form, std::unique_lock<std::mutex>& lock,
                 timing::Span& span) {
    if (!browser.setup)
        throw Problem{"Confirm the Webmin password to change equipment.", 403};
    const auto current = volumeLimit();
    if (current.is_null() || form.at("previous") != current)
        throw Problem{"The receiver or limit changed. Try again.", 409};
    if (current.at("db") == form.at("db"))
        return state(browser);
    auto base = settings.wheel;
    // Keep the draft tied to the pairing window and its original target
    // while validation runs without the owner. Call only under the lock.
    const auto canPublish = [this, &current, &base, &browser, generation = settings.generation,
                             choices = editorGeneration, window = setupId] {
        return window == setupId && setupOwner == browser.id && nowMs() < setupUntil &&
               generation == settings.generation && choices == editorGeneration && current == volumeLimit() &&
               base == settings.wheel;
    };
    span.finish();
    lock.unlock();
    auto wheel = base;
    wheel["volume_ceiling_db"] = form.at("db");
    auto edit = Settings::validate(base, std::move(wheel));

    timing::Span publish("publish");
    lock.lock();
    publish.acquired();
#ifdef PUCK_BOARD_RELEASE
    if (maintenance::screen != maintenance::Screen::room)
        throw Problem{"Finish setup on the puck.", 409};
#endif
    if (!canPublish())
        throw Problem{"The receiver or limit changed. Try again.", 409};

    // Withdraw the old permission before flash work. A preflight can finish
    // on the receiver task even while this handler owns the controller.
    devices.at("denon").worker.revoke(dial->levelTicket().operation);
    dial->cancelLevel(nowMs());
    pending.erase("level_result");
    levelEvidence = {};
    settings.install(std::move(edit));
    const auto& ceiling = settings.wheel.at("volume_ceiling_db");
    dial->volumeLimit(ceiling.is_null() ? std::nullopt : std::optional(ceiling.get<double>()));
    ++controlGeneration;
    ++version;
    // As with a full configuration, leave setup on Home. The next
    // encoder turn now controls the receiver, not the setup list.
    advance({{"page", "home"}, {"readings", readings}});
    return state(browser);
}

void Room::refresh(const std::string& name) {
    if (auto it = devices.find(name); it != devices.end())
        it->second.worker.refresh();
}

Json Room::api(const std::string& session, const std::string& action, const Json& form, bool post) {
    timing::Span span(action == "state"   ? "state"
                      : action == "dial"  ? "dial"
                      : action == "input" ? "input"
                                          : "api");
    std::unique_lock guard(owner);
    span.acquired();
    // A POST may publish a new deadline while the room task is asleep.
    // Its wake token survives until the task can acquire the owner.
    if (post)
        wake::signal();
    const auto now = nowMs();
    if (setupUntil && now >= setupUntil)
        endSetup();
    if (capture.active() && now >= capture.deadline())
        capture.tick(now);
    if (post && action == "logout") {
        if (session == controlBrowser) {
            controlBrowser.clear();
            ++wake::browserEpoch;
        }
        if (session == setupOwner)
            endSetup();
        if (attempt && attempt->owner == session) {
            if (!attempt->complete)
                bind(attempt->device);
            cancelAttempt();
        }
        if (capture.owns(session))
            capture.discard();
        return Json::object();
    }
#ifdef PUCK_BOARD_RELEASE
    if (maintenance::screen != maintenance::Screen::room)
        throw Problem{"Finish setup on the puck.", 409};
#endif
    // The HTTPS handler has already verified the password for a new window.
    if (post && action == "allow-pairing") {
        const auto allow = form.at("allow").get<bool>();
        if (allow || session == setupOwner)
            endSetup();
        if (allow) {
            const auto window = dial->review({0, 0, 0, PK_REVIEW_OPEN, 0}, now);
            if (!window.operation)
                throw Problem{"Could not open setup.", 409};
            setupId = window.operation;
            setupUntil = window.deadline_ms;
            setupOwner = session;
            ++published;
        }
    }
    const Browser browser{session, setupId && session == setupOwner};
    if (action == "dial") {
        if (post)
            throw Problem{"Read the dial with GET.", 400};
        // Web::api has already checked the browser session and its scope.
        if (form.is_string() && form == std::to_string(published))
            return nullptr;
        return {{"dial", dialView()}, {"pairing", browser.setup}};
    }
    if (!post && action == "state")
        return state(browser);
    if (!post && action == "scene-history") {
        timing::Span snapshot("historyRead");
        return {{"events", history}, {"dropped", dropped}};
    }
    if (action == "buttons")
        return buttons(form, post, guard, span);
    if (post && action == "input")
        return input(browser, form);
    if (post && action == "volume-limit")
        return limit(browser, form, guard, span);
    if (post && action == "remote-view")
        return settings.drawings();
    if (post && action == "remote-position") {
        if (form.at("revision") != settings.revision)
            throw Problem{"Reopen the remote.", 409};
        const auto role = form.at("role").get<std::string>();
        settings.remember(role, form.at("view"));
        ++published;
        {
            timing::Span flush("positionSave");
            settings.flush();
        }
        if (frame.value("panel_role", "") == role)
            advance({{"remote_views", {{role, form.at("view")}}}});
        return state(browser);
    }
    if (post && action == "denon-recording")
        return recording(browser, form);
    if (post && action == "cast") {
        const auto op = form.at("action").get<std::string>();
        if (op != "start" && op != "stop")
            throw Problem{"Choose Start or Stop for Cast."};
        watchCast(op == "start");
        castMessage.clear();
        advance({{"readings", readings}});
        return state(browser);
    }
    if (post && action == "refresh") {
        for (auto& [name, device] : devices)
            device.worker.refresh();
        return state(browser);
    }
    if (post && action == "watch") {
        const auto active = form.at("active").get<bool>();
        if (watch == active)
            return state(browser);
        watch = active;
        cancelAttempt();
        enrollment.reset();
        sceneBusy = false;
        for (const auto& item : devices)
            bind(item.first);
        observe(nowMs());
        advance({{"readings", readings}});
        return state(browser);
    }
    if (post && action == "allow-pairing")
        return state(browser);
    if (post && action == "operation")
        return poll(browser, form);
    return settingsApi(browser, action, form, post);
}
} // namespace live_room
