#include "android_tv.h"
#include <proto.h>
#include <mbedtls/asn1.h>
#include <mbedtls/x509_crt.h>
#include <psa/crypto.h>
#include <array>
#include <charconv>

namespace android_tv {
using namespace lan::proto;
namespace {
// The TV's code authenticates these exact public key fields. Ask mbedTLS
// for the standard PKCS#1 public encoding and omit the DER sign padding.
bool appendPublic(std::string& proof, const std::string& certificate, bool pem) {
    mbedtls_x509_crt crt;
    mbedtls_x509_crt_init(&crt);
    std::array<unsigned char, PSA_KEY_EXPORT_RSA_PUBLIC_KEY_MAX_SIZE(4096)> der{};
    size_t size = 0;
    const bool ok = !mbedtls_x509_crt_parse(&crt, reinterpret_cast<const unsigned char*>(certificate.c_str()),
                                            certificate.size() + pem) &&
                    !mbedtls_pk_write_pubkey_psa(&crt.pk, der.data(), der.size(), &size);
    mbedtls_x509_crt_free(&crt);
    if (!ok)
        return false;
    auto* next = der.data();
    const auto* end = next + size;
    size_t count = 0;
    if (mbedtls_asn1_get_tag(&next, end, &count, MBEDTLS_ASN1_CONSTRUCTED | MBEDTLS_ASN1_SEQUENCE) ||
        size_t(end - next) != count)
        return false;
    for (int i = 0; i < 2; ++i) {
        if (mbedtls_asn1_get_tag(&next, end, &count, MBEDTLS_ASN1_INTEGER) || !count)
            return false;
        const size_t pad = *next == 0;
        proof.append(reinterpret_cast<const char*>(next + pad), count - pad);
        next += count;
    }
    return next == end;
}
} // namespace

bool Pairing::request(unsigned type, std::string_view body, unsigned expected) {
    constexpr int ok = 200;
    if (!send(number(1, 2) + number(2, ok) + bytes(type, body)))
        return false;
    std::string answer;
    if (read(answer, 5500) != lan::Read::message)
        return false;
    const Message message(answer);
    return message.value(2) == ok && message.find(expected).has_value();
}

bool Pairing::start(const std::string& host, const std::string& client,
                    const std::function<bool()>& cancelled) {
    tls.close();
    pending.clear();
    if (cancelled())
        return false;
    connection.peer = {host, {}, true};
    const auto encoding = number(1, 3) + number(2, 6); // six hex digits
    return connection.identity.generate(client, lan::Identity::Type::rsa2048) && !cancelled() &&
           tls.open(connection.peer, 6467, &connection.identity) &&
           request(10, bytes(1, "atvremote") + bytes(2, client), 11) &&
           request(20, bytes(1, encoding) + number(3, 1), 20) &&
           request(30, bytes(1, encoding) + number(2, 1), 31);
}

std::optional<Connection> Pairing::finish(std::string_view code) {
    if (!tls.connected() || code.size() != 6)
        return {};
    unsigned value = 0;
    const auto end = code.data() + code.size();
    const auto parsed = std::from_chars(code.data(), end, value, 16);
    if (parsed.ptr != end || parsed.ec != std::errc{})
        return {};
    std::string input;
    if (!appendPublic(input, connection.identity.certificate, true) ||
        !appendPublic(input, tls.peerDer(), false))
        return {};
    input += char(value >> 8);
    input += char(value);
    uint8_t proof[32];
    size_t size{};
    if (psa_hash_compute(PSA_ALG_SHA_256, reinterpret_cast<const uint8_t*>(input.data()), input.size(), proof,
                         sizeof(proof), &size) != PSA_SUCCESS ||
        size != sizeof(proof) || proof[0] != (value >> 16) ||
        !request(40, bytes(1, {reinterpret_cast<const char*>(proof), size}), 41))
        return {};
    tls.close();
    return std::move(connection);
}
} // namespace android_tv
