// The signed simulator runs the same HTTPS client against a second server on lo0.
// Neither a URL nor a token in a browser request can select a real HA instance.
#include "ha_fixture.h"
#include <cstdint>
#include <atomic>
#include <nlohmann/json.hpp>
#include "peripherals/network.h"
#include <esp_https_server.h>
#include <cstring>

namespace ota_trial::lan {
namespace {
extern const unsigned char cert[] asm("_binary_servercert_pem_start");
extern const unsigned char certEnd[] asm("_binary_servercert_pem_end");
extern const unsigned char key[] asm("_binary_prvtkey_pem_start");
extern const unsigned char keyEnd[] asm("_binary_prvtkey_pem_end");
extern const char ca[] asm("_binary_cacert_pem_start");

using Json = nlohmann::json;
constexpr const char* ids[] = {"switch.rack_left", "switch.rack_right", "switch.reading_lamp",
                               "light.ceiling"};
// One bit per physical test outlet. These outlive a reboot and a role remap.
std::atomic<unsigned> mask{1};
std::atomic<bool> drop{false}, delayNext{false}, revoked{false}, denyLighting{false};
httpd_handle_t server{};

Json state(unsigned slot) {
    return {{"entity_id", ids[slot]},
            {"state", mask.load() & (1u << slot) ? "on" : "off"},
            {"attributes",
             {{"friendly_name", slot == 3   ? "Ceiling"
                                : slot == 2 ? "Reading lamp"
                                            : "Media rack"}}}};
}

esp_err_t serve(httpd_req_t* req) {
    char header[256]{};
    httpd_resp_set_type(req, "application/json");
    if (revoked || httpd_req_get_hdr_value_str(req, "Authorization", header, sizeof(header)) != ESP_OK ||
        std::strcmp(header, "Bearer "
                            "offline-ha-test-only."
                            "0123456789abcdefghij0123456789abcdefghij0123456789abcdefghij0123456789abcdefghij"
                            "0123456789abcdefghij")) {
        std::puts("OTA test HA authorization refused");
        httpd_resp_set_status(req, "401 Unauthorized");
        return httpd_resp_sendstr(req, "{}");
    }
    // Only the HTTPS server task touches this one stale report.
    static Json delayed;
    const std::string_view uri(req->uri);
    if (req->method == HTTP_GET) {
        if (uri == "/api/states") {
            std::puts("OTA test HA discovery");
            Json list = Json::array();
            for (unsigned i = 0; i < std::size(ids); ++i)
                list.push_back(state(i));
            list.push_back(
                {{"entity_id", "switch.cabinet"}, {"state", "unavailable"}, {"attributes", Json::object()}});
            list.push_back({{"entity_id", "scene.movie_lights"},
                            {"state", "unknown"},
                            {"attributes", {{"friendly_name", "Movie lights"}}}});
            list.push_back({{"entity_id", "scene.cleaning"}, {"state", "unavailable"}});
            return httpd_resp_sendstr(req, list.dump().c_str());
        }
        for (unsigned i = 0; i < std::size(ids); ++i) {
            if (uri != std::string("/api/states/") + ids[i])
                continue;
            if (!delayed.is_null() && delayed.at("entity_id") == ids[i]) {
                const auto previous = delayed.dump();
                delayed = nullptr;
                std::puts("OTA test returned previous switch state");
                return httpd_resp_sendstr(req, previous.c_str());
            }
            return httpd_resp_sendstr(req, state(i).dump().c_str());
        }
    } else {
        char body[160];
        if (!req->content_len || req->content_len > sizeof(body))
            return ESP_FAIL;
        size_t used = 0;
        while (used < req->content_len) {
            int n = httpd_req_recv(req, body + used, req->content_len - used);
            if (n <= 0)
                return ESP_FAIL;
            used += n;
        }
        auto request = Json::parse(body, body + used, nullptr, false);
        if (uri == "/api/services/scene/turn_on" && request == Json{{"entity_id", "scene.movie_lights"}}) {
            if (denyLighting.exchange(false)) {
                std::puts("OTA test lighting authorization refused");
                httpd_resp_set_status(req, "403 Forbidden");
                return httpd_resp_sendstr(req, "{}");
            }
            // The simulated preset turns off the ceiling light. It never controls a rack outlet.
            mask.fetch_and(~(1u << 3));
            std::puts("OTA test lighting activated");
            if (drop.exchange(false))
                return ESP_FAIL;
            return httpd_resp_sendstr(req, "[]");
        }
        for (unsigned i = 0; i < std::size(ids); ++i) {
            if (request != Json{{"entity_id", ids[i]}})
                continue;
            const std::string prefix = i == 3 ? "/api/services/light/" : "/api/services/switch/";
            const bool on = uri == prefix + "turn_on";
            if (!on && uri != prefix + "turn_off")
                return httpd_resp_send_404(req);
            if (delayNext.exchange(false))
                delayed = state(i);
            if (on)
                mask.fetch_or(1u << i);
            else
                mask.fetch_and(~(1u << i));
            std::printf("OTA test-outlet %u %s\n", i + 1, on ? "on" : "off");
            if (drop.exchange(false))
                return ESP_FAIL; // Act, then close without an acknowledgement.
            return httpd_resp_sendstr(req, "[]");
        }
    }
    return httpd_resp_send_404(req);
}
} // namespace

namespace ha_fixture {
const char* certificate() {
    return ca;
}
void loseReply() {
    drop = true;
}
void delayState() {
    delayNext = true;
}
void revoke() {
    revoked = true;
}
void rejectLighting() {
    denyLighting = true;
}
unsigned states() {
    return mask;
}
void restore(unsigned saved) {
    mask = saved;
}

bool start(bool enableActions) {
    if (server)
        return true;
    if (!prepareLoopback())
        return false;
    static struct ifreq iface{};
    std::strcpy(iface.ifr_name, "lo0");
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Wmissing-field-initializers"
    httpd_ssl_config_t config = HTTPD_SSL_CONFIG_DEFAULT();
#pragma GCC diagnostic pop
    config.port_secure = 8444;
    config.servercert = cert;
    config.servercert_len =
        reinterpret_cast<std::uintptr_t>(certEnd) - reinterpret_cast<std::uintptr_t>(cert);
    config.prvtkey_pem = key;
    config.prvtkey_len = reinterpret_cast<std::uintptr_t>(keyEnd) - reinterpret_cast<std::uintptr_t>(key);
    config.httpd.ctrl_port = 32770;
    config.httpd.if_name = &iface;
    config.httpd.max_open_sockets = 2;
    config.httpd.max_req_hdr_len = 2048; // A 1024-byte token plus the rest of the HTTP headers.
    config.httpd.stack_size = 12288;
    config.httpd.uri_match_fn = httpd_uri_match_wildcard;
    if (httpd_ssl_start(&server, &config) != ESP_OK)
        return false;
    httpd_uri_t route{};
    route.uri = "/api/*";
    route.handler = serve;
    for (auto method : {HTTP_GET, HTTP_POST}) {
        if (method == HTTP_POST && !enableActions)
            break;
        route.method = method;
        if (httpd_register_uri_handler(server, &route) != ESP_OK) {
            httpd_ssl_stop(server);
            server = nullptr;
            return false;
        }
    }
    return true;
}

static const char* beginLookup(std::string_view address) {
    if (address != origin)
        return "Use the simulated server.";
    if (server || !start(false))
        return "Test server unavailable.";
    return nullptr;
}

ReadOnlyServer::ReadOnlyServer(std::string_view address) : error(beginLookup(address)) {}
ReadOnlyServer::~ReadOnlyServer() {
    if (!error) {
        httpd_ssl_stop(server);
        server = nullptr;
    }
}
} // namespace ha_fixture

ha_enrollment::Discovery testLookup(const std::string& address, const char* token) {
    ha_fixture::ReadOnlyServer peer(address);
    if (peer.error)
        return {peer.error, {}};
    return ha_enrollment::discover(address, token, ca);
}
} // namespace ota_trial::lan
