#include "credentials.h"
#include <cJSON.h>
#include <mbedtls/base64.h>
extern "C" { // The IDF 6.1 header omits the C++ linkage guard.
#include <mbedtls/constant_time.h>
}
#include <mbedtls/platform_util.h>
#include <psa/crypto.h>
#include <cstring>

namespace local_admin {
bool Credentials::load(const char* json) {
    *this = {};
    if (!json || std::strlen(json) > 512 || std::strstr(json, "\\u0000"))
        return false;
    auto* doc = cJSON_ParseWithOpts(json, nullptr, true);
    if (!doc)
        return false;
    auto field = [doc](const char* name) {
        return cJSON_GetStringValue(cJSON_GetObjectItemCaseSensitive(doc, name));
    };
    const char* name = field("wifi_ssid");
    const char* record = field("password_hash");
    if (cJSON_IsObject(doc) && cJSON_GetArraySize(doc) == 2 && name && *name && std::strlen(name) <= 32 &&
        record && parseHash(record))
        wifi = name;
    cJSON_Delete(doc);
    return !wifi.empty();
}

// Django PBKDF2-SHA256 encoding. Only the public ESP-EMU fixture uses a
// reduced work factor. A device cannot opt into it via its configuration.
bool Credentials::parseHash(std::string_view record) {
    constexpr std::string_view prefix = "pbkdf2_sha256$600000$";
#ifdef PUCK_OTA_DEMO
    constexpr std::string_view fixture = "pbkdf2_sha256$256$";
    if (record.starts_with(fixture)) {
        rounds = 256;
        record.remove_prefix(fixture.size());
    } else
#endif
    {
        if (!record.starts_with(prefix))
            return false;
        rounds = 600000;
        record.remove_prefix(prefix.size());
    }
    if (record.size() != 32 + 1 + 44 || record[32] != '$' || record.back() != '=')
        return false;
    salt = record.substr(0, 32);
    if (salt.find_first_not_of("0123456789abcdef") != std::string::npos)
        return false;
    record.remove_prefix(33);
    size_t bytes{};
    return mbedtls_base64_decode(digest.data(), digest.size(), &bytes,
                                 reinterpret_cast<const uint8_t*>(record.data()), record.size()) == 0 &&
           bytes == digest.size();
}

bool Credentials::verify(std::string_view password) const {
    if (wifi.empty() || password.empty() || password.size() > 128)
        return false;
    psa_key_derivation_operation_t op = PSA_KEY_DERIVATION_OPERATION_INIT;
    std::array<uint8_t, 32> output{};
    const bool ok =
        psa_key_derivation_setup(&op, PSA_ALG_PBKDF2_HMAC(PSA_ALG_SHA_256)) == PSA_SUCCESS &&
        psa_key_derivation_input_integer(&op, PSA_KEY_DERIVATION_INPUT_COST, rounds) == PSA_SUCCESS &&
        psa_key_derivation_input_bytes(&op, PSA_KEY_DERIVATION_INPUT_SALT,
                                       reinterpret_cast<const uint8_t*>(salt.data()),
                                       salt.size()) == PSA_SUCCESS &&
        psa_key_derivation_input_bytes(&op, PSA_KEY_DERIVATION_INPUT_PASSWORD,
                                       reinterpret_cast<const uint8_t*>(password.data()),
                                       password.size()) == PSA_SUCCESS &&
        psa_key_derivation_output_bytes(&op, output.data(), output.size()) == PSA_SUCCESS &&
        mbedtls_ct_memcmp(output.data(), digest.data(), digest.size()) == 0;
    psa_key_derivation_abort(&op);
    mbedtls_platform_zeroize(output.data(), output.size());
    return ok;
}
} // namespace local_admin
