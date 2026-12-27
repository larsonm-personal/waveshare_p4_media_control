#include "config_store.h"
#include <private_ir.h>
#include "dial_compiler.h"
#include <switch_links.h>
#include <scene_properties.h>
#include <switch_config.h>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <map>
#include <stdexcept>
#include <nlohmann/json.hpp>

namespace {
using sim::Json;
using sim::SettingsAction;
namespace fs = std::filesystem;
const fs::path local = "config.local.json";
const fs::path previous = "config.previous.local.json";
const char* usage =
    "puck_config check [FILE]\n"
    "puck_config links [WHEEL [LINKS]]   Check switch assignments offline, hiding private entity IDs\n"
    "puck_config switches FILE [--cpp]    Preview version 4 switch targets or print a firmware header\n"
    "puck_config export [FILE]\n"
    "puck_config compile-dial FILE|DIR    Print firmware C++ for a v4 wheel or defaults directory\n"
    "puck_config defaults                 Print the built-in factory configuration\n"
    "puck_config apply FILE [--save]\n"
    "puck_config restore [--save]         Recover the previous local settings\n"
    "puck_config restore-defaults [--save]  Return to the built-in factory configuration\n"
    "Apply and restore keep the local Denon limit. Factory reset disables volume control.\n"
    "Only simulator settings are changed. Without --save, changes are previews.\n";

void previewLinks(const Json& wheel, const Json& connections) {
    const auto room = sim::parseConfig(wheel);
    const auto links =
        ha_enrollment::resolveSwitchLinks(room.switches, connections.value("home_assistant", Json::object()));
    std::cout << "Offline switch assignments. No connection attempted.\n";
    if (room.switches.empty())
        std::cout << "No switches in this room.\n";
    for (size_t i = 0; i < room.switches.size(); ++i) {
        const auto& role = room.switches[i];
        std::cout << role.id << "   " << role.label << "   "
                  << (links.entities[i].empty() ? "Unlinked" : "Linked") << '\n';
    }
    if (links.unused)
        std::cout << "Unused assignments   " << links.unused << '\n';
}

std::string previewValue(const Json& doc, const Json::json_pointer& path) {
    if (!doc.contains(path))
        return "(unset)";
    const auto& value = doc.at(path);
    // Only scene routes need masking. A switch or group can itself be named "input".
    if (path.to_string().rfind("/scenes/", 0) != 0)
        return value.dump();
    // A JSON array insertion or removal reports an entire scene, including its route.
    if (value.is_object() && value.contains("input")) {
        auto scene = value;
        if (!denon::inputFromName(scene.at("input").get<std::string>()))
            scene["input"] = "(custom input)";
        return scene.dump();
    }
    if (path.back() == "input" && !denon::inputFromName(value.get<std::string>()))
        return "(custom input)";
    return value.dump();
}

bool showChanges(const Json& before, const Json& after) {
    // Treat a learned frame as one private change, even for thousands of timings.
    auto old = before, next = after;
    auto& oldHome = old["pages"]["home"];
    auto& newHome = next["pages"]["home"];
    for (const auto& path : ir_button::privateSignals(newHome))
        newHome[path] = oldHome.contains(path) && oldHome.at(path) == newHome.at(path) ? "(private IR)"
                                                                                       : "(new private IR)";
    for (const auto& path : ir_button::privateSignals(oldHome))
        oldHome[path] = "(private IR)";
    const auto changes = Json::diff(old, next);
    std::map<std::string, size_t> appended;
    for (const auto& change : changes) {
        Json::json_pointer path(change.at("path").get<std::string>());
        // JSON Patch appends with "-". Resolve it before looking up the added item.
        if (path.back() == "-") {
            path.pop_back();
            path /= std::to_string(before.at(path).size() + appended[path.to_string()]++);
        }
        std::cout << path.to_string() << "   " << previewValue(old, path) << " -> "
                  << previewValue(next, path) << '\n';
    }
    return !changes.empty();
}

void update(const Json& requested, SettingsAction action, bool save) {
    // A reset compares against the running wheel, including a connection-only
    // file. A first import into such a file has no prior scenes to back up.
    const auto active = action == SettingsAction::defaults || !fs::exists(local) ? sim::readWheel(local)
                                                                                 : sim::readSettings(local);
    auto [next, before] = sim::prepareSettings(active, requested, action);
    if (action != SettingsAction::defaults && requested.contains("volume_ceiling_db") &&
        requested.at("volume_ceiling_db") != next.at("volume_ceiling_db"))
        std::cout << "Ignoring the layout's volume ceiling. Set a live limit in Denon setup.\n";
    const auto candidate = sim::sceneSettings(next);
    if (before.is_null()) {
        // A read-only observer may have only its connection details.
        auto preview = sim::shareableSettings(next);
        for (const auto& path : ir_button::privateSignals(candidate.at("pages").at("home")))
            preview["pages"]["home"][path] = "(new private IR)";
        std::cout << "Set all simulator fields. No usable prior scenes to back up.\n"
                  << preview.dump(2) << '\n';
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
    if (action == SettingsAction::restore)
        before = nullptr;
    sim::writeSettings(local.parent_path(), next, before);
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
        if (action == "links" && argc <= 4) {
            if (argc >= 3 && !fs::exists(argv[2]))
                throw std::runtime_error("Cannot open the requested configuration.");
            const auto wheel = sim::readWheel(argc >= 3 ? fs::path(argv[2]) : local);
            if (argc == 4)
                previewLinks(wheel, sim::readSettings(argv[3]));
            else
                previewLinks(wheel, wheel);
            return 0;
        }
        if (action == "switches") {
            if (argc != 3 && !(argc == 4 && std::string(argv[3]) == "--cpp"))
                throw std::invalid_argument(usage);
            std::ifstream input(argv[2]);
            if (!input)
                throw std::runtime_error("Cannot open the switch configuration.");
            auto doc = switch_plan::readDocument(input);
            sim::expandSceneProperties(doc);
            const auto plan = switch_plan::resolve(doc);
            if (argc == 4)
                switch_plan::writeHeader(plan, std::cout);
            else
                switch_plan::preview(plan, std::cout);
            return 0;
        }
        if (action == "compile-dial" && argc == 3) {
            sim::compileDial(argv[2], std::cout);
            return 0;
        }
        if (action == "defaults" && argc == 2) {
            std::cout << sim::factorySettings().dump(2) << '\n';
            return 0;
        }
        if ((action == "check" || action == "export") && argc <= 3) {
            const auto doc = argc == 3 ? sim::readSettings(argv[2]) : sim::readWheel(local);
            if (action == "export")
                std::cout << sim::shareableSettings(doc).dump(2) << '\n';
            else {
                sim::parseConfig(doc);
                std::cout << "Valid simulator settings, version " << doc.at("version") << ".\n";
            }
            return 0;
        }
        const bool restore = action == "restore";
        const bool defaults = action == "restore-defaults";
        const int required = restore || defaults ? 2 : 3;
        const bool save = argc == required + 1 && std::string(argv[required]) == "--save";
        if ((!restore && !defaults && action != "apply") || (argc != required && !save))
            throw std::invalid_argument(usage);
        if (restore && !fs::exists(previous))
            throw std::runtime_error("No config.previous.local.json to restore.");
        const auto source =
            defaults ? sim::factorySettings() : sim::readSettings(restore ? previous : fs::path(argv[2]));
        update(source,
               defaults  ? SettingsAction::defaults
               : restore ? SettingsAction::restore
                         : SettingsAction::apply,
               save);
        return 0;
    } catch (const nlohmann::json::exception&) {
        std::cerr << "Invalid JSON or incomplete simulator settings.\n";
    } catch (const std::exception& error) {
        std::cerr << error.what() << '\n';
    }
    return 1;
}
