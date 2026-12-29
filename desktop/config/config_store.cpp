#include "config_store.h"
#include <local_document.h>
#include <puck_documents.hpp>
#include <fstream>
#include <stdexcept>
#include <nlohmann/json.hpp>

namespace sim {
namespace fs = std::filesystem;

Json readSettings(const fs::path& file) {
    std::ifstream input(file);
    if (!input)
        throw std::runtime_error("Cannot open the requested configuration.");
    auto doc = local_document::read(input);
    if (!doc.is_object())
        throw std::runtime_error("Expected a JSON object.");
    return doc;
}

// A reset can repair an invalid field in a current wheel. It must never
// rewrite an unsupported layout, even when its other fields are absent.
static void checkLocalVersion(const Json& doc) {
    if (doc.contains("version"))
        puck::abi::Documents().check(Json{{"version", doc.at("version")}}.dump(), PK_SECTION_LIMITS, false);
}

Json readWheel(const fs::path& local) {
    if (!fs::exists(local))
        return factorySettings();
    auto doc = readSettings(local);
    if (doc.contains("demo") || doc.contains("scenes"))
        return doc;
    // A connection-only local file can still start the offline wheel.
    auto wheel = factorySettings();
    checkLocalVersion(doc);
    wheel.update(doc, true); // Overlay objects without dropping explicit null connection fields.
    return wheel;
}

SettingsChange prepareSettings(const Json& current, const Json& requested, SettingsAction action) {
    checkLocalVersion(current);
    SettingsChange change{replaceScenes(current, requested), nullptr};
    if (current.contains("demo") || current.contains("scenes")) {
        try {
            change.before = sceneSettings(current);
        } catch (const std::exception&) {
            if (action == SettingsAction::apply)
                throw;
            // A reset can repair an invalid layout without replacing a good backup.
        }
    }
    // Loading a layout cannot authorize a receiver or change the room's confirmed limit.
    // Reset and recovery without a valid current wheel both leave controls disabled.
    if (action != SettingsAction::defaults && !change.before.is_null())
        change.next["volume_ceiling_db"] = change.before.at("volume_ceiling_db");
    else
        change.next["volume_ceiling_db"] = nullptr;
    return change;
}

Config restoreDefaults(const fs::path& local) {
    const auto current = readWheel(local);
    const auto& defaults = factorySettings();
    auto change = prepareSettings(current, defaults, SettingsAction::defaults);
    if (change.before != defaults || current.at("version") != defaults.at("version"))
        writeSettings(local.parent_path(), change.next, change.before);
    return localConfig(change.next, local);
}

namespace {
// Write beside the destination so each rename stays on the same filesystem.
void stage(const fs::path& filename, const Json& doc) {
    std::ofstream out;
    out.exceptions(std::ios::badbit | std::ios::failbit);
    out.open(filename, std::ios::binary);
    out << doc.dump(2) << '\n';
    out.close();
}

void discardFile(const fs::path& file) {
    std::error_code ignored;
    if (fs::is_regular_file(file, ignored))
        fs::remove(file, ignored);
}
} // namespace

Config localConfig(const Json& doc, const fs::path& local) {
    auto config = parseConfig(doc);
    configureOutlets(config, doc, local);
    // Snapshot only the validated scene objects. A file edit during a trial
    // must not change what the selected source index refers to.
    DraftPrefixes prefixes;
    sceneSettings(doc, &prefixes);
    config.saveDraft = [folder = local.parent_path(),
                        prefixes = std::move(prefixes)](const SceneSet& room, const SceneDraft& draft) {
        const auto item = draft.json(room, prefixes.at(draft.sourceIndex()));
        const auto pending = folder / "scene-draft.local.json.tmp";
        try {
            stage(pending, Json::parse(item));
            fs::rename(pending, folder / "scene-draft.local.json");
            return SceneDraft::Result::saved;
        } catch (const std::system_error&) {
            discardFile(pending);
            return SceneDraft::Result::failed;
        }
    };
    return config;
}

void writeSettings(const fs::path& folder, const Json& next, Json backup) {
    const auto local = folder / "config.local.json";
    const auto previous = folder / "config.previous.local.json";
    const auto pending = folder / "config.local.json.tmp";
    const auto recovery = folder / "config.previous.local.json.tmp";
    const auto rollback = folder / "config.rollback.local.json.tmp";
    bool copied = false, replaced = false;
    try {
        stage(pending, next);
        if (!backup.is_null()) {
            backup["volume_ceiling_db"] = nullptr;
            stage(recovery, backup);
            // Keep only the old recovery file for rollback. The full local
            // document can contain private connection details.
            if (fs::exists(previous))
                copied = fs::copy_file(previous, rollback);
            fs::rename(recovery, previous);
            replaced = true;
        }
        fs::rename(pending, local);
        if (copied)
            discardFile(rollback);
    } catch (const std::system_error&) {
        discardFile(pending);
        if (!backup.is_null())
            discardFile(recovery);
        if (copied && replaced) {
            std::error_code error;
            fs::rename(rollback, previous, error);
            if (error)
                throw std::runtime_error(
                    "Save failed. Previous settings remain in config.rollback.local.json.tmp.");
        } else if (copied) {
            discardFile(rollback);
        } else if (replaced) {
            discardFile(previous);
        }
        throw std::runtime_error("Could not save settings. Check folder permissions and open files.");
    }
}

void saveDisplaySettings(const fs::path& current, const Settings& settings) {
    // Reopen the document so this tap changes only the six rows on the dial.
    auto doc = readWheel(current);
    const auto before = sceneSettings(doc);
    doc["display"].update(displaySettings(settings));
    if (sceneSettings(doc) == before)
        return;
    writeSettings(current.parent_path(), doc, before);
}

void saveHomeButton(const fs::path& current, size_t slot, const ir_button::Button& button) {
    auto doc = readWheel(current);
    const auto before = sceneSettings(doc);
    doc["pages"]["home"][page_config::homeSlots.at(slot)] = ir_button::write(button);
    if (sceneSettings(doc) != before)
        writeSettings(current.parent_path(), doc, before);
}
} // namespace sim
