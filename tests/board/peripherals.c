// ESP-EMU only. IDF default initializers, DMA memory and UART register access.
#include "media_sdk.h"
#include <driver/sdmmc_host.h>
#include <esp_attr.h>
#include <ff.h>
#include <hal/uart_ll.h>
#include <mbedtls/platform_util.h>
#include <sdmmc_cmd.h>
#include <string.h>

static sdmmc_card_t card;
static DMA_ATTR uint8_t buffer[4096];

int32_t media_sd_open(void) {
    sdmmc_host_t host = SDMMC_HOST_DEFAULT();
    host.slot = SDMMC_HOST_SLOT_0;
    sdmmc_slot_config_t slot = SDMMC_SLOT_CONFIG_DEFAULT();
    slot.width = 4;
    if (sdmmc_host_init() != ESP_OK)
        return -1;
    if (sdmmc_host_init_slot(host.slot, &slot) != ESP_OK || sdmmc_card_init(&host, &card) != ESP_OK) {
        sdmmc_host_deinit();
        return -2;
    }
    return 0;
}
bool media_sd_read(size_t sector, uint8_t* out, size_t size) {
    if (!size || size > sizeof(buffer))
        return false;
    if (sdmmc_read_sectors(&card, buffer, sector, (size + 511) / 512) != ESP_OK)
        return false;
    memcpy(out, buffer, size);
    return true;
}
void media_sd_close(void) {
    sdmmc_host_deinit();
    mbedtls_platform_zeroize(buffer, sizeof(buffer));
}
size_t media_bulk_read(uint8_t* out, size_t size) {
    uart_dev_t* port = UART_LL_GET_HW(0);
    size_t n = uart_ll_get_rxfifo_len(port);
    if (n > size)
        n = size;
    if (n)
        uart_ll_read_rxfifo(port, out, n);
    return n;
}
bool media_fill_file(const char* path, size_t size) {
    // With FF_USE_DYN_BUFFER, f_open reuses an existing sector buffer.
    FIL file = {0};
    if (f_open(&file, path, FA_CREATE_ALWAYS | FA_WRITE) != FR_OK)
        return false;
    FRESULT result = f_lseek(&file, size);
    return f_close(&file) == FR_OK && result == FR_OK;
}
