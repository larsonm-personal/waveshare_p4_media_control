#include "credentials.h"
extern "C" {
#include <mbedtls/constant_time.h>
}
#include <mbedtls/platform_util.h>
#include <psa/crypto.h>

namespace local_admin {
namespace {
constexpr std::string_view alphabet = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
static_assert(alphabet.size() == 32);
bool checkValue(std::string_view text, std::array<uint8_t, 32>& digest) {
    if (text.size() > 48)
        return false;
    Credentials::Random bytes{};
    size_t used = 0;
    // Let the user type each group as shown or omit the separators.
    for (char c : text) {
        if (c == ' ' || c == '-')
            continue;
        if (c >= 'a' && c <= 'z')
            c -= 'a' - 'A';
        if (used == bytes.size() || alphabet.find(c) == std::string_view::npos)
            return false;
        bytes[used++] = c;
    }
    size_t size{};
    const bool ok = used == bytes.size() && psa_crypto_init() == PSA_SUCCESS &&
                    psa_hash_compute(PSA_ALG_SHA_256, bytes.data(), bytes.size(), digest.data(),
                                     digest.size(), &size) == PSA_SUCCESS &&
                    size == digest.size();
    mbedtls_platform_zeroize(bytes.data(), bytes.size());
    return ok;
}
} // namespace
std::string Credentials::generate(const Random& bytes) {
    std::string result;
    for (auto n : bytes) {
        if (result.size() % 6 == 5)
            result += '-';
        result += alphabet[n & 31];
    }
    return result;
}
bool Credentials::set(std::string_view network, std::string_view generated) {
    wifi.clear();
    if (network.empty() || network.size() > 32 || !checkValue(generated, digest))
        return false;
    wifi = network;
    return true;
}
bool Credentials::verify(std::string_view password) const {
    std::array<uint8_t, 32> check{};
    return !wifi.empty() && checkValue(password, check) &&
           mbedtls_ct_memcmp(check.data(), digest.data(), digest.size()) == 0;
}
} // namespace local_admin
