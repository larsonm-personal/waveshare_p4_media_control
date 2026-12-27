#include "config_store.h"
#include <switch_links.h>
#include <algorithm>
#include <stdexcept>

namespace sim {
Config parseConfig(const Json& doc) {
    auto config = parseWheel(doc);
    if (!doc.contains("home_assistant"))
        return config;
    const auto& ha = doc.at("home_assistant");
    if (ha.is_object() && !ha.contains("switches") && !ha.contains("switch_options"))
        return config;
    // Only the assignment status reaches the offline dial. Invalid private
    // links must not prevent browsing or editing the public scene plan.
    try {
        const auto links = ha_enrollment::resolveSwitchLinks(config.switches, ha);
        for (const auto& id : links.entities)
            config.switchLinks.push_back(id.empty() ? SwitchLink::unlinked : SwitchLink::linked);
    } catch (const std::runtime_error&) {
        config.switchLinks.assign(config.switches.size(), SwitchLink::invalid);
    }
    return config;
}

namespace {
// Keep entity IDs behind the storage callback. Labels can repeat, so the
// picker returns the position in the original list, even after filtering.
OutletCatalog readCatalog(const Json& ha, const std::vector<switch_plan::Switch>& roles,
                          const std::filesystem::path& local) {
    const auto& options = ha.at("switch_options");
    if (!options.is_array() || options.empty())
        throw std::runtime_error("Expected an outlet list.");
    OutletCatalog catalog;
    std::vector<std::string> ids;
    for (const auto& item : options) {
        const auto id = item.at("entity_id").get<std::string>();
        const auto label = item.at("label").get<std::string>();
        if (!ha_enrollment::validSwitchId(id) || std::find(ids.begin(), ids.end(), id) != ids.end())
            throw std::runtime_error("Expected distinct Home Assistant switches.");
        if (label.size() > 64 || label.find_first_not_of(' ') == std::string::npos ||
            std::any_of(label.begin(), label.end(), [](unsigned char c) { return c < 32 || c == 127; }))
            throw std::runtime_error("Expected an outlet label.");
        ids.push_back(id);
        catalog.labels.push_back(label);
    }

    const auto links = ha_enrollment::resolveSwitchLinks(roles, ha);
    for (const auto& entity : links.entities) {
        if (entity.empty()) {
            catalog.assigned.push_back(std::nullopt);
            continue;
        }
        const auto it = std::find(ids.begin(), ids.end(), entity);
        if (it == ids.end())
            throw std::runtime_error("A linked outlet is missing from the list.");
        catalog.assigned.push_back(std::size_t(it - ids.begin()));
    }

    catalog.save = [local, roles, options, ids](std::size_t slot, Outlet previous, Outlet next) {
        try {
            auto doc = readSettings(local);
            auto& current = doc.at("home_assistant");
            // Reject a reordered list or a link changed while the picker was open.
            if (current.at("switch_options") != options)
                return false;
            const auto before = ha_enrollment::resolveSwitchLinks(roles, current);
            if (before.entities[slot] != (previous ? ids[*previous] : ""))
                return false;
            const auto& key = roles[slot].id;
            auto& map = current["switches"];
            if (next)
                map[key]["entity_id"] = ids[*next];
            else
                map.erase(key);
            ha_enrollment::resolveSwitchLinks(roles, current); // The selected outlet may now be taken.
            writeSettings(local.parent_path(), doc, nullptr);  // Keep public undo history intact.
            return true;
        } catch (const std::exception&) {
            return false;
        }
    };
    return catalog;
}
} // namespace

void configureOutlets(Config& config, const Json& doc, const std::filesystem::path& local) {
    const auto ha = doc.find("home_assistant");
    if (ha == doc.end() || !ha->contains("switch_options"))
        return;
    try {
        config.outlets = readCatalog(*ha, config.switches, local);
    } catch (const std::exception&) {
        // Keep the room usable, but never substitute demo choices for a bad list.
        config.switchLinks.assign(config.switches.size(), SwitchLink::invalid);
    }
}
} // namespace sim
