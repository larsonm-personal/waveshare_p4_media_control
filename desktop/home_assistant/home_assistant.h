#pragma once
#include <ha_observer.h>
#include <nlohmann/json_fwd.hpp>
#include <vector>

namespace sim {
struct Server {
    std::string host;
    unsigned short port{};
    bool tls{};
};
enum class Role { receiver, tv, player, plug };
struct Source {
    Role role{};
    ha::Entity entity;
};
struct Endpoint {
    Server server{};
    std::vector<Source> sources;
    std::optional<size_t> next(ha::Millis now) const;
};

using Json = nlohmann::json;
Server parseServer(const Json& ha);
Endpoint parseEndpoint(const Json& ha);
ha::Reply fetch(const Server& server, const std::string& id);
} // namespace sim
