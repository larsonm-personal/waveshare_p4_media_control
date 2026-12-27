#pragma once
#include <array>
#include <cstdint>
#include <string>
#include <string_view>

namespace local_admin {
class Credentials {
public:
    bool load(const char* json);
    bool verify(std::string_view password) const;
    std::string_view ssid() const { return wifi; }

private:
    bool parseHash(std::string_view record);
    std::string wifi, salt;
    unsigned rounds{};
    std::array<uint8_t, 32> digest{};
};
} // namespace local_admin
