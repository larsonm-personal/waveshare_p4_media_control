#include "wheel_files.h"
#include <private_ir.h>
#include <scene_config.h>
#include <theme_config.h>
#include <puck_documents.hpp>
#include <nlohmann/json.hpp>
#include <algorithm>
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
// Keep the large page tree in place when exporting sections on the P4.
Json roomSection(const Json& wheel) {
    Json room = Json::object();
    for (const auto& [name, value] : wheel.items())
        if (name != "pages" && name != "display" && name != "scenes")
            room[name] = value;
    return room;
}

} // namespace

Files render(const Json& wheel, bool templates) {
    Files result;
    const auto room = roomSection(wheel);
    puck::abi::Documents documents;
    for (size_t i = 0; i < result.size(); ++i) {
        const auto& pair = pairs[i];
        const auto& part = std::string_view(pair.key) == "room" ? room : pair.get(wheel);
        result[i] = documents.render(i, part, templates);
    }
    return result;
}

namespace {
Json parse(puck::abi::Documents& documents, const std::string& text, const char* name) {
    if (text.size() > maxFile)
        throw std::runtime_error("Settings file too large.");
    try {
        return documents.load(text);
    } catch (const std::invalid_argument&) {
        throw InvalidJson(name);
    }
}

Json assemble(Json parts) {
    auto doc = std::move(parts.at("room"));
    parts.erase("room");
    // Check the room before adding the other sections. A room file
    // must never be allowed to supply a page or display replacement.
    puck::abi::Documents documents;
    documents.check(doc.dump(), PK_SECTION_ROOM, false);
    documents.check(parts.at("display").dump(), PK_SECTION_DISPLAY, false);
    for (auto& [name, section] : parts.items())
        doc[name] = std::move(section);
    return doc;
}

Json validate(Json wheel, Files* files = nullptr) {
    auto result = sim::sceneSettings(wheel);
    const auto& home = result.at("pages").at("home");
    if (!ir_button::privateSignals(home).empty())
        throw std::runtime_error("Keep private IR captures off USB.");
    // Normalization adds omitted defaults. Check that the next export still fits.
    auto encoded = render(result);
    if (files)
        *files = std::move(encoded);
    if (result.dump().size() > maxRecord)
        throw std::runtime_error("Wheel too large.");
    return result;
}

} // namespace

Edit::Edit(const Json& base, Json wheel) : previous(base.dump()) {
    // Inputs are already public trees. Validate the full document before
    // normalizing and keep exactly the bytes checked against the file limit.
    puck::abi::Documents documents;
    documents.check(wheel.dump(), PK_SECTION_WHEEL, false);
    Files all;
    checked = validate(std::move(wheel), &all);
    mask = documents.publication(base, checked);
    for (size_t i = 0; i < all.size(); ++i)
        if (mask & (1u << i))
            writes.emplace(pairs[i].live, std::move(all[i]));
}

Edit Edit::display(const Json& base, const Json& settings) {
    // A local timer/visibility change starts from a validated wheel. Only
    // the typed display settings may enter it. Keep the approved theme.
    Edit edit(base);
    auto& value = edit.checked.at("display");
    value.update(sim::displaySettings(page_config::readDisplay(settings, true)));
    puck::abi::Documents documents;
    edit.mask = documents.publication(base, edit.checked);
    for (size_t i = 0; i < std::size(pairs); ++i) {
        if (!(edit.mask & (1u << i)))
            continue;
        if (std::string_view(pairs[i].key) != "display")
            throw std::runtime_error("Unexpected display edit");
        edit.writes.emplace(pairs[i].live, documents.render(i, value, false));
    }
    return edit;
}

Json read(const Files& files) {
    Json parts;
    {
        puck::abi::Documents documents;
        for (size_t i = 0; i < files.size(); ++i)
            pairs[i].add(parts, parse(documents, files[i], pairs[i].live));
    }
    return validate(assemble(std::move(parts)));
}

// Webmin edits a complete section. Validate the same linked wheel as a USB edit.
Json withSection(const Json& wheel, std::string_view section, const std::string& input, uint64_t base,
                 uint64_t expected) {
    Json proposal;
    {
        puck::abi::Documents documents;
        try {
            proposal = documents.replace(wheel, section, input, base, expected);
        } catch (const std::invalid_argument&) {
            const auto issue = documents.result().diagnostic;
            if (issue >= PK_DIAGNOSTIC_ENCODING && issue <= PK_DIAGNOSTIC_NUMBER)
                throw InvalidJson("Webmin draft");
            throw;
        }
    }
    return validate(std::move(proposal));
}

std::string changes(const Json& current, const Json& next, uint64_t base, uint64_t expected) {
    return puck::abi::Documents{}.changes(current, next, base, expected);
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
