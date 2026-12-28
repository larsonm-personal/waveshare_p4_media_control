#pragma once
#include <access.h>
#include <array>
#include <map>
#include <string>

namespace live_room {
using Files = std::map<std::string, std::string>;
// The USB drive is a collection of bytes. Only firmware parses the files.
// A transfer never contains the private flash or random bytes.
struct Media {
    local_admin::Station station;
    int bars = -1;
    bool reviewOnEject = false;
    Files files;
    std::array<uint8_t, 20> random{};
    bool mount();
    bool publish(const Files& changes);
    static void sync();
};
} // namespace live_room
