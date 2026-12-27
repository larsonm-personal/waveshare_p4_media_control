#include "home_assistant.h"
#include "server.h"
#include <ha_discovery.h>
#include <home_assistant/ha_esp.h>
#ifdef PUCK_OTA_DEMO
#include "equipment/ha_fixture.h"
#endif
#include <nlohmann/json.hpp>
#include <utility>

namespace maintenance::webmin {
std::string searchHomeAssistant() {
    auto results = ha_discovery::search();
    auto list = nlohmann::json::array();
    if (results && !job.cancel) {
        for (const auto& server : *results)
            list.push_back({{"name", server.name}, {"origin", server.origin}});
    }
    const nlohmann::json response = {{"servers", std::move(list)}, {"failed", !results || job.cancel}};
    return response.dump(-1, ' ', true, nlohmann::json::error_handler_t::replace);
}

// Check the approved account independently of any draft, scene or live readings.
static nlohmann::json readLinks(const ha_enrollment::Roles& roles) {
    const auto saved = ha_enrollment::switchAccount(roles);
    if (!saved)
        return {{"error", "Set up Home Assistant first."}};
    const char* ca = nullptr;
#ifdef PUCK_OTA_DEMO
    namespace fixture = ota_trial::lan::ha_fixture;
    fixture::ReadOnlyServer peer(saved->origin);
    if (peer.error)
        return {{"error", peer.error}};
    ca = fixture::certificate();
#endif
    ha::SwitchReader reader(*saved, ca);
    auto states = nlohmann::json::object();
    for (size_t i = 0; i < saved->entities.size(); ++i) {
        const auto& entity = saved->entities[i];
        if (entity.empty())
            continue;
        if (job.cancel || !portal.remaining() || !portal.connected())
            return {{"error", "Connection closed."}};
        const auto reply = reader.read(entity);
        if (reply.outcome == ha::Outcome::stopSession)
            return {{"error", "Check the saved server and authorize Home Assistant again."}};
        if (reply.outcome == ha::Outcome::retry)
            return {{"error", "No valid reply. Check the connection and try again."}};
        auto& state = states[roles.switches[i].id];
        const auto& value = reply.value.state;
        if (reply.outcome == ha::Outcome::stopEntity || value == "unavailable")
            state = "unavailable";
        else
            state = (value == "on" || value == "off") ? value : "unknown";
    }
    return {{"states", states}};
}

std::string checkLinks(const ha_enrollment::Roles& roles) {
    try {
        return readLinks(roles).dump(-1, ' ', true);
    } catch (const std::exception&) {
        return R"({"error":"Check the saved Home Assistant account."})";
    }
}
} // namespace maintenance::webmin
