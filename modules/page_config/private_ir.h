#pragma once
#include "ir_button.h"
#include <nlohmann/json.hpp>

namespace ir_button {
// Paths are relative to Home. Use the same scan for USB validation, exports
// and change previews, including a whole scene added in a single edit.
inline std::vector<nlohmann::json::json_pointer> privateSignals(const nlohmann::json& home) {
    using Path = nlohmann::json::json_pointer;
    std::vector<Path> paths;
    const auto scan = [&](const nlohmann::json& fields, const Path& prefix) {
        for (const auto& [name, value] : fields.items())
            if (embedsSignal(value))
                paths.push_back(prefix / name);
    };
    scan(home, Path{});
    if (home.contains("by_scene"))
        for (const auto& [id, fields] : home.at("by_scene").items())
            scan(fields, Path("/by_scene") / id);
    return paths;
}
} // namespace ir_button
