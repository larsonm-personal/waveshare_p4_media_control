#pragma once
#include <optional>
#include <string>
#include <vector>

namespace ha_discovery {
struct Server {
    std::string name, origin;
};
// Call on a worker after the station has an IPv4 lease. A failed search
// differs from a successful search with no replies. No HA login is involved.
std::optional<std::vector<Server>> search();
} // namespace ha_discovery
