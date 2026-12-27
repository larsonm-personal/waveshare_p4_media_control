#include "discovery.h"
#include "switch_links.h"
#include "ha_https.h"
#include <nlohmann/json.hpp>

namespace ha_enrollment {
namespace {
using Json = nlohmann::json;
constexpr size_t maxBytes = 2 * 1024 * 1024;

std::string field(const Json& item, const char* key) {
    auto it = item.find(key);
    return it != item.end() && it->is_string() ? it->get<std::string>() : "";
}

Discovery parse(const std::string& body) {
    Discovery result;
    // Discard each state as it finishes. Don't build a DOM for the whole house.
    auto collect = [&](int depth, Json::parse_event_t event, Json& item) {
        if (depth != 1 || event != Json::parse_event_t::object_end)
            return true;
        auto id = field(item, "entity_id");
        if (validAccessoryId(id) || validSceneId(id)) {
            auto attr = item.find("attributes");
            auto label = attr == item.end() ? "" : field(*attr, "friendly_name");
            auto state = field(item, "state");
            // A never-activated scene can have unknown state, others report a timestamp.
            if (validSceneId(id))
                state = state == "unavailable" ? "unavailable" : "ready";
            else if (state != "on" && state != "off")
                state = "unavailable";
            if (label.size() > 96)
                label.clear();
            if (result.switches.size() < 128)
                result.switches.push_back({std::move(id), std::move(label), std::move(state)});
            else
                result.error = "Too many HA choices";
        }
        return false;
    };
    auto root = Json::parse(body, collect, false);
    if (!root.is_array() || !root.empty())
        return {"Invalid state list", {}};
    return result;
}
} // namespace

Discovery discover(const std::string& origin, const char* token, const char* ca) {
    auto [status, body] = https::Connection(origin, ca).request("/api/states", token, maxBytes);
    if (status == 401 || status == 403)
        return {"Authorization refused", {}};
    if (body.size() > maxBytes)
        return {"State list too large", {}};
    if (status != 200)
        return {"Check HTTPS address and certificate", {}};
    return parse(body);
}
} // namespace ha_enrollment
