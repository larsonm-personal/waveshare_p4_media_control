// ESP-IDF configuration structures for the loopback TLS peer in ESP-EMU.
#include "media_sdk.h"
#include <esp_event.h>
#include <esp_http_client.h>
#include <esp_netif.h>
#include <esp_tls.h>
#include <mbedtls/ssl.h>
#include <string.h>
#include <sys/time.h>

extern const unsigned char _binary_cacert_pem_start[];

bool media_test_network(void) {
    if (esp_netif_init() != ESP_OK || esp_event_loop_create_default() != ESP_OK)
        return false;
    // The SDK test certificates are valid at this fixed time.
    const struct timeval date = {1790000000, 0};
    return settimeofday(&date, NULL) == 0;
}
static esp_err_t capture(esp_http_client_event_t* event) {
    if (event->event_id == HTTP_EVENT_ON_HEADER)
        media_sim_header(event->user_data, event->header_key, event->header_value);
    if (event->event_id == HTTP_EVENT_ON_DATA && event->data_len > 0)
        media_sim_body(event->user_data, event->data, (size_t)event->data_len);
    return ESP_OK;
}
void* media_sim_client(const char* url, void* ctx) {
    esp_http_client_config_t config = {.url = url,
                                       .common_name = "localhost",
                                       .cert_pem = (const char*)_binary_cacert_pem_start,
                                       .timeout_ms = 8000,
                                       .user_data = ctx,
                                       .event_handler = capture,
                                       .disable_auto_redirect = true,
                                       .max_authorization_retries = -1};
    return esp_http_client_init(&config);
}

size_t media_peer_leaf(uint8_t* out, size_t n) {
    esp_tls_cfg_t config = {.cacert_buf = _binary_cacert_pem_start,
                            .cacert_bytes = strlen((const char*)_binary_cacert_pem_start) + 1,
                            .common_name = "localhost",
                            .timeout_ms = 8000};
    esp_tls_t* tls = esp_tls_init();
    if (!tls)
        return 0;
    size_t size = 0;
    if (esp_tls_conn_http_new_sync("https://127.0.0.1:8443", &config, tls) == 1) {
        mbedtls_ssl_context* ssl = esp_tls_get_ssl_context(tls);
        const mbedtls_x509_crt* leaf = mbedtls_ssl_get_peer_cert(ssl);
        if (leaf && leaf->raw.len <= n) {
            size = leaf->raw.len;
            memcpy(out, leaf->raw.p, size);
        }
    }
    esp_tls_conn_destroy(tls);
    return size;
}
