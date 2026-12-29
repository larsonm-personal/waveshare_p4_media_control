#include "ha_https.h"
#include <esp_crt_bundle.h>
#include <mbedtls/platform_util.h>
#include <netinet/tcp.h>

namespace ha_enrollment::https {
void Connection::close() {
    if (client)
        esp_http_client_cleanup(client);
    client = nullptr;
}

bool Connection::open(const std::string& path) {
#ifdef PUCK_OTA_DEMO
    // The fixture checks the advertised origin before allowing any request.
    // Route its test service to the P4's own TLS peer, including after reboot.
    const auto url = "https://127.0.0.1:8444" + path;
#else
    const auto url = origin + path;
#endif
    if (client)
        return esp_http_client_set_url(client, url.c_str()) == ESP_OK;
    esp_http_client_config_t config{};
    config.url = url.c_str();
    config.timeout_ms = 5000;
    config.disable_auto_redirect = true;
    config.buffer_size_tx = 2048;
#ifdef PUCK_OTA_DEMO
    config.common_name = "localhost"; // SDK test certificate on loopback
#endif
    if (url.starts_with("https://")) {
        if (ca)
            config.cert_pem = ca;
        else
            config.crt_bundle_attach = esp_crt_bundle_attach;
    }
    client = esp_http_client_init(&config);
    return client;
}

Response Connection::request(const std::string& path, const char* token, size_t limit,
                             const std::string& payload) {
    if (!open(path)) {
        close();
        return {};
    }
    esp_http_client_set_method(client, payload.empty() ? HTTP_METHOD_GET : HTTP_METHOD_POST);
    std::string bearer = "Bearer ";
    bearer += token;
    bool ready = esp_http_client_set_header(client, "Authorization", bearer.c_str()) == ESP_OK;
    mbedtls_platform_zeroize(bearer.data(), bearer.size());
    if (ready && !payload.empty())
        ready = esp_http_client_set_header(client, "Content-Type", "application/json") == ESP_OK;
    // The streaming API sends exactly one request, including on a redirect.
    if (ready)
        ready = esp_http_client_open(client, payload.size()) == ESP_OK;
    if (ready && !payload.empty()) {
        // IDF streams the header and the short service body separately. A
        // delayed ACK must not hold up a key press. Keep the same connection
        // and send the body only once, even if the socket option is unavailable.
        const int enabled = 1;
        const auto socket = esp_http_client_get_socket(client);
        if (socket >= 0)
            (void)setsockopt(socket, IPPROTO_TCP, TCP_NODELAY, &enabled, sizeof(enabled));
        ready = esp_http_client_write(client, payload.data(), payload.size()) == int(payload.size());
    }
    Response result;
    if (ready && esp_http_client_fetch_headers(client) >= 0) {
        result.status = esp_http_client_get_status_code(client);
        if (result.status == 200) {
            char chunk[1024];
            while (result.body.size() <= limit) {
                const int n = esp_http_client_read(client, chunk, sizeof(chunk));
                if (n <= 0)
                    break;
                result.body.append(chunk, n);
            }
            if (result.body.size() > limit || !esp_http_client_is_complete_data_received(client))
                result.status = 0;
        }
    }
    esp_http_client_delete_header(client, "Authorization");
    if (!payload.empty())
        esp_http_client_delete_header(client, "Content-Type");
    // Only a complete response from the same server can carry the next
    // observation. The scene worker decides whether to repeat a command.
    if (result.status != 200 || !esp_http_client_is_persistent_connection(client))
        close();
    return result;
}
} // namespace ha_enrollment::https
