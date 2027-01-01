// Keep the SDK configuration macros, lwIP ABI and request fields in C.
#include "media_sdk.h"
#include <esp_https_server.h>
#include <esp_task.h>
#include <esp_timer.h>
#ifdef PUCK_NETWORK_TRIAL
#include <stdio.h>
#endif
#ifdef PUCK_BOARD_RELEASE
#include <esp_netif.h>
#endif
#include <lwip/sockets.h>
#include <string.h>

// HTTPS dispatches one request at a time, including parsing its headers.
// Keep the SDK's TLS ownership and pending/send hooks. A receive override
// can cover both the parser and httpd_req_recv without a second worker.
typedef struct {
    esp_tls_t* tls;
    int64_t deadline;
} ReadWindow;

// One slot per lwIP descriptor. Only its HTTPS task touches the slot,
// from the session creation callback through the close callback.
static ReadWindow readers[CONFIG_LWIP_MAX_SOCKETS];
enum { REQUEST_US = 4000000, BLOCK_US = 23000000, IDLE_US = 2000000 };

static ReadWindow* reader(int fd) {
    unsigned index = (unsigned)fd - LWIP_SOCKET_OFFSET;
    return index < CONFIG_LWIP_MAX_SOCKETS ? &readers[index] : NULL;
}

static void session(esp_https_server_user_cb_arg_t* event) {
    int fd;
    if (event->user_cb_state == HTTPD_SSL_USER_CB_SESS_ERROR ||
        esp_tls_get_conn_sockfd(event->tls, &fd) != ESP_OK)
        return;
    ReadWindow* window = reader(fd);
    if (window) {
        window->tls = event->user_cb_state == HTTPD_SSL_USER_CB_SESS_CREATE ? event->tls : NULL;
        window->deadline = 0;
    }
}

static int receive(httpd_handle_t server, int fd, char* buf, size_t len, int flags) {
    ReadWindow* window = reader(fd);
    if (!window || !window->tls)
        return HTTPD_SOCK_ERR_FAIL;
    int64_t now = esp_timer_get_time();
    if (!window->deadline)
        window->deadline = now + REQUEST_US;
    int64_t left = window->deadline - now;
    if (left < 1000)
        return HTTPD_SOCK_ERR_FAIL;
    // Never round down to a zero (infinite) socket timeout.
    if (left > IDLE_US)
        left = IDLE_US;
    struct timeval timeout = {.tv_sec = left / 1000000, .tv_usec = left % 1000000};
    if (setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &timeout, sizeof(timeout)))
        return HTTPD_SOCK_ERR_FAIL;
    int n = esp_tls_conn_read(window->tls, buf, len);
    return esp_timer_get_time() < window->deadline ? n : HTTPD_SOCK_ERR_FAIL;
}

static esp_err_t connected(httpd_handle_t server, int fd) {
    return httpd_sess_set_recv_override(server, fd, receive);
}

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
    ReadWindow* window = reader(fd);
    // Webmin authorizes a signed block before reading any of its body.
    // Preserve the longer transfer budget only after parsing the headers.
    if (window && window->deadline && req->method == HTTP_POST &&
        strcmp(req->uri, "/api/firmware-image") == 0)
        window->deadline += BLOCK_US - REQUEST_US;
#ifdef PUCK_NETWORK_TRIAL
    const int64_t start = esp_timer_get_time();
#endif
    esp_err_t result =
        media_web_handle(req->user_ctx, req, req->uri, req->method == HTTP_POST, req->content_len, ip, size);
#ifdef PUCK_NETWORK_TRIAL
    const int64_t duration = esp_timer_get_time() - start;
    if (duration >= 1000000)
        printf("Trial handler us %u\n", (unsigned)duration);
#endif
    if (window)
        window->deadline = 0;
    return result;
}

void* media_web_start(void* ctx, const uint8_t* cert, size_t cert_len, const uint8_t* key, size_t key_len,
                      uint16_t port, const char* interface_key) {
    const bool loopback = interface_key == NULL;
    httpd_ssl_config_t config = HTTPD_SSL_CONFIG_DEFAULT();
    config.servercert = cert;
    config.servercert_len = cert_len;
    config.prvtkey_pem = key;
    config.prvtkey_len = key_len;
    config.port_secure = port;
    config.httpd.stack_size = 49152;
    // TLS handshakes run before the handler. Share priority with the
    // room from accept through send so new viewers cannot starve touch.
    if (!loopback) {
        config.httpd.task_priority = ESP_TASK_MAIN_PRIO;
        // The handshake timer is checked between socket waits.
        config.tls_handshake_timeout_ms = 3000;
        config.httpd.open_fn = connected;
        config.user_cb = session;
        config.httpd.recv_wait_timeout = IDLE_US / 1000000;
    }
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
#ifdef PUCK_BOARD_RELEASE
    // The board has one listener. The room closes it before moving from
    // the station to setup. Keep IDF's ifreq alive through server stop.
    static struct ifreq iface;
    if (loopback)
        return NULL;
    esp_netif_t* netif = esp_netif_get_handle_from_ifkey(interface_key);
    if (!netif || !esp_netif_is_netif_up(netif) ||
        esp_netif_get_netif_impl_name(netif, iface.ifr_name) != ESP_OK || !iface.ifr_name[0])
        return NULL;
    config.httpd.if_name = &iface;
#else
    static struct ifreq iface = {.ifr_name = "lo0"};
    if (loopback)
        config.httpd.if_name = &iface;
#endif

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
