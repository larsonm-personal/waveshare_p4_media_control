#include "settings.h"
#include "seal.h"
#include <algorithm>
#include <cJSON.h>
#include <mbedtls/platform_util.h>
#include <nvs_handle.hpp>
#include <cstring>
#include <memory>

namespace wifi_settings {
namespace {
constexpr char space[] = "wifi_cfg", record[] = "network_v1";
using Json = std::unique_ptr<cJSON, decltype(&cJSON_Delete)>;
bool printable(std::string_view text) {
    return std::none_of(text.begin(), text.end(), [](unsigned char c) { return c < 32 || c == 127; });
}
} // namespace

void Settings::clear() {
    mbedtls_platform_zeroize(password, sizeof(password));
    network.clear();
    encrypted = false;
}

const char* Settings::inspect(std::string_view json) {
    clear();
    if (json.starts_with("\xef\xbb\xbf"))
        json.remove_prefix(3);
    if (json.empty() || json.size() > maxFile || json.find('\0') != json.npos ||
        json.find("\\u0000") != json.npos)
        return "Invalid settings file";
    const char* end = nullptr;
    Json root(cJSON_ParseWithLengthOpts(json.data(), json.size(), &end, false), cJSON_Delete);
    if (!root || !cJSON_IsObject(root.get()) || cJSON_GetArraySize(root.get()) != 2 ||
        json.find_first_not_of(" \t\n\r", end - json.data()) != json.npos)
        return "Invalid settings JSON";
    auto* version = cJSON_GetObjectItemCaseSensitive(root.get(), "version");
    auto* wifi = cJSON_GetObjectItemCaseSensitive(root.get(), "wifi");
    if (!cJSON_IsNumber(version) || version->valuedouble != 1)
        return "Unknown settings version";
    if (!cJSON_IsObject(wifi) || cJSON_GetArraySize(wifi) != 2)
        return "Check Wi-Fi settings";
    auto* name = cJSON_GetStringValue(cJSON_GetObjectItemCaseSensitive(wifi, "ssid"));
    auto* value = cJSON_GetStringValue(cJSON_GetObjectItemCaseSensitive(wifi, "password"));
    if (!name || !value)
        return "Missing Wi-Fi fields";
    if (!*name && !*value)
        return nullptr; // An empty template, even if reformatted.
    std::string_view input(value);
    const char* error = nullptr;
    if (!*name || std::strlen(name) > 32 || !printable(name))
        error = "Invalid network name";
    else if (input.starts_with("sealed:")) {
        encrypted = true;
        if (!unseal(name, input, password))
            error = "Cannot unlock password";
    } else {
        if (input.starts_with("plain:"))
            input.remove_prefix(6);
        if (input.size() < 8 || input.size() > 63 || !printable(input))
            error = "Check Wi-Fi password";
        else
            std::memcpy(password, input.data(), input.size());
    }
    mbedtls_platform_zeroize(value, std::strlen(value));
    if (error)
        clear();
    else
        network = name;
    return error;
}

bool Settings::save() const {
    if (network.empty())
        return false;
    std::string protectedValue;
    if (!seal(network, password, protectedValue))
        return false;
    // Rebuild a clean document. No part of the original JSON is saved verbatim.
    Json root(cJSON_CreateObject(), cJSON_Delete);
    if (!root || !cJSON_AddNumberToObject(root.get(), "version", 1))
        return false;
    auto* wifi = cJSON_AddObjectToObject(root.get(), "wifi");
    char saved[maxFile + 1];
    if (!wifi || !cJSON_AddStringToObject(wifi, "ssid", network.c_str()) ||
        !cJSON_AddStringToObject(wifi, "password", protectedValue.c_str()) ||
        !cJSON_PrintPreallocated(root.get(), saved, sizeof(saved), false))
        return false;
    // Check the new record using the persisted key before replacing an old one.
    Settings check;
    if (check.inspect(saved) || !check.encrypted || check.network != network ||
        std::strcmp(check.password, password))
        return false;
    auto storage = nvs::open_nvs_handle(space, NVS_READWRITE);
    return storage && storage->set_string(record, saved) == ESP_OK && storage->commit() == ESP_OK;
}

Status Settings::load(wifi_config_t& config) {
    config = {};
    esp_err_t error;
    auto storage = nvs::open_nvs_handle(space, NVS_READONLY, &error);
    if (!storage)
        return error == ESP_ERR_NVS_NOT_FOUND ? Status::missing : Status::invalid;
    char json[maxFile + 1];
    error = storage->get_string(record, json, sizeof(json));
    if (error == ESP_ERR_NVS_NOT_FOUND)
        return Status::missing;
    Settings saved;
    if (error != ESP_OK || saved.inspect(json) || !saved.encrypted)
        return Status::invalid;
    std::memcpy(config.sta.ssid, saved.network.data(), saved.network.size());
    std::memcpy(config.sta.password, saved.password, sizeof(saved.password));
    config.sta.threshold.authmode = WIFI_AUTH_WPA2_PSK;
    return Status::ready;
}
} // namespace wifi_settings
