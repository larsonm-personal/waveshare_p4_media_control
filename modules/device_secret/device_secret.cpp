#include "device_secret.h"
#include <vector>
#include <sdkconfig.h>
#include <esp_random.h>
#include <mbedtls/base64.h>
#include <mbedtls/platform_util.h>
#include <nvs_handle.hpp>
#include <psa/crypto.h>

namespace device_secret {
namespace {
constexpr size_t nonceSize = 12, tagSize = 16;
constexpr auto algorithm = PSA_ALG_GCM;

// Keep the key outside the JSON and the USB volume. The simulator's NVS
// lives in inspectable virtual flash. A device needs protected NVS.
class Key {
public:
    psa_key_id_t id{};
    ~Key() {
        if (id)
            psa_destroy_key(id);
    }
    bool open(const char* keySpace, bool create) {
#if !defined(PUCK_OTA_DEMO) && !defined(PUCK_EMULATOR) && !defined(CONFIG_NVS_ENCRYPTION)
        return false;
#endif
        if (psa_crypto_init() != PSA_SUCCESS)
            return false;
        auto storage = nvs::open_nvs_handle(keySpace, create ? NVS_READWRITE : NVS_READONLY);
        if (!storage)
            return false;
        uint8_t bytes[32]{};
        size_t length{};
        auto err = storage->get_item_size(nvs::ItemType::BLOB, "aes_v1", length);
        if (err == ESP_ERR_NVS_NOT_FOUND && create) {
            esp_fill_random(bytes, sizeof(bytes));
            err = storage->set_blob("aes_v1", bytes, sizeof(bytes));
            if (err == ESP_OK)
                err = storage->commit();
        } else if (err == ESP_OK && length == sizeof(bytes)) {
            err = storage->get_blob("aes_v1", bytes, sizeof(bytes));
        } else
            return false;

        psa_key_attributes_t attrs = PSA_KEY_ATTRIBUTES_INIT;
        psa_set_key_type(&attrs, PSA_KEY_TYPE_AES);
        psa_set_key_bits(&attrs, 256);
        psa_set_key_algorithm(&attrs, algorithm);
        psa_set_key_usage_flags(&attrs, PSA_KEY_USAGE_ENCRYPT | PSA_KEY_USAGE_DECRYPT);
        const bool ok = err == ESP_OK && psa_import_key(&attrs, bytes, sizeof(bytes), &id) == PSA_SUCCESS;
        mbedtls_platform_zeroize(bytes, sizeof(bytes));
        return ok;
    }
};

const uint8_t* bytes(std::string_view s) {
    return reinterpret_cast<const uint8_t*>(s.data());
}
} // namespace

bool seal(const char* keySpace, std::string_view context, std::string_view secret, std::string& result) {
    Key key;
    if (secret.empty() || !key.open(keySpace, true))
        return false;
    std::vector<uint8_t> packet(nonceSize + secret.size() + tagSize);
    esp_fill_random(packet.data(), nonceSize);
    size_t written{};
    if (psa_aead_encrypt(key.id, algorithm, packet.data(), nonceSize, bytes(context), context.size(),
                         bytes(secret), secret.size(), packet.data() + nonceSize, packet.size() - nonceSize,
                         &written) != PSA_SUCCESS)
        return false;
    std::vector<uint8_t> encoded(4 * ((packet.size() + 2) / 3) + 1);
    size_t length{};
    if (mbedtls_base64_encode(encoded.data(), encoded.size(), &length, packet.data(), nonceSize + written))
        return false;
    result = prefix;
    result.append(reinterpret_cast<const char*>(encoded.data()), length);
    return true;
}

bool unseal(const char* keySpace, std::string_view context, std::string_view record, std::span<char> output) {
    if (!record.starts_with(prefix) || output.empty())
        return false;
    record.remove_prefix(prefix.size());
    std::vector<uint8_t> packet(nonceSize + output.size() - 1 + tagSize);
    size_t length{};
    if (mbedtls_base64_decode(packet.data(), packet.size(), &length, bytes(record), record.size()) ||
        length <= nonceSize + tagSize)
        return false;
    Key key;
    if (!key.open(keySpace, false))
        return false;
    size_t written{};
    if (psa_aead_decrypt(key.id, algorithm, packet.data(), nonceSize, bytes(context), context.size(),
                         packet.data() + nonceSize, length - nonceSize,
                         reinterpret_cast<uint8_t*>(output.data()), output.size() - 1,
                         &written) != PSA_SUCCESS) {
        mbedtls_platform_zeroize(output.data(), output.size());
        return false;
    }
    output[written] = 0;
    return true;
}
} // namespace device_secret
