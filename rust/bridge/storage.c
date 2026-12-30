// PSA key attributes and SDK feature macros do not have a stable Rust layout.
#include "media_sdk.h"
#include <nvs.h>
#include <psa/crypto.h>
#include <sdkconfig.h>

_Static_assert(ESP_ERR_NVS_NOT_FOUND == 0x1102 && NVS_READONLY == 0 && NVS_READWRITE == 1,
               "NVS constants changed");
_Static_assert(sizeof(nvs_handle_t) == sizeof(uint32_t), "NVS handle changed");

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
