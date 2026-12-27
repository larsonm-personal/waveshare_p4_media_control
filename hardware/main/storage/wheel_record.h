#pragma once
#include <wheel_files.h>
#include <nvs_flash.h>
#include <nvs_handle.hpp>
#include <nlohmann/json.hpp>

namespace wheel_record {
inline constexpr char key[] = "wheel_v1";
inline constexpr char space[] = "puck";
inline constexpr char selector[] = "_remote_bank";

inline bool readRecord(std::string& out) {
    if (nvs_flash_init() != ESP_OK)
        return false;
    esp_err_t error;
    auto storage = nvs::open_nvs_handle(space, NVS_READONLY, &error);
    if (!storage)
        return error == ESP_ERR_NVS_NOT_FOUND;
    size_t size = 0;
    error = storage->get_item_size(nvs::ItemType::BLOB, key, size);
    if (error == ESP_ERR_NVS_NOT_FOUND)
        return true;
    if (error != ESP_OK || !size || size > wheel_files::maxRecord)
        return false;
    out.resize(size);
    return storage->get_blob(key, out.data(), size) == ESP_OK;
}

// No selector means an external host can supply an unbanked RMT2 file.
inline int bank(const nlohmann::json& doc) {
    if (!doc.contains(selector))
        return -1;
    const auto& selected = doc.at(selector);
    if (!selected.is_number_integer() || (selected != 0 && selected != 1))
        throw std::runtime_error("Invalid remote bank");
    return selected.get<int>();
}
} // namespace wheel_record
