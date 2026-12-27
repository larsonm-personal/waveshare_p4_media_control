#include "schema.h"

namespace image_remote {
bool validTvInputId(const std::string& id) {
    return !id.empty() && id.size() <= 64 &&
           id.find_first_not_of("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_-") ==
               std::string::npos;
}

namespace schema {
namespace {
bool volumeKey(const string& name) {
    return oneOf(name, {"volume_up", "volume_down", "mute"});
}

// These are short key intents, never client commands or proof of support.
bool key(Device target, const string& name) {
    if (oneOf(name, {"up", "down", "left", "right", "select", "back"}))
        return true;
    if (target != Device::Receiver && name == "home")
        return true;
    if ((target == Device::Receiver || target == Device::Tv) && volumeKey(name))
        return true;
    if (target == Device::Disc || target == Device::Tv) {
        if (oneOf(name, {"red", "green", "yellow", "blue"}) ||
            (name.size() == 1 && name[0] >= '0' && name[0] <= '9'))
            return true;
    }
    switch (target) {
    case Device::Receiver:
        return oneOf(name, {"info", "option", "setup", "setup_open", "setup_close", "page_up", "page_down",
                            "previous", "next", "toggle", "movie", "music", "game", "pure", "hdmi_out", "usb",
                            "internet_radio"});
    case Device::Tv:
        return oneOf(name, {"guide", "more", "channel_up", "channel_down", "home_hub", "input", "settings",
                            "netflix", "prime", "wheel_up", "wheel_down", "tv_cc", "info", "exit", "play",
                            "pause", "stop", "rewind", "forward"});
    case Device::Disc:
        return oneOf(name, {"audio", "cc", "disc_menu", "status", "playback_info", "internet", "space",
                            "cancel", "rewind", "play", "forward", "previous", "pause", "next", "stop",
                            "popup_menu", "hdr", "top_menu", "option"});
    case Device::Shield:
        return oneOf(name, {"toggle", "forward", "rewind", "play", "pause", "previous", "next", "app_menu",
                            "settings", "captions_toggle"});
    }
    return false;
}

} // namespace

void readBinding(const Json& obj, Device target, Button& b) {
    require(obj.contains("action") != obj.contains("unavailable"),
            "Choose one action or unavailable reason for " + b.id);
    if (obj.contains("unavailable")) {
        b.value = text(obj, "unavailable");
        return;
    }
    const auto& a = obj.at("action");
    const auto kind = text(a, "action");
    if (kind == "remote.key") {
        fields(a, {"action", "key"});
        b.action = Action::Key;
        b.value = text(a, "key");
        require(key(target, b.value), "Unknown remote key for " + b.id);
    } else if (kind == "receiver.volume") {
        fields(a, {"action", "key"});
        b.action = Action::ReceiverVolume;
        b.value = text(a, "key");
        require(volumeKey(b.value), "Unknown receiver volume key for " + b.id);
    } else if (kind == "receiver.compression") {
        fields(a, {"action", "value"});
        b.action = Action::ReceiverCompression;
        b.value = text(a, "value");
        require(oneOf(b.value, {"off", "low", "medium", "high", "auto"}),
                "Unknown receiver compression level for " + b.id);
    } else if (kind == "remote.ir") {
        fields(a, {"action"});
        b.action = Action::Infrared;
    } else if (kind == "tv.input") {
        fields(a, {"action", "value"});
        b.action = Action::TvInput;
        b.value = text(a, "value");
        require(validTvInputId(b.value), "Expected a TV input ID for " + b.id);
    } else if (kind == "receiver.input") {
        fields(a, {"action", "value"});
        b.action = Action::ReceiverInput;
        b.value = text(a, "value");
        require(oneOf(b.value, {"BD", "MPLAY", "SAT/CBL", "BT", "TV", "NET", "GAME", "AUX1", "AUX2", "CD",
                                "PHONO", "TUNER"}),
                "Unknown receiver input for " + b.id);
    } else {
        throw std::runtime_error("Unknown remote action for " + b.id);
    }
}

} // namespace schema

namespace {
using namespace schema;

void checkName(const string& name) {
    require(name.size() <= 64 && name.front() != ' ' && name.back() != ' ' &&
                name.find_first_not_of(
                    "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 _.-") == string::npos,
            "Expected a short learned command or device name");
}

void checkRouting(const Json& choice) {
    const auto mode = choice.value("mode", "ip_only");
    require(oneOf(mode, {"ip_only", "ir_only", "ip_first"}), "Unknown remote mode");
    if (!choice.contains("ir")) {
        require(mode == "ip_only", "Select an IR destination");
        return;
    }
    validateIr(choice.at("ir"));
}
} // namespace

void validateIr(const nlohmann::json& ir) {
    using namespace schema;
    fields(ir, {"destination", "device", "commands"});
    const auto entity = text(ir, "destination");
    const auto dot = entity.find('.');
    require(entity.size() <= 128 && oneOf(entity.substr(0, dot), {"remote", "infrared"}) &&
                dot != string::npos && dot + 1 < entity.size() &&
                entity.find_first_not_of("abcdefghijklmnopqrstuvwxyz0123456789_", dot + 1) == string::npos,
            "Choose a Home Assistant remote or infrared emitter");
    checkName(text(ir, "device"));
    const auto& commands = ir.at("commands");
    require(commands.is_object() && commands.size() <= 128, "Expected IR button assignments");
    for (auto it = commands.begin(); it != commands.end(); ++it) {
        identifier(it.key());
        checkName(text(commands, it.key().c_str()));
    }
}

Route route(const nlohmann::json& choice, const Button& button, bool apiAvailable) {
    if (button.action == Action::Unavailable)
        return {Transport::None, "Key disabled"};
    const auto mode = choice.value("mode", "ip_only");
    if (mode != "ir_only" && apiAvailable && button.action != Action::Infrared)
        return {Transport::Api, {}};
    if (mode == "ip_only")
        return {Transport::None, "API unavailable"};
    // Keep state checks, TV wheel motion and device-specific captions on their original APIs.
    if (button.action == Action::TvInput || button.action == Action::ReceiverInput ||
        button.action == Action::ReceiverCompression || schema::volumeKey(button.value) ||
        schema::oneOf(button.value, {"captions_toggle", "tv_cc", "wheel_up", "wheel_down"}) ||
        schema::oneOf(button.id, {"power", "tv_power", "volume_up", "volume_down", "mute", "tv_louder",
                                  "tv_quieter", "quick_1", "quick_2", "quick_3", "quick_4"}))
        return {Transport::None, "Requires API"};
    const auto& commands = choice.at("ir").at("commands");
    if (!commands.contains(button.id))
        return {Transport::None, "No IR command"};
    return {Transport::Infrared, commands.at(button.id).get<std::string>()};
}

// Only the installer has the matching layout and can check that each button exists.
void validateSelections(const nlohmann::json& selections) {
    schema::fields(selections, {"receiver", "tv", "disc", "shield"});
    for (const auto& [role, choice] : selections.items()) {
        schema::fields(choice, {"profile", "revision", "mode", "ir", "overrides", "hide_app_buttons"});
        if (choice.contains("hide_app_buttons"))
            schema::require(choice.at("hide_app_buttons").is_boolean(),
                            "Expected hide_app_buttons to be a boolean");
        schema::identifier(schema::text(choice, "profile"));
        schema::integer(choice.at("revision"), 1, 65535);
        checkRouting(choice);
        if (!choice.contains("overrides"))
            continue;
        const auto target = schema::device(role);
        const auto& overrides = choice.at("overrides");
        schema::require(overrides.is_object() && overrides.size() <= 128, "Expected button overrides");
        for (const auto& [id, binding] : overrides.items()) {
            schema::fields(binding, {"action", "unavailable"});
            Button button;
            button.id = schema::identifier(id);
            schema::readBinding(binding, target, button);
        }
    }
}
} // namespace image_remote
