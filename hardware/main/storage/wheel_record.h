#pragma once
#include <wheel_files.h>
#include <nvs_flash.h>
#include <nvs_handle.hpp>
#include <nlohmann/json.hpp>

namespace wheel_record {
inline constexpr char key[] = "wheel_v2";
inline constexpr char previous[] = "wheel_good";
// The bank and its digest are not part of the public 16 KiB budget.
inline constexpr size_t storageBytes = wheel_files::maxRecord + 128;
inline constexpr char space[] = "puck";
inline constexpr char selector[] = "_remote_bank";

inline bool readRecord(std::string& out, const char* name = key, bool* lost = nullptr) {
    if (lost)
        *lost = false;
    out.clear();
    if (nvs_flash_init() != ESP_OK)
        return false;
    esp_err_t error;
    auto storage = nvs::open_nvs_handle(space, NVS_READONLY, &error);
    if (!storage)
        return error == ESP_ERR_NVS_NOT_FOUND;
    size_t size = 0;
    error = storage->get_item_size(nvs::ItemType::BLOB, name, size);
    if (error == ESP_ERR_NVS_NOT_FOUND)
        return true;
    if (error != ESP_OK || !size || size > storageBytes)
        return false;
    out.resize(size);
    error = storage->get_blob(name, out.data(), size);
    if (error == ESP_OK)
        return true;
    out.clear();
    if (lost && error == ESP_ERR_NVS_NOT_FOUND) {
        // A CRC failure removes one chunk. Reading the blob again lets
        // ESP-IDF discard its dangling index. Only a confirmed missing
        // index is eligible for a new locally reviewed USB repair.
        std::string scratch(size, '\0');
        storage->get_blob(name, scratch.data(), size);
        *lost = storage->get_item_size(nvs::ItemType::BLOB, name, size) == ESP_ERR_NVS_NOT_FOUND;
    }
    return false;
}

// No selector means an external host can supply an unbanked RMT2 file.
inline int bank(const nlohmann::json& doc) {
    if (!doc.contains(selector))
        return -1;
    const auto& selected = doc.at(selector);
    if (!selected.is_array() || selected.size() != 2 || !selected[0].is_number_integer() ||
        (selected[0] != 0 && selected[0] != 1) || !selected[1].is_string() ||
        selected[1].get_ref<const std::string&>().size() != 64)
        throw std::runtime_error("Invalid remote bank");
    return selected[0].get<int>();
}
} // namespace wheel_record
