#pragma once
// Only the API used by the real wheel record reader and writer.
using esp_err_t = int;
constexpr int ESP_OK = 0, ESP_ERR_NVS_NOT_FOUND = 1, NVS_READONLY = 0, NVS_READWRITE = 1;
namespace nvs {
inline esp_err_t initResult = ESP_OK;
}
inline esp_err_t nvs_flash_init() {
    return nvs::initResult;
}
