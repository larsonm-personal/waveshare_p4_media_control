#include "identity.h"
#include <mbedtls/pk.h>
#include <mbedtls/x509_crt.h>
#include <mbedtls/platform_util.h>
#include <psa/crypto.h>
#include <array>

namespace lan {
namespace {
struct Issuer {
    mbedtls_pk_context key;
    mbedtls_x509write_cert crt;
    Issuer() {
        mbedtls_pk_init(&key);
        mbedtls_x509write_crt_init(&crt);
    }
    ~Issuer() {
        mbedtls_x509write_crt_free(&crt);
        mbedtls_pk_free(&key);
    }
    bool createKey(Identity::Type type) {
        psa_key_attributes_t attributes = PSA_KEY_ATTRIBUTES_INIT;
        if (type == Identity::Type::rsa2048) {
            // Android TV's pairing protocol requires an RSA certificate.
            psa_set_key_type(&attributes, PSA_KEY_TYPE_RSA_KEY_PAIR);
            psa_set_key_bits(&attributes, 2048);
            psa_set_key_algorithm(&attributes, PSA_ALG_RSA_PKCS1V15_SIGN(PSA_ALG_SHA_256));
        } else {
            psa_set_key_type(&attributes, PSA_KEY_TYPE_ECC_KEY_PAIR(PSA_ECC_FAMILY_SECP_R1));
            psa_set_key_bits(&attributes, 256);
            psa_set_key_algorithm(&attributes, PSA_ALG_ECDSA(PSA_ALG_SHA_256));
        }
        psa_set_key_usage_flags(&attributes, PSA_KEY_USAGE_EXPORT | PSA_KEY_USAGE_SIGN_HASH);
        psa_key_id_t handle{};
        if (psa_generate_key(&attributes, &handle) != PSA_SUCCESS)
            return false;
        const bool ok = mbedtls_pk_copy_from_psa(handle, &key) == 0;
        psa_destroy_key(handle);
        return ok;
    }
    bool issue(const std::string& name, Identity::Type type) {
        unsigned char serial[16];
        if (psa_generate_random(serial, sizeof(serial)) != PSA_SUCCESS || !createKey(type))
            return false;
        serial[0] = (serial[0] & 0x7f) | 1;
        mbedtls_x509write_crt_set_version(&crt, MBEDTLS_X509_CRT_VERSION_3);
        mbedtls_x509write_crt_set_md_alg(&crt, MBEDTLS_MD_SHA256);
        mbedtls_x509write_crt_set_subject_key(&crt, &key);
        mbedtls_x509write_crt_set_issuer_key(&crt, &key);
        const auto subject = "CN=" + name;
        return !mbedtls_x509write_crt_set_issuer_name(&crt, subject.c_str()) &&
               !mbedtls_x509write_crt_set_subject_name(&crt, subject.c_str()) &&
               !mbedtls_x509write_crt_set_serial_raw(&crt, serial, sizeof(serial)) &&
               !mbedtls_x509write_crt_set_validity(&crt, "20260101000000", "20460101000000") &&
               !mbedtls_x509write_crt_set_basic_constraints(&crt, 0, -1) &&
               !mbedtls_x509write_crt_set_key_usage(&crt, MBEDTLS_X509_KU_DIGITAL_SIGNATURE);
    }
};
} // namespace
bool Identity::generate(const std::string& name, Type type) {
    Issuer signer;
    std::array<unsigned char, 2048> bytes{};
    if (psa_crypto_init() != PSA_SUCCESS || !signer.issue(name, type) ||
        mbedtls_x509write_crt_pem(&signer.crt, bytes.data(), bytes.size()))
        return false;
    certificate = reinterpret_cast<const char*>(bytes.data());
    const bool written = !mbedtls_pk_write_key_pem(&signer.key, bytes.data(), bytes.size());
    if (written)
        key = reinterpret_cast<const char*>(bytes.data());
    mbedtls_platform_zeroize(bytes.data(), bytes.size());
    return written;
}
} // namespace lan
