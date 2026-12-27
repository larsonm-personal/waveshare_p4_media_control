#pragma once
#include "../sample.h"
#include <esp_event.h>
#include <esp_http_server.h>
#include <esp_netif.h>
#include <cstring>

// Every fixture starts with only the three read routes.
namespace sample {
constexpr uint16_t port = 8080;

inline bool matches(httpd_req_t* request, const denon::Query& query) {
    if (std::strcmp(query.path, request->uri))
        return false;
    std::string body(request->content_len, '\0');
    for (size_t at = 0; at < body.size();) {
        const int n = httpd_req_recv(request, body.data() + at, body.size() - at);
        if (n <= 0)
            return false;
        at += n;
    }
    return body == (query.body ? query.body : "");
}

inline httpd_handle_t startServer(esp_err_t (*handler)(httpd_req_t*)) {
    using namespace denon;
    ESP_ERROR_CHECK(esp_netif_init());
    ESP_ERROR_CHECK(esp_event_loop_create_default());
    httpd_config_t config = HTTPD_DEFAULT_CONFIG();
    config.server_port = port;
    httpd_handle_t server = nullptr;
    ESP_ERROR_CHECK(httpd_start(&server, &config));
    for (const auto* query : {&identity, &mainZone, &diagnostics}) {
        httpd_uri_t route{};
        route.uri = query->path;
        route.method = query->body ? HTTP_POST : HTTP_GET;
        route.handler = handler;
        ESP_ERROR_CHECK(httpd_register_uri_handler(server, &route));
    }
    return server;
}
} // namespace sample
