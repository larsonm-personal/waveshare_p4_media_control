// C access to opaque SDK structures, macros and synchronous mbedTLS callbacks.
#include <esp_transport_ssl.h>
#include <esp_transport_ws.h>
#include <lwip/sockets.h>
#include <mbedtls/asn1.h>
#include <mbedtls/pk.h>
#include <mbedtls/platform_util.h>
#include <mbedtls/ssl.h>
#include <mbedtls/x509_crt.h>
#include <psa/crypto.h>
#include <string.h>
#include "media_sdk.h"

static _Thread_local void* opening;
static int verify(void* owner, mbedtls_x509_crt* certificate, int depth, uint32_t* flags) {
    if (depth == 0 && !media_verify(owner, certificate->raw.p, certificate->raw.len))
        return MBEDTLS_ERR_X509_CERT_VERIFY_FAILED;
    *flags = 0;
    return 0;
}

static esp_err_t attach(void* config) {
    static mbedtls_x509_crt chain;
    mbedtls_ssl_conf_ca_chain(config, &chain, NULL);
    mbedtls_ssl_conf_verify(config, verify, opening);
    return ESP_OK;
}

// The certificate-bundle callback gets no user context. Keep its lookup
// scoped to this task's synchronous connect, including failed handshakes.
int32_t media_tls_connect(void* stream, void* socket, void* context, const char* host, int32_t port,
                          int32_t timeout) {
    void* previous = opening;
    opening = context;
    esp_transport_ssl_crt_bundle_attach(stream, attach);
    int result = esp_transport_connect(socket, host, port, timeout);
    opening = previous;
    return result;
}

// Deliver protocol control frames to the owner of this specific socket.
bool media_ws_config(void* socket, const char* path) {
    const esp_transport_ws_config_t config = {
        .ws_path = path,
        .propagate_control_frames = true,
    };
    return esp_transport_ws_set_config(socket, &config) == ESP_OK;
}

void media_nodelay(void* tls) {
    const int enabled = 1;
    setsockopt(esp_transport_get_socket(tls), IPPROTO_TCP, TCP_NODELAY, &enabled, sizeof(enabled));
}

bool media_hash(const uint8_t* bytes, size_t len, uint8_t* out) {
    size_t size = 0;
    return psa_hash_compute(PSA_ALG_SHA_256, bytes, len, out, 32, &size) == PSA_SUCCESS && size == 32;
}

// Export only the two public fields used by the standard pairing protocol.
size_t media_public(const uint8_t* bytes, size_t len, uint8_t* out, size_t capacity) {
    mbedtls_x509_crt crt;
    mbedtls_x509_crt_init(&crt);
    unsigned char der[PSA_KEY_EXPORT_RSA_PUBLIC_KEY_MAX_SIZE(4096)];
    size_t size = 0;
    const bool ok = !mbedtls_x509_crt_parse(&crt, bytes, len) &&
                    !mbedtls_pk_write_pubkey_psa(&crt.pk, der, sizeof(der), &size);
    mbedtls_x509_crt_free(&crt);
    if (!ok)
        return 0;
    unsigned char* next = der;
    const unsigned char* end = der + size;
    size_t count = 0, used = 0;
    if (mbedtls_asn1_get_tag(&next, end, &count, MBEDTLS_ASN1_CONSTRUCTED | MBEDTLS_ASN1_SEQUENCE) ||
        (size_t)(end - next) != count)
        return 0;
    for (int i = 0; i < 2; ++i) {
        if (mbedtls_asn1_get_tag(&next, end, &count, MBEDTLS_ASN1_INTEGER) || !count)
            return 0;
        const size_t pad = *next == 0;
        if (count - pad > capacity - used)
            return 0;
        memcpy(out + used, next + pad, count - pad);
        used += count - pad;
        next += count;
    }
    return next == end ? used : 0;
}

#if CONFIG_MBEDTLS_X509_CRT_WRITE_C
bool media_issue(const char* subject, bool rsa, uint8_t* cert, uint8_t* secret, size_t capacity) {
    unsigned char serial[16];
    if (psa_crypto_init() != PSA_SUCCESS || psa_generate_random(serial, sizeof(serial)) != PSA_SUCCESS)
        return false;
    psa_key_attributes_t attr = PSA_KEY_ATTRIBUTES_INIT;
    psa_set_key_type(&attr,
                     rsa ? PSA_KEY_TYPE_RSA_KEY_PAIR : PSA_KEY_TYPE_ECC_KEY_PAIR(PSA_ECC_FAMILY_SECP_R1));
    psa_set_key_bits(&attr, rsa ? 2048 : 256);
    psa_set_key_algorithm(&attr,
                          rsa ? PSA_ALG_RSA_PKCS1V15_SIGN(PSA_ALG_SHA_256) : PSA_ALG_ECDSA(PSA_ALG_SHA_256));
    psa_set_key_usage_flags(&attr, PSA_KEY_USAGE_EXPORT | PSA_KEY_USAGE_SIGN_HASH);
    psa_key_id_t handle = 0;
    if (psa_generate_key(&attr, &handle) != PSA_SUCCESS)
        return false;
    mbedtls_pk_context key;
    mbedtls_pk_init(&key);
    bool ok = mbedtls_pk_copy_from_psa(handle, &key) == 0;
    psa_destroy_key(handle);
    mbedtls_x509write_cert crt;
    mbedtls_x509write_crt_init(&crt);
    serial[0] = (serial[0] & 0x7f) | 1;
    mbedtls_x509write_crt_set_version(&crt, MBEDTLS_X509_CRT_VERSION_3);
    mbedtls_x509write_crt_set_md_alg(&crt, MBEDTLS_MD_SHA256);
    mbedtls_x509write_crt_set_subject_key(&crt, &key);
    mbedtls_x509write_crt_set_issuer_key(&crt, &key);
    ok = ok && !mbedtls_x509write_crt_set_issuer_name(&crt, subject) &&
         !mbedtls_x509write_crt_set_subject_name(&crt, subject) &&
         !mbedtls_x509write_crt_set_serial_raw(&crt, serial, sizeof(serial)) &&
         !mbedtls_x509write_crt_set_validity(&crt, "20260101000000", "20460101000000") &&
         !mbedtls_x509write_crt_set_basic_constraints(&crt, 0, -1) &&
         !mbedtls_x509write_crt_set_key_usage(&crt, MBEDTLS_X509_KU_DIGITAL_SIGNATURE) &&
         !mbedtls_x509write_crt_pem(&crt, cert, capacity) &&
         !mbedtls_pk_write_key_pem(&key, secret, capacity);
    mbedtls_x509write_crt_free(&crt);
    mbedtls_pk_free(&key);
    if (!ok)
        mbedtls_platform_zeroize(secret, capacity);
    return ok;
}
#endif
