#pragma once
#include "puck.h"
#include "page_config.h"
#include <switches/outlet_picker.h>
#include <scenes/scene_draft.h>
#include <scenes/scene_target.h>
#include <optional>
#include <string_view>
#include <vector>
#include <nlohmann/json_fwd.hpp>

namespace sim {
using puck::Millis;
using puck::Scene;
using puck::Settings;
using Json = nlohmann::json;

page_config::SceneIds sceneIds(const Json& scenes);

struct Config : SceneSet {
    std::optional<double> volumeCeilingDb; // A live zone needs its own confirmed limit.
    OutletCatalog outlets;
    SceneDraft::Save saveDraft;
    Settings policy;
    page_config::Definition pages;
    size_t sceneIndex(std::string_view id) const;
};
// Viewers can load display switches and a theme without a simulated room.
Settings displayOptions(const Json& doc);
// Also used by the offline emitter checker on a standalone room.jsonc.
void validateRemoteSettings(const Json& doc);
// Resolve a checked source in place. Return one visibility decision per original key.
std::vector<bool> bindHandset(Json& document, const std::string& role, const Json& choice,
                              bool preview = false);
// Read the public wheel without consulting private Home Assistant links.
Config parseWheel(const Json& doc);
// The factory image is independent of the working directory and local files.
const Json& factorySettings();

// Save display updates just the six dial controls. Full scene files include the theme.
Json displaySettings(const Settings& settings);
// Optional draft prefixes use dial indices, including the empty All off slot.
std::string draftPrefix(const SceneSet& room, size_t index, Json scene);
using DraftPrefixes = std::vector<std::string>;
Json sceneSettings(const Json& doc, DraftPrefixes* drafts = nullptr);
Json shareableSettings(const Json& doc);
Json replaceScenes(Json local, const Json& settings);
} // namespace sim
