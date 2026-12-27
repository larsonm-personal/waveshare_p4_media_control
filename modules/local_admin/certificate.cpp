#include "certificate.h"
#include <psa/crypto.h>

namespace local_admin {
std::string fingerprint(const mbedtls_x509_crt& leaf) {
    uint8_t digest[32];
    size_t size{};
    if (!leaf.raw.len ||
        psa_hash_compute(PSA_ALG_SHA_256, leaf.raw.p, leaf.raw.len, digest, sizeof(digest), &size) !=
            PSA_SUCCESS ||
        size != sizeof(digest))
        return {};
    constexpr char hex[] = "0123456789ABCDEF";
    std::string result;
    result.reserve(64);
    for (auto byte : digest) {
        result += hex[byte >> 4];
        result += hex[byte & 15];
    }
    return result;
}

std::string fingerprint(std::span<const uint8_t> certificate) {
    // Parse the exact PEM chain or DER buffer supplied to esp_https_server.
    // The first entry is the server leaf. Never hash PEM wrapping or the CA.
    mbedtls_x509_crt chain;
    mbedtls_x509_crt_init(&chain);
    std::string result;
    if (mbedtls_x509_crt_parse(&chain, certificate.data(), certificate.size()) == 0)
        result = fingerprint(chain);
    mbedtls_x509_crt_free(&chain);
    return result;
}
} // namespace local_admin
