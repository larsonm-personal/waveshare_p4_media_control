#pragma once
#include <nlohmann/json.hpp>
#include <string>

namespace ha_enrollment {
inline constexpr char live[] = "home_assistant.jsonc";
inline constexpr char example[] = "home_assistant.template.jsonc";
inline constexpr char tokenFile[] = "home_assistant_token_entry.json";
inline constexpr size_t maxEntry = 2048;

// Publish only connection settings and active role assignments.
inline std::string renderDocument(const nlohmann::json& document, bool blank) {
    std::string text = blank ? "// Copy to home_assistant.jsonc and edit before ejecting.\n"
                             : "// Clear the server and all IDs to request removal on the puck.\n";
    text += "// Put a token in home_assistant_token_entry.json. Prefer https://.\n"
            "// On a trusted LAN only, add \"allow_http\": true to send an unencrypted token to an IPv4 "
            "address.\n"
            "// Use switch.* or light.* for accessories. Protected outlets need switch.*. Blank unlinks.\n";
    if (document.contains("lighting_scenes"))
        text += "// Link only scene.* presets you have reviewed for lighting. Activation runs every action "
                "in HA.\n";
    return text + document.dump(2) + "\n";
}
} // namespace ha_enrollment
