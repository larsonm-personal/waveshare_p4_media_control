#include "seal.h"
#include <device_secret.h>
#include <cstring>

namespace wifi_settings {
// Keep existing Wi-Fi records and their key namespace compatible across updates.
bool seal(std::string_view ssid, std::string_view password, std::string& result) {
    return password.size() >= 8 && password.size() <= 63 &&
           device_secret::seal("wifi_key", ssid, password, result);
}

bool unseal(std::string_view ssid, std::string_view record, char (&password)[64]) {
    return device_secret::unseal("wifi_key", ssid, record, password) && std::strlen(password) >= 8;
}
} // namespace wifi_settings
