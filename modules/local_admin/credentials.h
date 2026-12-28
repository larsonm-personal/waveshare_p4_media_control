#pragma once
#include <array>
#include <cstdint>
#include <string>
#include <string_view>

namespace local_admin {
// A random device token that a person can type. Do not use this check
// for a user-chosen password. Only the local display needs the original.
class Credentials {
public:
    using Random = std::array<uint8_t, 20>;
    static std::string generate(const Random& bytes);
    bool set(std::string_view network, std::string_view generated);
    bool verify(std::string_view password) const;
    std::string_view ssid() const { return wifi; }

private:
    std::string wifi;
    std::array<uint8_t, 32> digest{};
};
} // namespace local_admin
