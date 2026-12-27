#pragma once
#include <mbedtls/x509_crt.h>
#include <cstdint>
#include <span>
#include <string>

namespace local_admin {
// SHA-256 of the leaf certificate, as shown by a browser. Empty on failure.
std::string fingerprint(const mbedtls_x509_crt& leaf);
std::string fingerprint(std::span<const uint8_t> certificate);
} // namespace local_admin
