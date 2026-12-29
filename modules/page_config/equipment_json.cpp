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
