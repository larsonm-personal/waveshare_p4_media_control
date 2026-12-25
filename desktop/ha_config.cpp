#include "home_assistant.h"
#include <algorithm>
#include <regex>
#include <stdexcept>
#include <nlohmann/json.hpp>

namespace sim {
Endpoint parseEndpoint(const Json& ha) {
    Endpoint ep{};
    std::smatch parts;
    const auto origin = ha.at("origin").get<std::string>();
    if (!std::regex_match(origin, parts,
            std::regex(R"(^(https?)://([A-Za-z0-9][A-Za-z0-9.-]*)(?::([0-9]{1,5}))?/?$)")))
        throw std::runtime_error("Set an HTTPS origin without a path or credentials.");
    ep.server.host = parts[2];
    ep.server.tls = parts[1] == "https";
    if (!ep.server.tls && ep.server.host != "127.0.0.1")
        throw std::runtime_error("Use HTTPS for Home Assistant. Only 127.0.0.1 can use HTTP.");
    if (ep.server.host == "homeassistant.example.test")
        throw std::runtime_error("Set the Home Assistant origin in config.local.json.");
    const int port = parts[3].matched ? std::stoi(parts[3]) : (ep.server.tls ? 443 : 80);
    if (!port || port > 65535) throw std::runtime_error("Invalid Home Assistant port.");
    ep.server.port = static_cast<unsigned short>(port);
    auto add = [&](Role role, const std::string& id) {
        const bool plug = role == Role::plug;
        if (id.size() > 128 || !std::regex_match(id, std::regex(plug ?
                R"(^switch\.[a-z0-9_]+$)" : R"(^media_player\.[a-z0-9_]+$)")))
            throw std::runtime_error("Invalid Home Assistant entity ID.");
        if (plug && std::any_of(ep.sources.begin(), ep.sources.end(),
                [&](const Source& s) { return s.entity.id == id; }))
            throw std::runtime_error("Each subwoofer switch must have a distinct entity ID.");
        ep.sources.push_back({role, ha::Entity(id)});
    };
    add(Role::receiver, ha.at("denon"));
    add(Role::tv, ha.at("lg"));
    if (!ha.at("player").get<std::string>().empty()) add(Role::player, ha.at("player"));
    const auto& subs = ha.at("subwoofers");
    if (!subs.is_array() || subs.size() > 8) throw std::runtime_error("Expected up to eight subwoofer switches.");
    for (const auto& id : subs) add(Role::plug, id);
    return ep;
}

// One read at a time. An overdue source takes precedence over a fresh retry.
std::optional<size_t> Endpoint::next(ha::Millis now) const {
    std::optional<size_t> result;
    for (size_t i = 0; i < sources.size(); ++i) {
        const auto& item = sources[i].entity;
        if (item.outcome() == ha::Outcome::stopSession) return {};
        if (item.due(now) && (!result || item.nextPoll() < sources[*result].entity.nextPoll()))
            result = i;
    }
    return result;
}
} // namespace sim
