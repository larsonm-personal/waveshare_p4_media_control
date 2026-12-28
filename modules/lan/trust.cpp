#include "trust.h"
#include <mbedtls/ssl.h>
#include <certificate.h>

namespace lan {
thread_local Certificate* Certificate::opening = nullptr;

esp_err_t Certificate::attach(void* config) {
    auto* ssl = static_cast<mbedtls_ssl_config*>(config);
    // A certificate pin is the trust anchor for this LAN device. mbedTLS
    // still requires a chain object before calling its verifier.
    static mbedtls_x509_crt chain{};
    mbedtls_ssl_conf_ca_chain(ssl, &chain, nullptr);
    mbedtls_ssl_conf_verify(
        ssl,
        [](void* context, mbedtls_x509_crt* cert, int depth, uint32_t* flags) {
            if (depth == 0) {
                auto& check = *static_cast<Certificate*>(context);
                check.observed = local_admin::fingerprint(*cert);
                if (check.observed.empty() || (!check.expected.empty() && check.expected != check.observed))
                    return MBEDTLS_ERR_X509_CERT_VERIFY_FAILED;
                if (check.expected.empty())
                    check.der.assign(reinterpret_cast<const char*>(cert->raw.p), cert->raw.len);
            }
            *flags = 0; // Trust the paired leaf, independent of the device's private CA.
            return 0;
        },
        opening);
    return ESP_OK;
}

bool Certificate::bind(esp_transport_handle_t tls, const std::string& pinned, bool learn) {
    if (!tls || (pinned.empty() && !learn))
        return false;
    expected = pinned;
    observed.clear();
    der.clear();
    opening = this;
    esp_transport_ssl_crt_bundle_attach(tls, attach);
    return true;
}
} // namespace lan
