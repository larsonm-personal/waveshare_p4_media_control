#include "dial.h"
#include <algorithm>
#include <utility>

namespace live_room {
using Json = nlohmann::json;

// The disc player has no live key API yet. Use the installed handset decision
// for each player button, including overrides and the selected IR mode.
void Dial::loadIrKeypads(const Json& wheel) {
    irKeypads.clear();
    auto add = [&](puck::Scene source, Json link) {
        const auto& commands = link.at("commands");
        if (commands.empty())
            return;
        auto& pad = irKeypads[source];
        const auto enable = [&](const auto& actions) {
            for (const auto& button : actions) {
                if (commands.contains(button.command))
                    pad.commands |= Routing::command(button.key);
                else
                    pad.keys.block(button.key);
            }
        };
        enable(puck::playerButtons);
        enable(puck::playbackButtons);
        pad.link = std::move(link);
    };
    if (wheel.contains("roku_ir"))
        add(puck::Scene::roku, wheel.at("roku_ir"));

    if (!remotes.contains("disc"))
        return;
    const auto& choice = remotes.at("disc");
    if (choice.value("mode", "ip_only") == "ip_only")
        return;
    const auto* map = panel.installedMap("disc");
    if (!map)
        return;
    const auto* profile = &map->record.profile;

    Json mapped = Json::object();
    const auto include = [&](const char* command) {
        const auto key = std::find_if(profile->buttons.begin(), profile->buttons.end(),
                                      [&](const auto& k) { return k.id == command; });
        // A repurposed Home button must never turn keyboard Home into Top Menu.
        if (key == profile->buttons.end() || key->action != image_remote::Action::Key ||
            key->value != key->id)
            return;
        const auto result = routing.handset(choice, *key, false);
        if (result.transport == image_remote::Transport::Infrared)
            mapped[command] = result.value;
    };
    for (const auto& button : puck::playerButtons)
        include(button.command);
    for (const auto& button : puck::playbackButtons)
        if (button.key != puck::Key::play)
            include(button.command);
    const auto& emitter = choice.at("ir");
    add(puck::Scene::disc, {{"destination", emitter.at("destination")},
                            {"device", emitter.at("device")},
                            {"commands", std::move(mapped)}});
}

static std::string assignment(const Routing& routing, const Json& choice, const image_remote::Button& key) {
    using namespace image_remote;
    const auto route = routing.handset(choice, key, false);
    if (key.action == Action::Infrared || choice.value("mode", "ip_only") == "ir_only")
        return route.transport == Transport::Infrared ? "IR " + route.value : route.value;
    if (key.action == Action::ReceiverCompression)
        return "Denon DRC " + key.value;
    if (key.action == Action::TvInput)
        return "LG input " + key.value;
    if (key.action == Action::ReceiverInput)
        return "Denon input " + key.value;
    if (key.action == Action::ReceiverVolume)
        return "Denon " + key.value;
    return key.value + (route.transport == Transport::Infrared ? " / IR " + route.value : "");
}

sim::HandsetMenu Dial::handsetMenu() {
    sim::HandsetMenu menu;
    for (const auto& [role, choice] : remotes.items()) {
        const auto* map = panel.installedMap(role);
        if (!map)
            continue;
        const auto* profile = &map->record.profile;
        for (const auto& key : profile->buttons)
            if (key.action != image_remote::Action::Unavailable)
                menu[role].push_back({key.id, key.label, assignment(routing, choice, key)});
    }
    return menu;
}

// Only lookup differs. Both a picture tap and a saved key ID use the installed
// assignment, the same advertised capabilities and one delivery decision.
std::optional<denon::Compression> Dial::selectKey(const Json& data, const std::string& role,
                                                  const std::string& id) {
    using namespace image_remote;
    // Named shortcuts run on the dial. Coordinate taps in Webmin's separate
    // dialog have their own feedback and should not repaint an unrelated page.
    notifyDial = !id.empty() || panel.viewing(role);
    handsetKey = id.empty() ? role : role + " / " + id;
    pending["handset_press"] = role;
    auto block = [&](const std::string& message) {
        pending["feedback"] = message;
        return std::nullopt;
    };
    const auto* map = panel.installedMap(role);
    if (!map || !remotes.contains(role))
        return block("Remote unavailable");
    const auto& choice = remotes.at(role);
    const auto* profile = &map->record.profile;
    const Button* button = nullptr;
    if (id.empty()) {
        const auto slot = map->regions.hit(session, data.at("x").get<double>(), data.at("y").get<double>());
        if (!slot || slot > profile->buttons.size())
            return block("No key");
        button = &profile->buttons[slot - 1];
        handsetKey += " / " + button->id;
    } else {
        const auto it = std::find_if(profile->buttons.begin(), profile->buttons.end(),
                                     [&](const Button& key) { return key.id == id; });
        if (it == profile->buttons.end())
            return block("Key hidden or missing");
        button = &*it;
    }
    if (!data.contains("api_keys"))
        return block("Room busy");
    const bool compression = button->action == Action::ReceiverCompression;
    const bool receiverInput = button->action == Action::ReceiverInput;
    const bool tvInput = button->action == Action::TvInput;
    const bool receiverKey = profile->device == Device::Receiver && button->action == Action::Key;
    const bool toReceiver =
        receiverKey || button->action == Action::ReceiverVolume || compression || receiverInput;
    const bool menu = receiverKey && denon::parseMenuKey(button->value);
    // The TV advertises individual port IDs separately from short key names.
    auto apiGroup = toReceiver ? "receiver" : role;
    auto key = button->value;
    if (button->action == Action::Key && button->id != button->value)
        handsetKey += " -> " + button->value;
    if (menu) {
        key = "menu";
    } else if (compression) {
        key = "compression";
        handsetKey += " -> Denon / DRC " + button->value;
    } else if (receiverInput) {
        key = "input";
        handsetKey += " -> Denon / " + button->value;
    } else if (tvInput) {
        apiGroup = "tv_inputs";
        handsetKey += " -> LG / " + button->value;
    } else if (toReceiver && profile->device != Device::Receiver) {
        handsetKey += " -> Denon / " + key;
    }
    const auto& keys = data.at("api_keys").at(apiGroup);
    const bool api = std::find(keys.begin(), keys.end(), key) != keys.end();
    const bool waiting = profile->device == Device::Shield && button->action == Action::Key && !keys.empty();
    const auto transport = routing.handset(choice, *button, api, waiting, scene.pending() || direct.busy());
    if (transport.transport == Transport::None)
        return block(transport.value);
    if (compression) {
        if (!receiver)
            return block("API unavailable");
        for (const auto& level : equipment_button::compressionLevels) {
            if (level.id != button->value)
                continue;
            puck::abi::Evaluation<1> result;
            if (puck::abi::evaluate(session, &*receiver, nullptr, std::array{puck::abi::option(level.value)},
                                    result) != PK_STATUS_OK)
                return block("Check Denon signal");
            if (const auto why = puck::abi::view(result.verdicts[0].blocked); !why.empty())
                return block(std::string("DRC / ") + std::string(why));
            return level.value;
        }
        return block("Unknown DRC level");
    }
    Json action;
    if (transport.transport == Transport::Infrared) {
        const auto& target = choice.at("ir");
        action = {{"device", "home_assistant"},
                  {"key", "infrared"},
                  {"destination", target.at("destination")},
                  {"group", target.at("device")},
                  {"command", transport.value}};
    } else if (menu) {
        action = {{"device", "denon"}, {"key", "menu"}, {"value", button->value}};
    } else if (receiverInput) {
        const auto input = denon::inputFromName(button->value);
        if (!receiver || !input)
            return block("API unavailable");
        puck::abi::Evaluation<1> result;
        if (puck::abi::evaluate(session, &*receiver, nullptr, std::array{puck::abi::option(*input)},
                                result) != PK_STATUS_OK ||
            result.verdicts[0].matched < 0)
            return block("Check Denon input");
        if (result.verdicts[0].matched)
            return block("Already set");
        action = {{"device", "denon"}, {"key", "input"}, {"input", button->value}};
    } else if (tvInput) {
        action = {{"device", "tv"}, {"key", "input"}, {"input", button->value}};
    } else if (!toReceiver) {
        action = {{"device", role}, {"key", key}};
    } else if (key == "mute") {
        action = {{"device", "denon"}, {"key", "mute"}};
    } else if (key == "volume_up" || key == "volume_down") {
        // VolumeControl applies the same ceiling, absolute target and readback as a wheel turn.
        action = {{"device", "denon"}, {"key", "turn"}, {"steps", key == "volume_up" ? 1 : -1}};
    } else {
        return block("API unavailable");
    }
    pending["action"] = std::move(action);
    return {};
}

void Dial::handsetFeedback(const std::string& message, av::Millis now, const puck::OutputLog& log) {
    log.line(now, handsetKey + " - " + message);
    handsetKey.clear();
    pending["feedback"] = message;
    if (!notifyDial)
        return;
    face.notice = message;
    if (panel.viewing())
        panel.feedback(message);
    pending["notice_ms"] = 1300;
}
} // namespace live_room
