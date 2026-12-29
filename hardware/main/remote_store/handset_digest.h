#pragma once
#include <psa/crypto.h>
#include <stdexcept>
#include <string>
#include <string_view>

namespace remote_store {
inline std::string checksum(std::string_view data) {
    uint8_t digest[32];
    size_t size{};
    if (psa_crypto_init() != PSA_SUCCESS ||
        psa_hash_compute(PSA_ALG_SHA_256, reinterpret_cast<const uint8_t*>(data.data()), data.size(), digest,
                         sizeof(digest), &size) != PSA_SUCCESS ||
        size != sizeof(digest))
        throw std::runtime_error("Cannot check drawing");
    constexpr char hex[] = "0123456789abcdef";
    std::string actual;
    actual.reserve(64);
    for (const auto byte : digest) {
        actual += hex[byte >> 4];
        actual += hex[byte & 15];
    }
    return actual;
}
} // namespace remote_store
