#include "shortcut_json.h"
#include "action_json.h"
#include "ir_button.h"
#include "key_names.h"
#include <iterator>
#include <stdexcept>
#include <string_view>
#include <nlohmann/json.hpp>

namespace page_config {
namespace {
using Json = nlohmann::json;
using keyboard::first;
using keyboard::names;

std::string lower(const Json& value, const std::string& path) {
    if (!value.is_string())
        throw std::runtime_error("Expected a key name at " + path);
    auto text = value.get<std::string>();
    std::transform(text.begin(), text.end(), text.begin(),
                   [](char c) { return c >= 'A' && c <= 'Z' ? char(c - 'A' + 'a') : c; });
    return text;
}

Trigger readTrigger(const Json& item, const std::string& path) {
    const auto key = lower(item.at("key"), path + ".key");
    const auto it = std::find(std::begin(names), std::end(names), key);
    if (it == std::end(names))
        throw std::runtime_error("Unknown keyboard key at " + path + ".key");
    const auto& mods = item.at("mods");
    const auto location = path + ".mods";
    if (!mods.is_array())
        throw std::runtime_error("Expected a modifier list at " + location);
    bool ctrl = false, alt = false, shift = false;
    for (const auto& value : mods) {
        const auto name = lower(value, location);
        if (name == "ctrl" && !ctrl)
            ctrl = true;
        else if (name == "alt" && !alt)
            alt = true;
        else if (name == "shift" && !shift)
            shift = true;
        else
            throw std::runtime_error("Unknown or repeated modifier at " + location);
    }
    if (ctrl == alt)
        throw std::runtime_error("Use either Ctrl or Alt with optional Shift at " + location);
    return {static_cast<std::uint8_t>(first + (it - names)), ctrl, shift};
}

std::string row(size_t i) {
    return "pages.shortcuts[" + std::to_string(i) + "]";
}
} // namespace

Shortcuts readShortcuts(const Json& items, const SceneIds& ids) {
    if (!items.is_array())
        throw std::runtime_error("Expected an array at pages.shortcuts");
    Shortcuts result;
    for (size_t i = 0; i < items.size(); ++i) {
        const auto path = row(i);
        const auto& item = items[i];
        if (item.size() != 3 || !item.contains("mods") || !item.contains("key") || !item.contains("bind"))
            throw std::runtime_error("Expected mods, key and bind at " + path);
        const auto trigger = readTrigger(item, path);
        const auto match = findShortcut(result, trigger);
        if (match != result.end())
            throw std::runtime_error("Duplicate shortcut at " + row(match - result.begin()) + " and " + path);
        const auto& bind = item.at("bind");
        if (bind == "none" || ir_button::embedsSignal(bind))
            throw std::runtime_error("Use a Home action or public catalog reference at " + path + ".bind");
        result.push_back({trigger, readBinding(bind, path + ".bind", ids, BindingSite::shortcut)});
    }
    return result;
}

Json writeShortcuts(const Shortcuts& shortcuts) {
    auto result = Json::array();
    for (const auto& [trigger, bind] : shortcuts) {
        auto mods = Json::array({trigger.ctrl ? "ctrl" : "alt"});
        if (trigger.shift)
            mods.push_back("shift");
        result.push_back(
            {{"mods", mods}, {"key", names[trigger.usage - first]}, {"bind", writeBinding(bind)}});
    }
    return result;
}
} // namespace page_config
