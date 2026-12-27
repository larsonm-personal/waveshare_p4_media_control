#pragma once
#include <scene_config.h>
#include <filesystem>
#include <nlohmann/json.hpp>

namespace sim {
// Host settings can also carry private outlet assignments.
Config parseConfig(const Json& doc);
Json readSettings(const std::filesystem::path& file);
// A missing local file uses the embedded wheel. Live transports still
// require their own explicit connection settings.
Json readWheel(const std::filesystem::path& local);
// Only the editable local wheel may persist a link or write a draft.
Config localConfig(const Json& doc, const std::filesystem::path& local);
void configureOutlets(Config& config, const Json& doc, const std::filesystem::path& local);
struct SettingsChange {
    Json next;   // Complete local document, including existing connections.
    Json before; // Only the prior wheel settings, or null if unrecoverable.
};
enum class SettingsAction { apply, restore, defaults };
SettingsChange prepareSettings(const Json& current, const Json& requested, SettingsAction action);
Config restoreDefaults(const std::filesystem::path& local);
// The caller supplies the previous simulator settings, or null to keep the existing backup.
void writeSettings(const std::filesystem::path& folder, const Json& next, Json backup);
void saveDisplaySettings(const std::filesystem::path& current, const Settings& settings);
void saveHomeButton(const std::filesystem::path& current, size_t slot, const ir_button::Button& button);
} // namespace sim
