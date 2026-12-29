#pragma once
#include "nvs_flash.h"
#include <string>
#include <map>
#include <memory>
#include <cstring>
namespace nvs {
enum class ItemType { BLOB };
enum class Fault { none, open, stage, backup, activate, readback, replaceSource, badChunk, missingChunk };
inline Fault fault{};
inline std::map<std::string, std::string> stored;
inline size_t writes{};
inline bool rejectRead{};
struct Handle {
    std::string name, bytes;
    bool erase{};
    static esp_err_t get_item_size(ItemType, const char* key, size_t& count) {
        if (!stored.contains(key))
            return ESP_ERR_NVS_NOT_FOUND;
        count = stored.at(key).size();
        return ESP_OK;
    }
    static esp_err_t get_blob(const char* key, void* dest, size_t size) {
        if (fault == Fault::badChunk) {
            fault = Fault::missingChunk;
            return ESP_ERR_NVS_NOT_FOUND;
        }
        if (fault == Fault::missingChunk) {
            stored.erase(key);
            fault = Fault::none;
            return -1;
        }
        if (rejectRead) {
            rejectRead = false;
            return -1;
        }
        if (!stored.contains(key) || size != stored.at(key).size())
            return -1;
        std::memcpy(dest, stored.at(key).data(), size);
        return ESP_OK;
    }
    esp_err_t set_blob(const char* key, const void* data, size_t n) {
        name = key;
        bytes.assign(static_cast<const char*>(data), n);
        return ESP_OK;
    }
    esp_err_t erase_item(const char* key) {
        name = key;
        erase = true;
        return ESP_OK;
    }
    esp_err_t commit();
};
inline std::unique_ptr<Handle> open_nvs_handle(const char*, int, esp_err_t* status = nullptr) {
    if (fault == Fault::open) {
        if (status)
            *status = -1;
        return {};
    }
    if (status)
        *status = ESP_OK;
    return std::make_unique<Handle>();
}
} // namespace nvs
