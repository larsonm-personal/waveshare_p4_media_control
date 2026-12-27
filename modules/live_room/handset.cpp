#include "dial.h"
#include <algorithm>

namespace live_room {
using Json = nlohmann::json;

// The browser supplies drawing coordinates. Only the installed profile can
// turn them into an intent. The transport advertises its connected API keys.
void Dial::selectKey(const Json& data, const image_remote::Profile* profile) {
    using namespace image_remote;
    const auto role = data.at("handset").get<std::string>();
    handsetKey = role;
    auto block = [&](const std::string& message) { pending["feedback"] = message; };
    if (!profile || !remotes.contains(role))
        return block("Remote unavailable");
    const auto& choice = remotes.at(role);
    if (choice.at("profile") != profile->id || choice.at("revision") != profile->revision)
        return block("Reload remote");
    const auto* button = profile->hit(data.at("x").get<double>(), data.at("y").get<double>());
    if (!button)
        return block("No key");
    handsetKey += " / " + button->id;
    if (scene.pending() || goals.receiver.pending() || goals.accessories.pending())
        return block("Room busy");
    const auto& keys = data.at("api_keys");
    const auto key = button->action == Action::ReceiverInput ? "input" : button->value;
    const bool api = std::find(keys.begin(), keys.end(), key) != keys.end();
    const auto transport = image_remote::route(choice, *button, api);
    if (transport.transport == Transport::None)
        return block(transport.value);
    if (transport.transport == Transport::Api && profile->device == Device::Receiver &&
        button->action != Action::ReceiverInput && key != "volume_up" && key != "volume_down" &&
        key != "mute")
        return block("API unavailable");
    auto& action = pending["action"];
    if (transport.transport == Transport::Infrared) {
        const auto& target = choice.at("ir");
        action = {{"device", "home_assistant"},
                  {"key", "infrared"},
                  {"destination", target.at("destination")},
                  {"group", target.at("device")},
                  {"command", transport.value}};
    } else if (profile->device != Device::Receiver) {
        action = {{"device", role}, {"key", key}};
    } else if (button->action == Action::ReceiverInput) {
        action = {{"device", "denon"}, {"key", "input"}, {"input", button->value}};
    } else if (key == "mute") {
        action = {{"device", "denon"}, {"key", "mute"}};
    } else {
        // VolumeControl applies the same ceiling, absolute target and readback as a wheel turn.
        action = {{"device", "denon"}, {"key", "turn"}, {"steps", key == "volume_up" ? 1 : -1}};
    }
}

void Dial::handsetFeedback(const std::string& message, av::Millis now, const puck::OutputLog& log) {
    log.line(now, handsetKey + " - " + message);
    handsetKey.clear();
    pending["feedback"] = message;
    face.notice = message;
    pending["notice_ms"] = 1300;
}
} // namespace live_room
