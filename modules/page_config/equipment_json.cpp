#include "equipment_json.h"
#include <algorithm>
#include <iterator>
#include <stdexcept>
#include <nlohmann/json.hpp>

namespace equipment_button {
namespace {
using Json = nlohmann::json;
using denon::Compression;
constexpr auto device = "denon";
constexpr auto action = "compression";

Json chooser() {
    return {{"device", device}, {"action", action}, {"choose", true}};
}

Json binding(const CompressionOption& level) {
    return {{"device", device}, {"action", action}, {"value", level.id}};
}
} // namespace

Button read(const Json& value, const std::string& path) {
    if (!value.is_object())
        throw std::runtime_error("Expected an equipment action at " + path);
    const bool ha = value.contains("device") && value.at("device") == "home_assistant";
    for (const auto& [field, unused] : value.items())
        if (field != "device" && field != "action" && field != "value" && field != "label" &&
            field != (ha ? "target" : "choose"))
            throw std::runtime_error("Unexpected field at " + path + "." + field);
    if (!ha && (!value.contains("device") || value.at("device") != device))
        throw std::runtime_error("Unknown equipment role at " + path + ".device");
    const bool activate = ha && value.contains("action") && value.at("action") == "activate_scene";
    if (!activate && (!value.contains("action") || value.at("action") != (ha ? "switch" : action)))
        throw std::runtime_error("Unknown equipment action at " + path + ".action");
    std::string label;
    if (value.contains("label")) {
        const auto& text = value.at("label");
        if (text.is_string())
            label = text.get<std::string>();
        if (label.size() > 16 || label.find_first_not_of(' ') == std::string::npos ||
            std::any_of(label.begin(), label.end(), [](unsigned char c) { return c < 32 || c > 126; }))
            throw std::runtime_error("Expected a short button label at " + path + ".label");
    }
    const auto selected = value.find("value");
    if (ha) {
        const auto target = value.find("target");
        const auto* role = target == value.end() ? nullptr : target->get_ptr<const std::string*>();
        if (!role || role->empty() || role->size() > 64 || role->front() == '-' ||
            role->find_first_not_of("abcdefghijklmnopqrstuvwxyz0123456789_-") != std::string::npos)
            throw std::runtime_error("Expected a public role at " + path + ".target");
        if (activate) {
            if (selected != value.end())
                throw std::runtime_error("Lighting scenes take no value at " + path + ".value");
            return {LightingScene{*role}, label};
        }
        if (selected == value.end() || (*selected != "on" && *selected != "off"))
            throw std::runtime_error("Expected on or off at " + path + ".value");
        return {Accessory{*role, *selected == "on"}, label};
    }
    if (value.contains("choose")) {
        if (value.at("choose") != true || selected != value.end())
            throw std::runtime_error("Set true without a fixed value at " + path + ".choose");
        return {ChooseCompression{}, label};
    }
    const auto* level = std::find_if(
        std::begin(compressionLevels), std::end(compressionLevels),
        [&](const CompressionOption& choice) { return selected != value.end() && *selected == choice.id; });
    if (level == std::end(compressionLevels))
        throw std::runtime_error("Invalid compression level at " + path + ".value");
    return {level->value, label};
}

Json write(const Button& button) {
    Json result;
    if (const auto* scene = std::get_if<LightingScene>(&button.command)) {
        result = {{"device", "home_assistant"}, {"action", "activate_scene"}, {"target", scene->target}};
    } else if (const auto* item = std::get_if<Accessory>(&button.command)) {
        result = {{"device", "home_assistant"},
                  {"action", "switch"},
                  {"target", item->target},
                  {"value", item->on ? "on" : "off"}};
    } else if (std::holds_alternative<ChooseCompression>(button.command)) {
        result = chooser();
    } else {
        for (const auto& level : compressionLevels)
            if (level.value == std::get<Compression>(button.command))
                result = binding(level);
        if (result.is_null())
            throw std::logic_error("Invalid compression button");
    }
    if (!button.label.empty())
        result["label"] = button.label;
    return result;
}

void appendChoices(Json& options) {
    for (const auto& level : compressionLevels)
        options.push_back(binding(level));
    options.push_back(chooser());
}

Json describeDenon(bool configured, const denon::Reading* reading) {
    Json result = {{"name", "Denon"}, {"configured", configured}};
    const char* reason = !configured                               ? "No receiver paired"
                         : !reading                                ? "No current receiver data"
                         : reading->zone.power != denon::Power::on ? "Receiver in standby"
                                                                   : nullptr;
    auto& mute = result["mute"];
    if (reason || !reading->zone.muted)
        mute["blocked"] = reason ? reason : "Mute state unavailable";
    else
        mute["current"] = *reading->zone.muted ? "Muted" : "Unmuted";

    auto& compression = result[action];
    compression["name"] = "Dynamic Compression";
    compression["chooseLabel"] = Button{ChooseCompression{}, {}}.caption();
    if (!reason && reading->signal && reading->signal->compression)
        compression["current"] = denon::name(*reading->signal->compression);
    if (const auto* block = reason ? reason : denon::compressionBlock(*reading))
        compression["blocked"]["choose"] = block;
    for (const auto& level : compressionLevels) {
        if (const auto* block = reason ? reason : denon::compressionBlock(*reading, level.value))
            compression["blocked"][level.id] = block;
    }
    return result;
}
} // namespace equipment_button
