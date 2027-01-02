// Fixed image descriptors are inspected by the factory signing tool too.
#include "media_sdk.h"
#include "release_info.h"
#define PUCK_TEXT_IMPL(VALUE) #VALUE
#define PUCK_TEXT(VALUE) PUCK_TEXT_IMPL(VALUE)
#include <esp_chip_info.h>
#include <esp_app_format.h>
#include <esp_ota_ops.h>
#include <esp_app_desc.h>
#include <string.h>
#include <stdlib.h>
#include <psa/crypto.h>

#if !CONFIG_SECURE_SIGNED_ON_UPDATE || !CONFIG_BOOTLOADER_APP_ROLLBACK_ENABLE
#error "Signed verification and automatic rollback are required"
#endif
_Static_assert(sizeof(esp_image_header_t) == 24 && sizeof(esp_image_segment_header_t) == 8 &&
                   offsetof(esp_image_header_t, chip_id) == 12 &&
                   offsetof(esp_image_header_t, min_chip_rev_full) == 15 &&
                   offsetof(esp_image_header_t, max_chip_rev_full) == 17 &&
                   offsetof(esp_image_segment_header_t, data_len) == 4,
               "ESP-IDF image prefix changed");
_Static_assert(sizeof(esp_app_desc_t) == 256 && offsetof(esp_app_desc_t, version) == 16 &&
                   offsetof(esp_app_desc_t, project_name) == 48 && offsetof(esp_app_desc_t, idf_ver) == 112 &&
                   offsetof(esp_app_desc_t, app_elf_sha256) == 144 && ESP_APP_DESC_MAGIC_WORD == 0xabcd5432,
               "ESP-IDF application descriptor changed");
_Static_assert(sizeof(esp_ota_handle_t) == 4, "ESP-IDF OTA handle changed");

typedef struct {
    uint32_t magic;
    uint16_t format, size, layout, first, last, reserved;
    char board[32], profile[16], channel[12], built[24], summary[60];
} release_t;
_Static_assert(sizeof(release_t) == 160, "Firmware release record changed");

__attribute__((section(".rodata_custom_desc"), used, aligned(4))) static const release_t release = {
    0x314b4350,
    1,
    sizeof(release_t),
    3,
    1,
    1,
    0,
    "Waveshare P4 Knob 1.75",
#ifdef PUCK_BOARD_RELEASE
#ifdef CONFIG_NVS_SEC_KEY_PROTECT_USING_HMAC
    "board-hmac-" PUCK_TEXT(CONFIG_NVS_SEC_HMAC_EFUSE_KEY_ID),
#else
    "board",
#endif
    "Stable",
#elif defined(PUCK_LIVE_UPDATE_TRIAL)
    "live-trial",
    "Test",
#elif defined(PUCK_OTA_DEMO)
    "ota-simulator",
    "Test",
#else
#error "Choose a signed profile for the OTA adapter"
#endif
    PUCK_BUILD_UTC,
    PUCK_BUILD_NOTE};

void media_ota_current(uint8_t* data) {
    memcpy(data + 32, esp_app_get_description(), sizeof(esp_app_desc_t));
    memcpy(data + 288, &release, sizeof(release));
}
uint16_t media_ota_chip(uint16_t* revision) {
    esp_chip_info_t chip;
    esp_chip_info(&chip);
    *revision = chip.revision;
    return CONFIG_IDF_FIRMWARE_CHIP_ID;
}
bool media_ota_slot(char* label) {
    const esp_partition_t* p = esp_ota_get_running_partition();
    if (!p)
        return false;
    memcpy(label, p->label, 16);
    label[16] = 0;
    return true;
}
bool media_ota_pending(void) {
    esp_ota_img_states_t state;
    const esp_partition_t* p = esp_ota_get_running_partition();
    return p && esp_ota_get_state_partition(p, &state) == ESP_OK && state == ESP_OTA_IMG_PENDING_VERIFY;
}
void* media_ota_target(size_t* size) {
    const esp_partition_t* p = esp_ota_get_next_update_partition(NULL);
    *size = p ? p->size : 0;
    return (void*)p;
}

void* media_sha_begin(void) {
    psa_hash_operation_t* ctx = malloc(sizeof(*ctx));
    if (ctx) {
        *ctx = psa_hash_operation_init();
        if (psa_crypto_init() == PSA_SUCCESS && psa_hash_setup(ctx, PSA_ALG_SHA_256) == PSA_SUCCESS)
            return ctx;
        media_sha_drop(ctx);
    }
    return NULL;
}
bool media_sha_write(void* ctx, const uint8_t* data, size_t size) {
    return psa_hash_update(ctx, data, size) == PSA_SUCCESS;
}
bool media_sha_finish(void* ctx, uint8_t* out) {
    size_t n = 0;
    return psa_hash_finish(ctx, out, 32, &n) == PSA_SUCCESS && n == 32;
}
bool media_sha_snapshot(void* ctx, uint8_t* out) {
    psa_hash_operation_t copy = psa_hash_operation_init();
    bool ok = psa_hash_clone(ctx, &copy) == PSA_SUCCESS && media_sha_finish(&copy, out);
    psa_hash_abort(&copy);
    return ok;
}
void media_sha_drop(void* ctx) {
    psa_hash_abort(ctx);
    free(ctx);
}
