#include "host.h"
#include <driver/sdmmc_host.h>
#include <mbedtls/platform_util.h>
#include <sdmmc_cmd.h>
#include <esp_attr.h>
#include <algorithm>
#include <cstdio>
#include <string_view>

namespace ota_trial {
File pc;
namespace {
sdmmc_card_t card;
DMA_ATTR uint8_t chunk[4096];
} // namespace

bool File::fail(const char* text) {
    problem = text;
    return false;
}

bool openHost(File& requestFile) {
    sdmmc_host_t host = SDMMC_HOST_DEFAULT();
    host.slot = SDMMC_HOST_SLOT_0;
    sdmmc_slot_config_t slot = SDMMC_SLOT_CONFIG_DEFAULT();
    slot.width = 4;
    if (sdmmc_host_init() != ESP_OK) {
        requestFile.problem = "SD host unavailable";
        return false;
    }
    if (sdmmc_host_init_slot(host.slot, &slot) != ESP_OK || sdmmc_card_init(&host, &card) != ESP_OK) {
        sdmmc_host_deinit();
        requestFile.problem = "No virtual host file";
        return false;
    }
    return true;
}

firmware::Bytes readHost(size_t offset, size_t length) {
    if (offset % 512 || offset >= length)
        return {};
    const auto n = std::min(length - offset, sizeof(chunk));
    if (sdmmc_read_sectors(&card, chunk, offset / 512, (n + 511) / 512) != ESP_OK)
        return {};
    return {chunk, n};
}

void closeHost() {
    sdmmc_host_deinit();
    mbedtls_platform_zeroize(chunk, sizeof(chunk));
}

} // namespace ota_trial
