#pragma once
#include <mbedtls/x509_crt.h>
#include <psa/crypto.h>
#include <string>

namespace lan {
// Uppercase SHA-256 of the leaf's DER bytes. Empty on failure.
inline std::string leafFingerprint(const mbedtls_x509_crt& leaf) {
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
} // namespace lan
