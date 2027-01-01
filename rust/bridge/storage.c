// PSA key attributes and SDK feature macros do not have a stable Rust layout.
#include "media_sdk.h"
#include <sdkconfig.h>
#include <nvs.h>
#include <nvs_flash.h>
#if defined(CONFIG_NVS_ENCRYPTION)
#include <esp_efuse.h>
#include <mbedtls/platform_util.h>
#include <nvs_sec_provider.h>
#if !defined(PUCK_BOARD_RELEASE) || !defined(CONFIG_NVS_SEC_KEY_PROTECT_USING_HMAC)
#error "Encrypted settings require the provisioned P4 board profile"
#endif
#endif
#include <psa/crypto.h>

_Static_assert(ESP_ERR_NVS_NOT_FOUND == 0x1102 && NVS_READONLY == 0 && NVS_READWRITE == 1,
               "NVS constants changed");
_Static_assert(sizeof(nvs_handle_t) == sizeof(uint32_t), "NVS handle changed");

// The IDF convenience initializer may generate and burn a missing HMAC
// key. Production builds only use a pre-provisioned, protected key and
// the read-only derivation path. A failed read never enters key generation.
int32_t media_storage_init(void) {
#ifdef CONFIG_NVS_ENCRYPTION
    const int slot = CONFIG_NVS_SEC_HMAC_EFUSE_KEY_ID;
    const esp_efuse_block_t block = (esp_efuse_block_t)(EFUSE_BLK_KEY0 + slot);
    if (slot < 0 || block >= EFUSE_BLK_KEY_MAX ||
        esp_efuse_get_key_purpose(block) != ESP_EFUSE_KEY_PURPOSE_HMAC_UP ||
        !esp_efuse_get_key_dis_read(block) || !esp_efuse_get_key_dis_write(block) ||
        !esp_efuse_get_keypurpose_dis_write(block))
        return ESP_ERR_INVALID_STATE;
    nvs_sec_scheme_t* scheme = nvs_flash_get_default_security_scheme();
    if (!scheme || scheme->scheme_id != NVS_SEC_SCHEME_HMAC || !scheme->scheme_data)
        return ESP_ERR_INVALID_STATE;
    const nvs_sec_config_hmac_t* source = scheme->scheme_data;
    if ((int)source->hmac_key_id != slot)
        return ESP_ERR_INVALID_STATE;
    nvs_sec_cfg_t cfg = {0};
    esp_err_t status = nvs_flash_read_security_cfg_v2(scheme, &cfg);
    if (status == ESP_OK)
        status = nvs_flash_secure_init(&cfg);
    mbedtls_platform_zeroize(&cfg, sizeof(cfg));
    return status;
#else
    return nvs_flash_init();
#endif
}

bool media_storage_protected(void) {
#if defined(PUCK_OTA_DEMO) || defined(PUCK_EMULATOR) || defined(CONFIG_NVS_ENCRYPTION)
    return true;
#else
    return false;
#endif
}

size_t media_aead(bool encrypt, const uint8_t* key, const uint8_t* nonce, const uint8_t* context,
                  size_t context_len, const uint8_t* input, size_t input_len, uint8_t* output,
                  size_t capacity) {
    if (psa_crypto_init() != PSA_SUCCESS)
        return 0;
    psa_key_attributes_t attr = PSA_KEY_ATTRIBUTES_INIT;
    psa_set_key_type(&attr, PSA_KEY_TYPE_AES);
    psa_set_key_bits(&attr, 256);
    psa_set_key_algorithm(&attr, PSA_ALG_GCM);
    psa_set_key_usage_flags(&attr, encrypt ? PSA_KEY_USAGE_ENCRYPT : PSA_KEY_USAGE_DECRYPT);
    psa_key_id_t handle = 0;
    psa_status_t status = psa_import_key(&attr, key, 32, &handle);
    psa_reset_key_attributes(&attr);
    if (status != PSA_SUCCESS)
        return 0;
    size_t written = 0;
    status = encrypt ? psa_aead_encrypt(handle, PSA_ALG_GCM, nonce, 12, context, context_len, input,
                                        input_len, output, capacity, &written)
                     : psa_aead_decrypt(handle, PSA_ALG_GCM, nonce, 12, context, context_len, input,
                                        input_len, output, capacity, &written);
    psa_destroy_key(handle);
    return status == PSA_SUCCESS ? written : 0;
}
#include <esp_partition.h>

void* media_data_partition(const char* label, size_t* limits) {
    const esp_partition_t* p =
        esp_partition_find_first(ESP_PARTITION_TYPE_DATA, ESP_PARTITION_SUBTYPE_ANY, label);
    if (p) {
        limits[0] = p->size;
        limits[1] = p->erase_size;
    }
    return (void*)p;
}
