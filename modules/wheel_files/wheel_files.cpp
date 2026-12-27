#include "wheel_files.h"
#include <private_ir.h>
#include <scene_config.h>
#include <switch_config.h>
#include <nlohmann/json.hpp>
#include <algorithm>
#include <sstream>
#include <stdexcept>

namespace wheel_files {
void Pair::add(Json& sections, Json value) const {
    auto& parent = page() ? sections["pages"] : sections;
    if (menu()) {
        if (!value.contains("source") || value.at("source") != key)
            throw InvalidJson(live);
        parent["menus"].push_back(std::move(value));
    } else {
        parent[key] = std::move(value);
    }
}

const Json& Pair::get(const Json& sections) const {
    const auto& parent = page() ? sections.at("pages") : sections;
    if (!menu())
        return parent.at(key);
    const auto& menus = parent.at("menus");
    const auto match = std::find_if(menus.begin(), menus.end(),
                                    [this](const auto& item) { return item.at("source") == key; });
    if (match == menus.end())
        throw InvalidJson(live);
    return *match;
}

// The four logical sections are also the units of review and restore.
Json split(Json wheel) {
    Json parts;
    for (const char* section : {"display", "pages", "scenes"}) {
        parts[section] = std::move(wheel.at(section));
        wheel.erase(section);
    }
    parts["room"] = std::move(wheel);
    return parts;
}

namespace {
// Keep the large page tree in place when exporting or comparing sections on the P4.
Json roomSection(const Json& wheel) {
    Json room = Json::object();
    for (const auto& [name, value] : wheel.items())
        if (name != "pages" && name != "display" && name != "scenes")
            room[name] = value;
    return room;
}

void fields(const Json& value, std::initializer_list<std::string_view> names) {
    if (!value.is_object())
        throw std::runtime_error("Expected a settings object.");
    for (const auto& [key, item] : value.items())
        if (std::find(names.begin(), names.end(), key) == names.end())
            throw std::runtime_error("Unknown setting.");
}
} // namespace

Files render(const Json& wheel, bool templates) {
    Files result;
    const auto room = roomSection(wheel);
    for (size_t i = 0; i < result.size(); ++i) {
        const auto& pair = pairs[i];
        const auto& part = std::string_view(pair.key) == "room" ? room : pair.get(wheel);
        auto& text = result[i];
        if (templates)
            text = std::string("// Factory settings. Copy to ") + pair.live + " to edit.\n";
        else
            text = "// Current settings. Save, eject, then confirm changes on the puck.\n";
        text += pair.help;
        auto body = part.dump(2);
        if (pair.page() && text.size() + body.size() + 1 > maxFile)
            body = part.dump();
        text += body + "\n";
        if (text.size() > maxFile)
            throw std::runtime_error("Settings file too large.");
    }
    return result;
}

namespace {
Json parse(const std::string& text, const char* name, size_t limit = maxFile) {
    if (text.size() > limit)
        throw std::runtime_error("Settings file too large.");
    std::istringstream input(text);
    try {
        return switch_plan::readDocument(input, true);
    } catch (const std::exception&) {
        throw InvalidJson(name);
    }
}

Json assemble(Json parts) {
    auto doc = std::move(parts.at("room"));
    parts.erase("room");
    fields(doc, {"version", "properties", "switches", "lighting_scenes", "subscenes", "receiver_guard",
                 "new_scene_defaults", "all_off", "scene_worker", "volume_ceiling_db", "remotes", "roku_ir",
                 "demo"});
    if (doc.at("version") != 4)
        throw std::runtime_error("Expected wheel version 4.");
    if (doc.contains("demo"))
        fields(doc.at("demo"), {"initial_scene", "volume"});
    if (doc.contains("scene_worker"))
        fields(doc.at("scene_worker"), {"max_attempts", "timeout_ms"});
    for (auto& [name, section] : parts.items())
        doc[name] = std::move(section);
    fields(doc.at("display"), {"dark_after_seconds", "deep_sleep_after_minutes", "elapsed_time",
                               "volume_ring", "show_audio", "show_video", "remote_min_button_px", "theme"});
    return doc;
}

Json validate(Json parts) {
    auto result = sim::sceneSettings(assemble(std::move(parts)));
    const auto& home = result.at("pages").at("home");
    if (!ir_button::privateSignals(home).empty())
        throw std::runtime_error("Keep private IR captures off USB.");
    // Normalization adds omitted defaults. Check that the next export still fits.
    render(result);
    if (result.dump().size() > maxRecord)
        throw std::runtime_error("Wheel too large.");
    return result;
}

} // namespace

Json read(const Files& files) {
    Json parts;
    for (size_t i = 0; i < files.size(); ++i)
        pairs[i].add(parts, parse(files[i], pairs[i].live));
    return validate(std::move(parts));
}

// Webmin edits a complete section. Validate the same linked wheel as a USB edit.
Json withSection(const Json& wheel, std::string_view section, const std::string& input) {
    auto parts = split(wheel);
    if (!parts.contains(section))
        throw std::invalid_argument("Unknown settings section");
    parts.at(section) = parse(input, "Webmin draft", section == "pages" ? maxRecord : maxFile);
    return validate(std::move(parts));
}

std::string changes(const Json& current, const Json& next) {
    std::string result;
    for (const auto* key : {"display", "pages", "scenes", "room"}) {
        const bool same = std::string_view(key) == "room" ? roomSection(current) == roomSection(next)
                                                          : current.at(key) == next.at(key);
        if (same)
            continue;
        if (!result.empty())
            result += ", ";
        result += key;
    }
    return result;
}

sim::DialDefaults dial(const Json& wheel) {
    auto cfg = sim::parseWheel(wheel);
    sim::DialDefaults result;
    result.settings = cfg.policy;
    result.pages = cfg.pages.bindings;
    result.shortcuts = std::move(cfg.pages.shortcuts);
    static_cast<page_config::HomeBindings&>(result) = std::move(cfg.pages);
    // The display only needs the label and a public catalog identity for an IR preview.
    auto publicPreview = [](page_config::HomeButton& binding) {
        if (auto* ir = std::get_if<ir_button::Button>(&binding))
            if (auto* frame = std::get_if<ir_button::Signal>(&ir->source))
                *frame = {};
    };
    for (auto& binding : result.buttons)
        publicPreview(binding);
    for (auto& entry : result.byScene)
        for (auto& slot : entry.second.ring)
            publicPreview(slot.second);
    static_cast<sim::SceneSet&>(result) = std::move(cfg);
    for (size_t i = 1; i < result.targets.size(); ++i)
        result.draftPrefixes[i] = sim::draftPrefix(result, i, wheel.at("scenes").at(i - 1));
    return result;
}
} // namespace wheel_files
