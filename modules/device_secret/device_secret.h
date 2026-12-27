#pragma once
#include <span>
#include <string>
#include <string_view>

namespace device_secret {
// Each purpose has its own device key. Context is authenticated, e.g. the HA origin.
inline constexpr std::string_view prefix = "sealed:v1:";
bool seal(const char* keySpace, std::string_view context, std::string_view secret, std::string& result);
bool unseal(const char* keySpace, std::string_view context, std::string_view record, std::span<char> output);
} // namespace device_secret
