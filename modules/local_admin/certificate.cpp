#include "certificate.h"
#include "../lan/leaf.h"

namespace local_admin {
std::string fingerprint(const mbedtls_x509_crt& leaf) {
    return lan::leafFingerprint(leaf);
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
