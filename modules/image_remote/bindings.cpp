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

struct Key {
    const char* command;
    const char* intent;
};

constexpr Key webos[] = {{"UP", "up"},
                         {"DOWN", "down"},
                         {"LEFT", "left"},
                         {"RIGHT", "right"},
                         {"ENTER", "select"},
                         {"HOME", "home"},
                         {"BACK", "back"},
                         {"QMENU", "settings"},
                         {"CHANNELUP", "channel_up"},
                         {"CHANNELDOWN", "channel_down"},
                         {"GUIDE", "guide"},
                         {"INPUT_HUB", "home_hub"},
                         {"NETFLIX", "netflix"},
                         {"AMAZON", "prime"},
                         {"SCREEN_REMOTE", "more"},
                         {"CC", "tv_cc"},
                         {"INFO", "info"},
                         {"EXIT", "exit"},
                         {"PLAY", "play"},
                         {"PAUSE", "pause"},
                         {"STOP", "stop"},
                         {"REWIND", "rewind"},
                         {"FASTFORWARD", "forward"},
                         {"RED", "red"},
                         {"GREEN", "green"},
                         {"YELLOW", "yellow"},
                         {"BLUE", "blue"}};
constexpr Key android[] = {{"DPAD_UP", "up"},
                           {"DPAD_DOWN", "down"},
                           {"DPAD_LEFT", "left"},
                           {"DPAD_RIGHT", "right"},
                           {"DPAD_CENTER", "select"},
                           {"BACK", "back"},
                           {"HOME", "home"},
                           {"SETTINGS", "settings"},
                           {"MENU", "app_menu"},
                           {"CAPTIONS", "captions_toggle"},
                           {"MEDIA_PLAY_PAUSE", "toggle"},
                           {"MEDIA_FAST_FORWARD", "forward"},
                           {"MEDIA_REWIND", "rewind"},
                           {"MEDIA_PLAY", "play"},
                           {"MEDIA_PAUSE", "pause"},
                           {"MEDIA_PREVIOUS", "previous"},
                           {"MEDIA_NEXT", "next"}};
constexpr Key denon[] = {{"MNCUP", "up"},
                         {"MNCDN", "down"},
                         {"MNCLT", "left"},
                         {"MNCRT", "right"},
                         {"MNENT", "select"},
                         {"MNRTN", "back"},
                         {"MNOPT", "option"},
                         {"MNINF", "info"},
                         {"MNMEN ON", "setup_open"},
                         {"MNMEN OFF", "setup_close"}};

template <size_t N> Json keyAction(const Key (&keys)[N], const string& command) {
    const auto* item = std::find_if(keys, keys + N, [&](const Key& key) { return command == key.command; });
    if (item == keys + N)
        throw std::runtime_error("Unknown IP button command: " + command);
    return {{"action", "remote.key"}, {"key", item->intent}};
}

void catalogProfile(const Json& ir) {
    const auto profile = text(ir, "profile");
    const auto first = profile.find('/');
    const auto second = profile.find('/', first + 1);
    require(first != 0 && first != string::npos && second != string::npos && second > first + 1 &&
                second + 1 < profile.size() && profile.find('/', second + 1) == string::npos &&
                profile.find_first_of("\\:") == string::npos,
            "Expected an IR category/brand/profile");
    for (const auto& part : {profile.substr(0, first), profile.substr(first + 1, second - first - 1),
                             profile.substr(second + 1)})
        require(part != "." && part != ".." && part.front() != ' ' && part.back() != ' ',
                "Invalid IR profile component");
}
} // namespace

