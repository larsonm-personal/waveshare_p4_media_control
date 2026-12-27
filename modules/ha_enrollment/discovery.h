#pragma once
#include <string>
#include <vector>

namespace ha_enrollment {
struct Switch {
    std::string id, name, state;
};
struct Discovery {
    const char* error = nullptr;
    std::vector<Switch> switches;
};

// Reads /api/states only. With no private CA, use the ESP-IDF certificate bundle.
Discovery discover(const std::string& origin, const char* token, const char* ca = nullptr);
using Lookup = Discovery (*)(const std::string&, const char*);
} // namespace ha_enrollment
