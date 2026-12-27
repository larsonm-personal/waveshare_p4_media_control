#pragma once
#include <esp_wifi_types.h>
#include <string>
#include <string_view>

namespace wifi_settings {
constexpr size_t maxFile = 1024;
enum class Status { missing, ready, invalid };

// One proposal in RAM between eject and the local decision. No NVS writes
// during inspection. The radio gets a short-lived copy only when needed.
class Settings {
public:
    Settings() = default;
    Settings(const Settings&) = delete;
    Settings& operator=(const Settings&) = delete;
    ~Settings() { clear(); }

    // A valid blank form has no error and an empty ssid().
    const char* inspect(std::string_view json);
    std::string_view ssid() const { return network; }
    bool encryptedInput() const { return encrypted; }
    bool save() const;
    void clear();

    // A missing key or damaged record must never look like an unconfigured unit.
    static Status load(wifi_config_t& config);

private:
    std::string network;
    char password[64]{};
    bool encrypted{};
};
} // namespace wifi_settings
