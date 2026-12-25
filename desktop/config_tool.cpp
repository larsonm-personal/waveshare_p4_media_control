#include "scene_config.h"
#include <filesystem>
#include <fstream>
#include <iostream>
#include <stdexcept>
#include <nlohmann/json.hpp>

namespace {
using sim::Json;
namespace fs = std::filesystem;
const fs::path local = "config.local.json";
const fs::path previous = "config.previous.local.json";
const char* usage =
    "puck_config check [FILE]\n"
    "puck_config export [FILE]\n"
    "puck_config apply FILE [--save]\n"
    "puck_config restore [--save]\n"
    "Only simulator settings are changed. Without --save, changes are previews.\n";

Json read(const fs::path& file) {
    std::ifstream input(file);
    if (!input) throw std::runtime_error("Cannot open the requested configuration.");
    auto doc = Json::parse(input);
    if (!doc.is_object()) throw std::runtime_error("Expected a JSON object.");
    return doc;
}

// Write beside the destination so each rename stays on the same filesystem.
fs::path stage(fs::path filename, const Json& doc) {
    filename += ".tmp";
    std::ofstream out;
    out.exceptions(std::ios::badbit | std::ios::failbit);
    out.open(filename, std::ios::binary);
    out << doc.dump(2) << '\n';
    out.close();
    return filename;
}

std::string previewValue(const Json& doc, const Json::json_pointer& path) {
    if (!doc.contains(path)) return "(unset)";
    const auto& value = doc.at(path);
    if (path.back() == "input" && !denon::inputFromName(value.get<std::string>()))
        return "(custom input)";
    return value.dump();
}

bool showChanges(const Json& before, const Json& after) {
    const auto changes = Json::diff(before, after);
    for (const auto& change : changes) {
        const auto key = change.at("path").get<std::string>();
        const Json::json_pointer path(key);
        std::cout << key << "   " << previewValue(before, path) << " -> "
                  << previewValue(after, path) << '\n';
    }
    return !changes.empty();
}

void update(const fs::path& current, const fs::path& source, bool restore, bool save) {
    if (restore && !fs::exists(previous)) throw std::runtime_error("No config.previous.local.json to restore.");
    const auto active = read(current);
    const auto next = sim::replaceScenes(active, read(source));
    const auto candidate = sim::sceneSettings(next);
    Json before;
    if (active.contains("demo")) {
        try {
            before = sim::sceneSettings(active);
        } catch (const std::exception&) {
            if (!restore) throw;
            // Recover invalid scene settings while keeping the other JSON sections.
        }
    }
    if (before.is_null()) {
        // A read-only observer may have only its connection details.
        std::cout << "Set all simulator fields. No usable prior scenes to back up.\n"
                  << sim::shareableSettings(next).dump(2) << '\n';
    } else {
        auto display = before;
        display["version"] = active.at("version");
        if (!showChanges(display, candidate)) {
            std::cout << "No scene changes.\n";
            return;
        }
    }
    if (!save) {
        std::cout << "Preview only. Add --save to write config.local.json.\n";
        return;
    }
    try {
        const auto pending = stage(local, next);
        if (!restore && !before.is_null()) fs::rename(stage(previous, before), previous);
        fs::rename(pending, local);
    } catch (const std::system_error&) {
        throw std::runtime_error("Could not save settings. Check folder permissions and open files.");
    }
    std::cout << "Saved config.local.json. Restart the simulator to use it.\n";
}
} // namespace

int main(int argc, char** argv) {
    try {
        const std::string action = argc > 1 ? argv[1] : "";
        if (action == "--help") {
            std::cout << usage;
            return 0;
        }
        const fs::path current = fs::exists(local) ? local : fs::path("config.example.json");
        if ((action == "check" || action == "export") && argc <= 3) {
            const auto doc = read(argc == 3 ? fs::path(argv[2]) : current);
            if (action == "export") std::cout << sim::shareableSettings(doc).dump(2) << '\n';
            else {
                sim::parseConfig(doc);
                std::cout << "Valid simulator settings, version " << doc.at("version") << ".\n";
            }
            return 0;
        }
        const bool restore = action == "restore";
        const int required = restore ? 2 : 3;
        const bool save = argc == required + 1 && std::string(argv[required]) == "--save";
        if ((!restore && action != "apply") || (argc != required && !save))
            throw std::invalid_argument(usage);
        update(current, restore ? previous : fs::path(argv[2]), restore, save);
        return 0;
    } catch (const nlohmann::json::exception&) {
        std::cerr << "Invalid JSON or incomplete simulator settings.\n";
    } catch (const std::exception& error) {
        std::cerr << error.what() << '\n';
    }
    return 1;
}
