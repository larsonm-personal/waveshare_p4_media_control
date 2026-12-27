#pragma once
#include <device_secret.h>
#include <string_view>

namespace wifi_settings {
// Bind the protected password to the exact network name.
using device_secret::prefix;
bool seal(std::string_view ssid, std::string_view password, std::string& result);
bool unseal(std::string_view ssid, std::string_view record, char (&password)[64]);
} // namespace wifi_settings
