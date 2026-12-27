#pragma once
#include <denon/controls.h>
#include <array>
#include <optional>
#include <string>
#include <variant>

// Public, typed intent only. The room owns pairing, availability and delivery.
namespace equipment_button {
struct CompressionOption {
    const char* id;
    denon::Compression value;
};
// Stable JSON spellings, independent of labels and the receiver's wire codes.
inline constexpr CompressionOption compressionLevels[] = {{"off", denon::Compression::off},
                                                          {"low", denon::Compression::low},
                                                          {"medium", denon::Compression::medium},
                                                          {"high", denon::Compression::high},
                                                          {"auto", denon::Compression::automatic}};

struct ChooseCompression {};

struct Accessory {
    std::string target; // Public role, never an entity ID.
    bool on = false;
};

struct LightingScene {
    std::string target;
};

struct Button {
    std::variant<denon::Compression, ChooseCompression, Accessory, LightingScene> command;
    std::string label; // Empty means use the setting's own name.
    std::string caption() const {
        if (!label.empty())
            return label;
        if (const auto* accessory = std::get_if<Accessory>(&command))
            return accessory->target + (accessory->on ? " On" : " Off");
        if (const auto* scene = std::get_if<LightingScene>(&command))
            return scene->target;
        if (std::holds_alternative<ChooseCompression>(command))
            return "DRC";
        return denon::name(std::get<denon::Compression>(command));
    }
};
using Slots = std::array<std::optional<Button>, 4>;
} // namespace equipment_button
