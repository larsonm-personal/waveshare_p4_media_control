#include "webos.h"
#include <algorithm>
#include <cctype>
#include <utility>

namespace webos {
using namespace std::chrono_literals;
namespace {
struct Button {
    const char* name;
    const char* wire;
};
constexpr Button buttons[] = {{"up", "UP"},
                              {"down", "DOWN"},
                              {"left", "LEFT"},
                              {"right", "RIGHT"},
                              {"select", "ENTER"},
                              {"home", "HOME"},
                              {"back", "BACK"},
                              {"settings", "QMENU"},
                              {"channel_up", "CHANNELUP"},
                              {"channel_down", "CHANNELDOWN"},
                              {"guide", "GUIDE"},
                              {"home_hub", "INPUT_HUB"},
                              {"netflix", "NETFLIX"},
                              {"prime", "AMAZON"},
                              {"more", "SCREEN_REMOTE"},
                              {"tv_cc", "CC"},
                              {"info", "INFO"},
                              {"exit", "EXIT"},
                              {"play", "PLAY"},
                              {"pause", "PAUSE"},
                              {"stop", "STOP"},
                              {"rewind", "REWIND"},
                              {"forward", "FASTFORWARD"},
                              {"red", "RED"},
                              {"green", "GREEN"},
                              {"yellow", "YELLOW"},
                              {"blue", "BLUE"}};
constexpr char pointerEndpoint[] = "com.webos.service.networkinput/getPointerInputSocket";

std::string field(const Json& object, const char* name) {
    auto pos = object.find(name);
    return pos != object.end() && pos->is_string() ? pos->get<std::string>() : std::string{};
}

bool validId(const std::string& id) {
    return !id.empty() && id.size() <= 64 && std::all_of(id.begin(), id.end(), [](unsigned char c) {
        return std::isalnum(c) || c == '-' || c == '_';
    });
}

Json registration(const std::string& key) {
    Json manifest{{"appVersion", "1.0"},
                  {"manifestVersion", 1},
                  {"permissions",
                   {"CONTROL_AUDIO", "CONTROL_INPUT_MEDIA_PLAYBACK", "CONTROL_INPUT_TV",
                    "CONTROL_MOUSE_AND_KEYBOARD", "READ_RUNNING_APPS", "READ_INPUT_DEVICE_LIST",
                    "READ_POWER_STATE", "READ_SETTINGS", "READ_APP_STATUS", "CONTROL_POWER"}}};
    Json payload{{"forcePairing", false}, {"pairingType", "PROMPT"}, {"manifest", std::move(manifest)}};
    if (!key.empty())
        payload["client-key"] = key;
    return {{"type", "register"}, {"id", "register"}, {"payload", std::move(payload)}};
}
} // namespace

void Client::close() {
    ++revision;
    input.close();
    control.close();
    key.clear();
    power.clear();
    app.clear();
    model.clear();
    sound.clear();
    inputs.clear();
    appPorts.clear();
    collecting.clear();
}

Registration Client::connect(lan::Peer host, const std::string& savedKey, const std::string& client,
                             const std::function<bool()>& cancelled) {
    close();
    const bool pairing = savedKey.empty();
    if (pairing && !host.enroll)
        return Registration::rejected;
    peer = std::move(host);
    const Json hello{
        {"type", "hello"}, {"id", "hello"}, {"payload", {{"appName", client}, {"deviceModel", client}}}};
    if (!control.open(peer, 3001, "/") || !control.send(hello.dump()))
        return Registration::offline;

    bool sent = false;
    auto deadline = Clock::now() + 8s;
    while (Clock::now() < deadline) {
        if (cancelled && cancelled()) {
            close();
            return Registration::cancelled;
        }
        std::string data;
        const auto received = control.receive(data, 100);
        if (received == lan::Read::disconnected)
            break;
        if (received == lan::Read::idle)
            continue;
        auto reply = Json::parse(data, nullptr, false);
        const auto type = field(reply, "type");
        if (!sent && type == "hello") {
            if (!control.send(registration(savedKey).dump()))
                break;
            sent = true;
            deadline = Clock::now() + (pairing ? 120s : 8s);
        } else if (sent && type == "registered" && reply.contains("payload")) {
            key = field(reply.at("payload"), "client-key");
            if (key.empty())
                key = savedKey;
            if (key.empty() || key.size() > 512 || !listen())
                break;
            return Registration::connected;
        } else if (type == "error" || (sent && type == "response" && !pairing)) {
            close();
            return Registration::rejected;
        }
    }
    close();
    return Registration::offline;
}

bool Client::send(const std::string& id, const char* endpoint, bool subscribe, const Json& payload) {
    const Json request{{"type", subscribe ? "subscribe" : "request"},
                       {"id", id},
                       {"uri", std::string("ssap://") + endpoint},
                       {"payload", payload}};
    return control.send(request.dump());
}

bool Client::listen() {
    nextPing = Clock::now() + 10s;
    nextInput = Clock::now() + 5s;
    return send("pointer", pointerEndpoint) &&
           send("power", "com.webos.service.tvpower/power/getPowerState", true) &&
           send("foreground", "com.webos.applicationManager/getForegroundAppInfo", true) &&
           send("inputs", "tv/getExternalInputList", true) && send("system", "system/getSystemInfo") &&
           send("sound", "com.webos.service.apiadapter/audio/getSoundOutput", true);
}

bool Client::activateInput(std::string_view url) {
    // The TV issues a session-specific path. Do not redirect a paired session
    // to a different device or carry the registration key on the input socket.
    const auto base = "wss://" + peer.host + ":3001";
    if (!url.starts_with(base + "/") || url.size() > 1024 || url.find_first_of("\r\n ") != url.npos)
        return false;
    return input.open(peer, 3001, std::string(url.substr(base.size())));
}

bool Client::on() const {
    if (!connected())
        return false;
    if (power.empty())
        return !app.empty();
    return power.find("Power Off") == power.npos && power.find("Standby") == power.npos &&
           power.find("Suspend") == power.npos;
}
std::string Client::currentInput() const {
    return on() ? field(appPorts, app.c_str()) : std::string{};
}

bool Client::update(const Json& message) {
    if (!message.is_object())
        return false;
    const auto id = field(message, "id");
    const auto data = message.find("payload");
    if (data == message.end() || !data->is_object())
        return true;
    if (id == "pointer") {
        const auto url = field(*data, "socketPath");
        if (!url.empty())
            activateInput(url);
    } else if (id == "power" || id == "foreground") {
        auto& value = id == "power" ? power : app;
        auto next = field(*data, id == "power" ? "state" : "appId");
        if (value != next)
            ++revision;
        value = std::move(next);
    } else if (id == "system")
        model = field(*data, "modelName");
    else if (id == "sound")
        sound = field(*data, "soundOutput");
    else if (id == "inputs" && data->contains("devices") && data->at("devices").is_array()) {
        const auto before = currentInput();
        inputs.clear();
        appPorts.clear();
        for (const auto& port : data->at("devices")) {
            const auto name = field(port, "id"), appId = field(port, "appId"), label = field(port, "label");
            if (!validId(name))
                continue;
            inputs[name] = label.empty() ? name : label;
            if (!appId.empty())
                appPorts[appId] = name;
        }
        if (before != currentInput())
            ++revision;
    } else if (!collecting.empty() && id.starts_with(collecting)) {
        const auto keyName = id.substr(collecting.size());
        if (!settings.contains(keyName))
            return true;
        const auto values = data->find("settings");
        if (values != data->end() && values->contains(keyName)) {
            const auto& value = values->at(keyName);
            if (value.is_number_integer() || value.is_boolean() ||
                (value.is_string() && value.get_ref<const std::string&>().size() <= 48)) {
                settings[keyName] = {{"value", value}};
                return true;
            }
        }
        settings[keyName] = {{"issue", "Not reported"}};
    }
    return true;
}

bool Client::poll(int waitMs) {
    if (!connected())
        return false;
    std::string data;
    const auto read = control.receive(data, waitMs);
    if (read == lan::Read::disconnected ||
        (read == lan::Read::message && !update(Json::parse(data, nullptr, false)))) {
        close();
        return false;
    }
    if (input.connected())
        input.receive(data);
    const auto now = Clock::now();
    if (on() && !input.connected() && now >= nextInput) {
        nextInput = now + 5s;
        if (!send("pointer", pointerEndpoint))
            return false;
    }
    if (now >= nextPing) {
        nextPing = now + 10s;
        if (!control.ping())
            return false;
        if (input.connected())
            input.ping();
    }
    return true;
}

Json Client::observation() const {
    if (!connected())
        return {{"error", "TV disconnected. Power unknown."}};
    Json result{{"model", model}, {"power", power}};
    if (!power.empty() || !app.empty())
        result["on"] = on();
    if (on()) {
        if (!app.empty())
            result["app_id"] = app;
        if (!sound.empty())
            result["sound_output"] = sound;
        const auto source = currentInput();
        if (!source.empty()) {
            result["input_id"] = source;
            result["input_label"] = inputs.at(source);
        }
    }
    return result;
}

Json Client::keys() const {
    auto available = Json::array();
    if (!on() || !input.connected())
        return available;
    for (const auto& button : buttons)
        available.push_back(button.name);
    for (unsigned i = 0; i <= 9; ++i)
        available.push_back(std::to_string(i));
    available.push_back("wheel_up");
    available.push_back("wheel_down");
    return available;
}

Delivery Client::press(std::string_view name) {
    if (!on() || !input.connected())
        return Delivery::unavailable;
    std::string packet;
    if (name == "wheel_up" || name == "wheel_down")
        packet = "type:scroll\ndx:0\ndy:" + std::string(name == "wheel_up" ? "-1" : "1") + "\n\n";
    else {
        std::string keyName;
        for (const auto& button : buttons)
            if (name == button.name)
                keyName = button.wire;
        if (name.size() == 1 && name[0] >= '0' && name[0] <= '9')
            keyName = name;
        if (keyName.empty())
            return Delivery::unavailable;
        packet = "type:button\nname:" + keyName + "\n\n";
    }
    return input.send(std::move(packet)) ? Delivery::submitted : Delivery::uncertain;
}

Delivery Client::selectInput(const std::string& id) {
    if (!on() || !inputs.contains(id))
        return Delivery::unavailable;
    if (currentInput() == id)
        return Delivery::unchanged;
    if (send("switch" + std::to_string(++serial), "tv/switchInput", false, {{"inputId", id}})) {
        const auto deadline = Clock::now() + 3s;
        while (Clock::now() < deadline && poll(80) && on())
            if (currentInput() == id)
                return Delivery::confirmed;
    }
    return Delivery::uncertain;
}

Json Client::picture(const std::string& group) {
    if (!on() || app.empty() || power == "Screen Off")
        return {};
    const auto observed = app;
    Json requested = {"pictureMode"};
    if (group == "motion")
        requested.insert(requested.end(), {"truMotionMode", "truMotionJudder", "truMotionBlur"});
    else if (group == "upscaling")
        requested.insert(requested.end(), {"superResolution", "ai_Picture"});
    else if (group == "brightness")
        requested.insert(requested.end(),
                         {"backlight", "brightness", "peakBrightness", "energySaving", "ai_Brightness"});
    else
        return {};
    collecting = "settings" + std::to_string(++serial) + ".";
    settings = Json::object();
    for (const auto& item : requested) {
        const auto& name = item.get_ref<const std::string&>();
        settings[name] = nullptr;
        if (!send(collecting + name, "settings/getSystemSettings", false,
                  {{"category", name.starts_with("ai_") ? "aiPicture" : "picture"}, {"keys", {name}}}))
            return {};
    }
    const auto deadline = Clock::now() + 4s;
    while (Clock::now() < deadline &&
           std::any_of(settings.begin(), settings.end(), [](const auto& value) { return value.is_null(); })) {
        if (!poll(100) || !on() || app != observed)
            return {};
    }
    collecting.clear();
    for (auto& item : settings)
        if (item.is_null())
            item = {{"issue", "Timed out"}};
    return {{"source", {{"model", model}, {"input", currentInput()}, {"app", app}, {"sound", sound}}},
            {"settings", settings}};
}
} // namespace webos
