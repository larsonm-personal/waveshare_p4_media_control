// ESP-EMU has no physical noise source. Give the virtual chip a fresh
// OS seed on every boot, including restarts that reuse the same flash.
// mbedTLS uses the same IDF fill hook for TLS, NVS wrapping and sessions.
#include "entropy.h"
#include <psa/crypto.h>
#include <cstdio>
#include <mbedtls/private/hmac_drbg.h>
#include <algorithm>
#include <cstdlib>

namespace {
mbedtls_hmac_drbg_context source;
bool seeded = false;
} // namespace

bool virtualEntropy(std::string_view seed) {
    if (seed.size() != 48 || psa_crypto_init() != PSA_SUCCESS)
        return false;
    mbedtls_hmac_drbg_init(&source);
    const int error =
        mbedtls_hmac_drbg_seed_buf(&source, mbedtls_md_info_from_type(MBEDTLS_MD_SHA256),
                                   reinterpret_cast<const unsigned char*>(seed.data()), seed.size());
    if (error)
        std::printf("Virtual random source failed (%d)\n", error);
    seeded = !error;
    return seeded;
}

extern "C" void __real_esp_fill_random(void* destination, size_t length);
extern "C" void __wrap_esp_fill_random(void* destination, size_t length) {
    // Leave early IDF startup alone. No application credentials exist yet.
    if (!seeded)
        return __real_esp_fill_random(destination, length);
    auto* bytes = static_cast<unsigned char*>(destination);
    while (length) {
        const auto count = std::min<size_t>(length, 256);
        if (mbedtls_hmac_drbg_random(&source, bytes, count) != 0)
            std::abort();
        length -= count;
        bytes += count;
    }
}
