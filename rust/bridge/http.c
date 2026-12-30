// SDK structure layout and socket constants stay on the IDF side.
#include "media_sdk.h"
#include <esp_crt_bundle.h>
#include <esp_http_client.h>
#include <netinet/tcp.h>

void* media_http_init(const char* url, bool assistant, bool tls, const char* ca) {
    esp_http_client_config_t cfg = {
        .url = url,
        .timeout_ms = assistant ? 5000 : 2000,
        .disable_auto_redirect = true,
        .max_authorization_retries = -1,
        .buffer_size_tx = assistant ? 2048 : 0,
    };
    if (tls) {
        if (ca)
            cfg.cert_pem = ca;
        else
            cfg.crt_bundle_attach = esp_crt_bundle_attach;
#if defined(PUCK_OTA_DEMO)
        if (assistant && ca)
            cfg.common_name = "localhost";
#endif
    }
    return esp_http_client_init(&cfg);
}

bool media_http_method(void* client, bool post) {
    return esp_http_client_set_method(client, post ? HTTP_METHOD_POST : HTTP_METHOD_GET) == ESP_OK;
}

void media_http_nodelay(void* client) {
    const int enabled = 1;
    int fd = esp_http_client_get_socket(client);
    if (fd >= 0)
        setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &enabled, sizeof(enabled));
}
