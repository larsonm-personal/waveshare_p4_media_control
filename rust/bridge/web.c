// Keep the SDK configuration macros, lwIP ABI and request fields in C.
#include "media_sdk.h"
#include <esp_https_server.h>
#include <esp_task.h>
#include <lwip/sockets.h>
#include <string.h>

static esp_err_t serve(httpd_req_t* req) {
    const int fd = httpd_req_to_sockfd(req);
#ifndef PUCK_OTA_DEMO
    // Real viewers need low latency over Wi-Fi. The simulated TLS
    // browser shares lwIP with the server. Let it coalesce the small
    // header writes to avoid filling the loopback mailbox.
    const int yes = 1;
    setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &yes, sizeof(yes));
#endif
    struct sockaddr_storage address;
    socklen_t size = sizeof(address);
    const void* ip;
    if (getpeername(fd, (struct sockaddr*)&address, &size))
        return ESP_FAIL;
    if (address.ss_family == AF_INET) {
        ip = &((struct sockaddr_in*)&address)->sin_addr;
        size = 4;
    } else if (address.ss_family == AF_INET6) {
        ip = &((struct sockaddr_in6*)&address)->sin6_addr;
        size = 16;
    } else
        return ESP_FAIL;
    return media_web_handle(req->user_ctx, req, req->uri, req->method == HTTP_POST, req->content_len, ip,
                            size);
}

void* media_web_start(void* ctx, const uint8_t* cert, size_t cert_len, const uint8_t* key, size_t key_len,
                      uint16_t port, bool loopback) {
    httpd_ssl_config_t config = HTTPD_SSL_CONFIG_DEFAULT();
    config.servercert = cert;
    config.servercert_len = cert_len;
    config.prvtkey_pem = key;
    config.prvtkey_len = key_len;
    config.port_secure = port;
    config.httpd.stack_size = 49152;
    // TLS handshakes run before the handler. Share priority with the
    // room from accept through send so new viewers cannot starve touch.
    if (!loopback)
        config.httpd.task_priority = ESP_TASK_MAIN_PRIO;
    config.httpd.max_open_sockets = loopback ? 2 : 6;
    config.httpd.max_resp_headers = 12;
#ifdef PUCK_OTA_DEMO
    if (port == 8444) {
        config.httpd.ctrl_port = 32770;
        config.httpd.max_req_hdr_len = 2048;
    }
#endif
    config.httpd.uri_match_fn = httpd_uri_match_wildcard;
    config.httpd.lru_purge_enable = true;
    static struct ifreq iface = {.ifr_name = "lo0"};
    if (loopback)
        config.httpd.if_name = &iface;

    httpd_handle_t server = NULL;
    if (httpd_ssl_start(&server, &config) != ESP_OK)
        return NULL;
    httpd_uri_t route = {.uri = "/*", .method = HTTP_GET, .handler = serve, .user_ctx = ctx};
    if (httpd_register_uri_handler(server, &route) == ESP_OK) {
        route.method = HTTP_POST;
        if (httpd_register_uri_handler(server, &route) == ESP_OK)
            return server;
    }
    ESP_ERROR_CHECK(httpd_ssl_stop(server));
    return NULL;
}
