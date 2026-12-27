#include "ota.hpp"
#include "usb_device.hpp"
#include "esp_https_server.h"
#include "esp_http_client.h"
#include "esp_netif.h"
#include "esp_event.h"
#include "lwip/sockets.h"
#include <cstdint>
#include <sys/time.h>

// The only network here is lwIP loopback in a disposable virtual chip.
// Certificates come from ESP-IDF's public HTTPS server example.
extern const unsigned char cert[] asm("_binary_servercert_pem_start");
extern const unsigned char certEnd[] asm("_binary_servercert_pem_end");
extern const unsigned char key[] asm("_binary_prvtkey_pem_start");
extern const unsigned char keyEnd[] asm("_binary_prvtkey_pem_end");
extern const unsigned char ca[] asm("_binary_cacert_pem_start");
static char tx[4096];
static uint8_t rx[4096];

struct Trial {
    espp::Ota& engine;
    size_t expected;
};

static esp_err_t receive(httpd_req_t* request) {
    auto& test = *static_cast<Trial*>(request->user_ctx);
    // This is a fixture stamp, not a public listener or login scheme.
    char stamp[12]{};
    if (httpd_req_get_hdr_value_str(request, "X-Loopback", stamp, sizeof stamp) != ESP_OK ||
        strcmp(stamp, "probe") || request->content_len != test.expected)
        return httpd_resp_send_err(request, HTTPD_403_FORBIDDEN, "outside test");
    auto& engine = test.engine;
    std::error_code ec;
    if (!engine.begin(test.expected, ec))
        return ESP_FAIL;
    while (engine.bytes_written() < test.expected) {
        const size_t want = std::min(test.expected - engine.bytes_written(), sizeof rx);
        const int n = httpd_req_recv(request, reinterpret_cast<char*>(rx), want);
        if (n <= 0) {
            engine.abort(ec);
            return ESP_FAIL;
        }
        if (!engine.write({rx, static_cast<size_t>(n)}, ec))
            return ESP_FAIL;
    }
    if (engine.bytes_written() != test.expected || !engine.finish(ec))
        return ESP_FAIL;
    return httpd_resp_sendstr(request, "selected");
}

static int post(size_t len, bool approved) {
    esp_http_client_config_t config{};
    config.url = "https://127.0.0.1:8443/probe";
    config.common_name = "localhost";
    config.cert_pem = reinterpret_cast<const char*>(ca);
    config.method = HTTP_METHOD_POST;
    config.timeout_ms = 20000;
    auto client = esp_http_client_init(&config);
    if (!client)
        return -1;
    esp_http_client_set_header(client, "Content-Type", "application/octet-stream");
    if (approved)
        esp_http_client_set_header(client, "X-Loopback", "probe");
    ESP_ERROR_CHECK(esp_http_client_open(client, len));
    auto* app = esp_ota_get_running_partition();
    for (size_t offset = 0; offset < len;) {
        const size_t n = std::min(len - offset, sizeof tx);
        ESP_ERROR_CHECK(esp_partition_read(app, offset, tx, n));
        int sent = esp_http_client_write(client, tx, n);
        if (sent <= 0) {
            esp_http_client_cleanup(client);
            return -2;
        }
        offset += sent;
    }
    esp_http_client_fetch_headers(client);
    int status = esp_http_client_get_status_code(client);
    esp_http_client_read_response(client, tx, sizeof tx);
    esp_http_client_cleanup(client);
    return status;
}

bool checkUpload(espp::Ota& engine, size_t len) {
    // Compile and link the vendor interface. Never start a USB peripheral here.
    espp::UsbDevice::Config usb;
    usb.vendor = espp::UsbDevice::VendorFunction{};
    espp::UsbDevice device(usb);

    ESP_ERROR_CHECK(esp_netif_init());
    ESP_ERROR_CHECK(esp_event_loop_create_default());
    const timeval now{1790000000, 0}; // Within the SDK example certificate validity dates.
    settimeofday(&now, nullptr);
    // IDF 6.1 omits the deprecated use_secure_element field from this C initializer.
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Wmissing-field-initializers"
    httpd_ssl_config_t config = HTTPD_SSL_CONFIG_DEFAULT();
#pragma GCC diagnostic pop
    config.servercert = cert;
    config.servercert_len =
        reinterpret_cast<std::uintptr_t>(certEnd) - reinterpret_cast<std::uintptr_t>(cert);
    config.prvtkey_pem = key;
    config.prvtkey_len = reinterpret_cast<std::uintptr_t>(keyEnd) - reinterpret_cast<std::uintptr_t>(key);
    config.port_secure = 8443;
    config.httpd.stack_size = 16384;
    struct ifreq local{};
    strcpy(local.ifr_name, "lo0");
    config.httpd.if_name = &local;
    httpd_handle_t server{};
    ESP_ERROR_CHECK(httpd_ssl_start(&server, &config));
    Trial test{engine, len};
    httpd_uri_t route{};
    route.uri = "/probe";
    route.method = HTTP_POST;
    route.handler = receive;
    route.user_ctx = &test;
    ESP_ERROR_CHECK(httpd_register_uri_handler(server, &route));
    int status = post(0, false);
    printf("PROBE closed returned %d\n", status);
    bool rejected = status == 403 && !engine.session_active();
    rejected = rejected && post(32, true) == 403 && !engine.session_active();
    if (!rejected) {
        httpd_ssl_stop(server);
        return false;
    }
    printf("PROBE wrong length refused\n");
    status = post(len, true);
    printf("PROBE TLS upload %u returned %d\n", unsigned(len), status);
    ESP_ERROR_CHECK(httpd_ssl_stop(server));
    return status == 200;
}
