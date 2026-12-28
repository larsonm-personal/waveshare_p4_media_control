#include "room.h"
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
    Json view = frame;
    view["version"] = std::to_string(version);
    view["output"] = output;
    view["hasSceneHistory"] = !history.empty();
    view["handsets"] = settings.handsets();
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
    {
        DisplayLock guard;
        if (dial->touching())
            throw Problem{"Puck in use. Try again.", 409};
    }
    message.clear();
    openForm.clear();
    advance(std::move(event));
    auto result = state(browser);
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

Json Room::buttons(const Json& form, bool post) {
    Json request;
    if (post) {
        if (form.at("revision") != settings.revision)
            throw Problem{"Reopen Edit buttons.", 409};
        const auto action = form.at("action").get<std::string>();
        if ((action != "preview" && action != "apply") ||
            form.at("draft").get_ref<const std::string&>().size() > 16384)
            throw Problem{"Check the page definition."};
        request = {{"draft", form.at("draft")}, {"preview", action == "preview"}, {"network", network}};
    } else
        request = {{"denon", !settings.saved.get("denon").empty()},
                   {"shield", !settings.saved.get("shield").empty()}};
    Json result;
    {
        DisplayLock guard;
        result = dial->editPages(settings.wheel, request);
    }
    if (result.is_null())
        throw Problem{"Check the page actions and exits. Saved buttons are unchanged."};
    if (!post) {
        result["revision"] = settings.revision;
        return result;
    }
    if (request.at("preview").get<bool>())
        return result;
    auto wheel = settings.wheel;
    wheel["pages"] = std::move(result);
    settings.apply(std::move(wheel));
    settings.changed();
    configure();
    return Json::object();
}

void Room::refresh(const std::string& name) {
    if (auto it = devices.find(name); it != devices.end())
        it->second.worker.refresh();
}

Json Room::api(const std::string& session, const std::string& action, const Json& form, bool post) {
    std::lock_guard guard(owner);
    const auto now = nowMs();
    if (setupUntil && now >= setupUntil)
        endSetup();
    if (post && action == "logout") {
        if (session == setupOwner)
            endSetup();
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
            setupOwner = session;
            setupUntil = now + 5 * 60000;
        }
    }
    const Browser browser{session, session == setupOwner};
    if (!post && action == "state")
        return state(browser);
    if (!post && action == "scene-history")
        return {{"events", history}, {"dropped", dropped}};
    if (action == "buttons")
        return buttons(form, post);
    if (post && action == "input")
        return input(browser, form);
    if (post && action == "remote-view")
        return settings.drawings();
    if (post && action == "remote-position") {
        if (form.at("revision") != settings.revision)
            throw Problem{"Reopen the remote.", 409};
        const auto role = form.at("role").get<std::string>();
        settings.remember(role, form.at("view"));
        settings.flush();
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
        attempt.reset();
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