void checkProtocols(const Json& doc, Device target) {
    if (doc.contains("ip")) {
        const auto& ip = doc.at("ip");
        fields(ip, {"protocol"});
        const auto name = text(ip, "protocol");
        require((target == Device::Tv && name == "lg_webos") ||
                    (target == Device::Receiver && name == "denon_avr") ||
                    (target == Device::Shield && name == "android_tv"),
                "Wrong IP protocol for handset");
    }
    if (doc.contains("ir")) {
        const auto& ir = doc.at("ir");
        fields(ir, {"database", "revision", "profile"});
        const auto revision = text(ir, "revision");
        require(text(ir, "database") == "OpenInfrared" && revision.size() == 40 &&
                    revision.find_first_not_of("0123456789abcdef") == string::npos,
                "Expected a pinned OpenInfrared revision");
        catalogProfile(ir);
    }
}

// Shared vocabulary for physical button tags and room visibility filters.
void checkTags(const Json& tags) {
    constexpr std::string_view names[] = {
        "app_shortcut", "numeric_keypad", "color_key",    "secondary_device", "voice",        "handset_only",
        "multi_zone",   "preset",         "broadcast_tv", "sound_mode",       "disc_specific"};
    require(tags.is_array() && tags.size() <= std::size(names), "Expected a list of visibility tags");
    for (auto it = tags.begin(); it != tags.end(); ++it) {
        const auto& tag = it->get_ref<const string&>();
        require(std::find(std::begin(names), std::end(names), tag) != std::end(names),
                "Unknown visibility tag: " + tag);
        require(std::find(tags.begin(), it, *it) == it, "Duplicate visibility tag: " + tag);
    }
}

// A source reference describes the handset, even when routing requires
// feedback over IP or the button has no enabled action.
void checkCatalogKey(const Json& ir) {
    fields(ir, {"button", "profile", "uncertainty"});
    text(ir, "button");
    if (ir.contains("profile"))
        catalogProfile(ir);
    if (ir.contains("uncertainty"))
        text(ir, "uncertainty");
}

// Resolve to an existing guarded operation. No free-form commands reach a client.
Json ipAction(Device target, const Json& ip) {
    fields(ip, {"command"});
    const auto command = text(ip, "command");
    switch (target) {
    case Device::Tv:
        if (command.size() == 1 && command[0] >= '0' && command[0] <= '9')
            return {{"action", "remote.key"}, {"key", command}};
        return keyAction(webos, command);
    case Device::Shield:
        return keyAction(android, command);
    case Device::Receiver:
        // readBinding enforces the same finite list of inputs as a room override.
        if (command.compare(0, 2, "SI") == 0)
            return {{"action", "receiver.input"}, {"value", command.substr(2)}};
        return keyAction(denon, command);
    case Device::Disc:
        throw std::runtime_error("No disc IP protocol");
    }
    throw std::runtime_error("Unknown IP device");
}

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

bool permitsIr(const Button& button) {
    if (button.action == Action::Unavailable)
        return false;
    // Keep state checks, TV wheel motion and device-specific captions on their original APIs.
    return !(button.action == Action::TvInput || button.action == Action::ReceiverInput ||
             button.action == Action::ReceiverCompression || schema::volumeKey(button.value) ||
             schema::oneOf(button.value, {"captions_toggle", "tv_cc", "wheel_up", "wheel_down"}) ||
             schema::oneOf(button.id, {"power", "tv_power", "volume_up", "volume_down", "mute", "tv_louder",
                                       "tv_quieter", "quick_1", "quick_2", "quick_3", "quick_4"}));
}

Route route(const nlohmann::json& choice, const Button& button, bool apiAvailable) {
    if (button.action == Action::Unavailable)
        return {Transport::None, "Key disabled"};
    const auto mode = choice.value("mode", "ip_only");
    if (mode != "ir_only" && apiAvailable && button.action != Action::Infrared)
        return {Transport::Api, {}};
    if (mode == "ip_only")
        return {Transport::None, "API unavailable"};
    if (!permitsIr(button))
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
        schema::fields(choice, {"profile", "revision", "mode", "ir", "overrides", "hide_tags"});
        if (choice.contains("hide_tags"))
            schema::checkTags(choice.at("hide_tags"));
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
