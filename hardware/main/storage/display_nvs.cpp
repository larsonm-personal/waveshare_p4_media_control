#include "display_nvs.h"
#include <nvs_flash.h>
#include <nvs_handle.hpp>

namespace trial {
namespace {
constexpr char space[] = "puck";
constexpr char key[] = "display_v1";
// One NVS value keeps the choices together across interrupted writes.
// Two 16-bit timers in the JSON units, then four flags. Theme stays in firmware.
constexpr uint64_t elapsed = 1, ring = 2, audio = 4, video = 8;
} // namespace

bool DisplayNvs::load(puck::Settings& settings) {
    // Never erase a shared partition to recover from an initialization error.
    if (nvs_flash_init() != ESP_OK)
        return false;
    esp_err_t error;
    auto storage = nvs::open_nvs_handle(space, NVS_READONLY, &error);
    if (!storage)
        return error == ESP_ERR_NVS_NOT_FOUND;
    uint64_t value = 0;
    error = storage->get_item(key, value);
    if (error != ESP_OK)
        return error == ESP_ERR_NVS_NOT_FOUND;

    const auto seconds = value & 0xffff;
    const auto minutes = (value >> 16) & 0xffff;
    const auto flags = value >> 32;
    if (!seconds || seconds > 3600 || !minutes || minutes > 1440 || seconds > minutes * 60 || flags > 15)
        return false;
    settings.darkAfter = seconds * 1000;
    settings.sleepAfter = minutes * 60000;
    settings.elapsed = flags & elapsed;
    settings.volumeRing = flags & ring;
    settings.showAudio = flags & audio;
    settings.showVideo = flags & video;
    return true;
}

bool DisplayNvs::save(const puck::Settings& settings) {
    auto storage = nvs::open_nvs_handle(space, NVS_READWRITE);
    const auto flags = (settings.elapsed ? elapsed : 0) | (settings.volumeRing ? ring : 0) |
                       (settings.showAudio ? audio : 0) | (settings.showVideo ? video : 0);
    const uint64_t value =
        (settings.darkAfter / 1000) | ((settings.sleepAfter / 60000) << 16) | (flags << 32);
    return storage && storage->set_item(key, value) == ESP_OK && storage->commit() == ESP_OK;
}

bool DisplayNvs::clear() {
    auto storage = nvs::open_nvs_handle(space, NVS_READWRITE);
    if (!storage)
        return false;
    const auto error = storage->erase_item(key);
    return error == ESP_ERR_NVS_NOT_FOUND || (error == ESP_OK && storage->commit() == ESP_OK);
}
} // namespace trial
