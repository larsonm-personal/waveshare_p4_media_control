#include "shortcut_json.h"
#include "action_json.h"
#include <puck_documents.hpp>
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

} // namespace

Shortcuts readShortcuts(const Json& items, const SceneIds& ids) {
    if (items.is_array() && items.empty())
        return {};
    const auto triggers = puck::abi::Documents().triggers(items);
    Shortcuts result(triggers.size());
    Actions pending(ids);
    for (size_t i = 0; i < triggers.size(); ++i) {
        const auto& t = triggers[i];
        const Trigger trigger{static_cast<std::uint8_t>(t.usage), bool(t.ctrl), bool(t.shift)};
        const auto path = "pages.shortcuts[" + std::to_string(i) + "].bind";
        result[i].trigger = trigger;
        pending.add(items.at(i).at("bind"), path, PK_SITE_SHORTCUT,
                    [&result, i](HomeButton value) { result.at(i).bind = std::move(value); });
    }
    pending.finish();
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
