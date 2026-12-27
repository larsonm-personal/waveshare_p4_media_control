#include "portal.h"
#include "certificate.h"
#include "web_page.h"
#include <iterator>
#include <algorithm>
#include <esp_random.h>
#include <esp_timer.h>
#include <lwip/sockets.h>
#include <mbedtls/platform_util.h>
#include <cstdio>
#include <cstring>

namespace local_admin {
namespace {
// The same allowlist registers each editable section and dispatches its requests.
constexpr struct {
    const char* name;
    const char* path;
    const char* preview;
} sections[] = {{"display", "/api/display", "/api/preview/display"},
                {"pages", "/api/pages", "/api/preview/pages"},
                {"scenes", "/api/scenes", "/api/preview/scenes"},
                {"room", "/api/room", "/api/preview/room"},
                {"ha", "/api/ha", "/api/preview/ha"}};

constexpr struct {
    const char* name;
    const char* path;
} queries[] = {{"ha-search", "/api/ha-search"}, {"ha-check", "/api/ha-check"}};

uint64_t monotonic() {
    return esp_timer_get_time() / 1000;
}

std::string header(httpd_req_t* req, const char* name) {
    char value[96]{};
    return httpd_req_get_hdr_value_str(req, name, value, sizeof(value)) == ESP_OK ? value : "";
}

esp_err_t reply(httpd_req_t* req, const char* status, const std::string& body = "{}") {
    httpd_resp_set_status(req, status);
    httpd_resp_set_type(req, "application/json");
    httpd_resp_set_hdr(req, "Cache-Control", "no-store");
    return httpd_resp_send(req, body.data(), body.size());
}

std::string ticket() {
    uint8_t bytes[16];
    esp_fill_random(bytes, sizeof(bytes));
    constexpr char hex[] = "0123456789abcdef";
    std::string result;
    for (auto b : bytes) {
        result += hex[b >> 4];
        result += hex[b & 15];
    }
    return result;
}

} // namespace

uint64_t Portal::now() const {
#ifdef PUCK_OTA_DEMO
    return monotonic() + skipped;
#else
    return monotonic();
#endif
}

unsigned Portal::remaining() const {
    return window.remaining(now());
}
unsigned Portal::retryAfter() const {
    return limit.retryAfter(monotonic());
}
bool Portal::connected() const {
    return initial == station();
}

#ifdef PUCK_OTA_DEMO
void Portal::lastSeconds() {
    const auto left = remaining();
    if (left > 5)
        skipped += (left - 5) * 1000;
}
#endif

bool Portal::trusted(httpd_req_t* req) const {
    if (!connected())
        return false;
    sockaddr_storage address{};
    socklen_t len = sizeof(address);
    if (getpeername(httpd_req_to_sockfd(req), reinterpret_cast<sockaddr*>(&address), &len))
        return false;
    std::span<const uint8_t> peer;
    if (address.ss_family == AF_INET) {
        const auto* ip = &reinterpret_cast<const sockaddr_in*>(&address)->sin_addr;
        peer = {reinterpret_cast<const uint8_t*>(ip), 4};
    } else if (address.ss_family == AF_INET6) {
        const auto* ip = &reinterpret_cast<const sockaddr_in6*>(&address)->sin6_addr;
        peer = {reinterpret_cast<const uint8_t*>(ip), 16};
    } else
        return false;
#ifdef PUCK_OTA_DEMO
    return Subnet{{127, 0, 0, 1}, 32}.allows(peer) && testPeer(subnet);
#else
    return subnet.allows(peer);
#endif
}

esp_err_t Portal::login(httpd_req_t* req) {
    if (!window.canSignIn(now()))
        return reply(req, "409 Conflict");
    if (!req->content_len || req->content_len > 128)
        return reply(req, "400 Bad Request");
    auto delay = [this, req](const char* status) {
        const auto seconds = std::to_string(retryAfter());
        httpd_resp_set_hdr(req, "Retry-After", seconds.c_str());
        return reply(req, status);
    };
    // IDF serializes these handlers. Reject even a correct password while
    // cooling down. Reading the monotonic clock is independent of TLS time.
    if (retryAfter())
        return delay("429 Too Many Requests");
    std::string supplied(req->content_len, '\0');
    for (size_t offset = 0; offset < supplied.size();) {
        const auto n = httpd_req_recv(req, supplied.data() + offset, supplied.size() - offset);
        if (n <= 0) {
            mbedtls_platform_zeroize(supplied.data(), supplied.size());
            return ESP_FAIL;
        }
        offset += n;
    }
    const bool verified = settings.verify(supplied);
    mbedtls_platform_zeroize(supplied.data(), supplied.size());
    limit.record(monotonic(), verified);
    if (!verified)
        return delay("401 Unauthorized");
    const auto session = ticket(), grant = ticket();
    if (!connected() || !window.signIn(now(), session, grant))
        return reply(req, "403 Forbidden");
    return reply(req, "200 OK", "{\"session\":\"" + session + "\",\"grant\":\"" + grant + "\"}");
}

esp_err_t Portal::edit(httpd_req_t* req, const std::string& session, std::string_view section, bool preview) {
    if (req->method == HTTP_GET)
        return reply(req, "200 OK", editor->read(user, section));

    const auto grant = header(req, "X-Puck-Upload");
    if (!window.permits(now(), session, grant))
        return reply(req, "403 Forbidden");
    // The page editor submits a group of linked files in one draft.
    const size_t bodyLimit = section == "pages" ? 16384 : 8192;
    if (header(req, "Content-Type") != "application/json" || !req->content_len ||
        req->content_len > bodyLimit)
        return reply(req, "400 Bad Request");

    std::string body(req->content_len, '\0');
    for (size_t offset = 0; offset < body.size();) {
        const auto n = httpd_req_recv(req, body.data() + offset, body.size() - offset);
        if (n <= 0) {
            mbedtls_platform_zeroize(body.data(), body.size());
            return ESP_FAIL;
        }
        offset += n;
    }
    // No edits take effect here. A refusal or a no-op leaves the grant available.
    std::string proposal;
    const bool valid = editor->validate(user, section, body, preview, proposal);
    if (!body.empty())
        mbedtls_platform_zeroize(body.data(), body.size());
    if (!connected() || !window.permits(now(), session, grant))
        return reply(req, "403 Forbidden");
    if (!valid)
        return reply(req, "422 Unprocessable Content");
    if (preview) {
        // Private discovery returns filtered JSON. It never enters the public wheel renderer.
        if (section == "ha")
            return reply(req, "200 OK", proposal);
        // Room checks validate the plan without simulating a restart or running a scene.
        if (section == "room")
            return reply(req, "200 OK");
        const auto previewBody =
            proposal.empty() ? editor->read(user, "dial") : editor->preview(user, proposal);
        if (!connected() || !window.permits(now(), session, grant))
            return reply(req, "403 Forbidden");
        return reply(req, "200 OK", previewBody);
    }
    if (proposal.empty())
        return reply(req, "200 OK");
    if (!window.claim(now(), session, grant))
        return reply(req, "403 Forbidden");
    editor->pendingSection = section;
    editor->pending = std::move(proposal);
    return reply(req, "202 Accepted");
}

void Portal::publish(std::string commands, bool control, bool invalidate) {
    std::lock_guard lock(frameLock);
    // Playback clock ticks change the picture without invalidating a pending drag.
    if (commands == frame && !(control && invalidate))
        return;
    frame = std::move(commands);
    ++revision;
    if (!control)
        inputVersion = 0;
    else if (invalidate)
        inputVersion = revision;
}

std::string Portal::inputTag() {
    std::lock_guard lock(frameLock);
    return inputVersion ? std::to_string(inputVersion) : "";
}

esp_err_t Portal::live(httpd_req_t* req) {
    if (req->method == HTTP_POST) {
        const auto version = header(req, "X-Puck-Input");
        if (!input || version.empty() || req->content_len)
            return reply(req, "400 Bad Request");
        std::string nextTag;
        switch (input(user, version, header(req, "X-Puck-Gesture"), nextTag)) {
        case 204:
            if (!nextTag.empty())
                httpd_resp_set_hdr(req, "X-Puck-Input", nextTag.c_str());
            return reply(req, "204 No Content", "");
        case 409:
            return reply(req, "409 Conflict");
        case 400:
            return reply(req, "400 Bad Request");
        default:
            return reply(req, "403 Forbidden");
        }
    }
    // Copy one coherent frame, then release the UI before writing to the network.
    const auto previous = header(req, "If-None-Match");
    std::string tag, body, version;
    {
        std::lock_guard lock(frameLock);
        if (revision) {
            tag = "\"" + std::to_string(revision) + "\"";
            if (previous != tag)
                body = frame;
            if (inputVersion)
                version = std::to_string(inputVersion);
        }
    }
    if (tag.empty())
        return reply(req, "204 No Content", "");
    if (!version.empty())
        httpd_resp_set_hdr(req, "X-Puck-Input", version.c_str());
    httpd_resp_set_hdr(req, "ETag", tag.c_str());
    return reply(req, body.empty() ? "304 Not Modified" : "200 OK", body);
}

esp_err_t Portal::handle(httpd_req_t* req) {
    if (!remaining() || !trusted(req) || header(req, "Host") != host)
        return reply(req, "403 Forbidden");
    // Browsers may omit Origin on a same-origin GET. A status read still
    // requires a session. All writes, including login, require Origin.
    const auto origin = header(req, "Origin");
    if ((req->method != HTTP_GET || !origin.empty()) && origin != "https://" + host)
        return reply(req, "403 Forbidden");
    // Only the sign-in UI and its public assets are available before login.
    if (req->method == HTTP_GET) {
        if (std::find(std::begin(web::paths), std::end(web::paths), std::string_view(req->uri)) !=
            std::end(web::paths))
            return web::serve(req, css, remaining());
    }
    if (!std::strcmp(req->uri, "/api/session"))
        return login(req);
    const auto session = header(req, "X-Puck-Session");
    if (!window.authenticated(now(), session))
        return reply(req, "401 Unauthorized");
    if (!std::strcmp(req->uri, "/api/live"))
        return live(req);
    bool sharing;
    {
        std::lock_guard lock(frameLock);
        sharing = revision != 0;
    }
    if (sharing)
        return reply(req, "403 Forbidden");
    for (const auto& query : queries) {
        if (std::strcmp(req->uri, query.path))
            continue;
        const auto results = editor->read(user, query.name);
        if (!connected() || !window.authenticated(now(), session))
            return reply(req, "403 Forbidden");
        return reply(req, "200 OK", results);
    }
    if (!std::strcmp(req->uri, "/api/dial"))
        return reply(req, "200 OK", editor->read(user, "dial"));
    for (const auto& section : sections) {
        if (!std::strcmp(req->uri, section.path))
            return edit(req, session, section.name);
        if (!std::strcmp(req->uri, section.preview))
            return edit(req, session, section.name, true);
    }
    if (req->method == HTTP_POST) {
        if (!window.claim(now(), session, header(req, "X-Puck-Upload")))
            return reply(req, "403 Forbidden");
        if (header(req, "Content-Type") != "application/octet-stream" || !req->content_len)
            return reply(req, "400 Bad Request");
    }
    return firmware(req, user);
}

bool Portal::start(const char* json, Bytes certificate, Bytes key, const std::string& themeCss,
                   Handler handler, void* context, SettingsEditor& settingsEditor) {
    if (server || !handler || certificate.empty() || key.empty() || !settings.load(json))
        return false;
#ifdef PUCK_OTA_DEMO
    if (!station || !testPeer)
        return false;
#endif
    initial = station();
    subnet = initial.lan(settings.ssid());
    if (!subnet.prefix)
        return false;
    sha256 = fingerprint(certificate);
    if (sha256.empty())
        return false;
    struct ifreq iface{};
#ifdef PUCK_OTA_DEMO
    skipped = 0;
    std::strcpy(iface.ifr_name, "lo0");
    host = "127.0.0.1:8443";
#else
    if (initial.interface.size() >= sizeof(iface.ifr_name))
        return false;
    std::strcpy(iface.ifr_name, initial.interface.c_str());
    const auto& ip = initial.address;
    char address[24];
    std::snprintf(address, sizeof(address), "%u.%u.%u.%u:8443", ip[0], ip[1], ip[2], ip[3]);
    host = address;
#endif
    frame.clear();
    revision = inputVersion = 0;
    css = themeCss;
    firmware = handler;
    user = context;
    editor = &settingsEditor;
    editor->pending.clear();
    editor->pendingSection.clear();
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Wmissing-field-initializers"
    httpd_ssl_config_t config = HTTPD_SSL_CONFIG_DEFAULT();
#pragma GCC diagnostic pop
    config.servercert = certificate.data();
    config.servercert_len = certificate.size();
    config.prvtkey_pem = key.data();
    config.prvtkey_len = key.size();
    config.port_secure = 8443;
    config.httpd.stack_size = 32768; // TLS and the shared wheel validator
    config.httpd.max_uri_handlers = 6 + std::size(queries) + 3 * std::size(sections) + std::size(web::paths);
    config.httpd.recv_wait_timeout = 5;
    config.httpd.if_name = &iface;
    auto route = [this](const char* path, httpd_method_t method) {
        httpd_uri_t uri{};
        uri.uri = path;
        uri.method = method;
        uri.user_ctx = this;
        uri.handler = [](httpd_req_t* req) { return static_cast<Portal*>(req->user_ctx)->handle(req); };
        return httpd_register_uri_handler(server, &uri) == ESP_OK;
    };
    window.open(now());
    if (httpd_ssl_start(&server, &config) != ESP_OK || !route("/api/live", HTTP_GET) ||
        !route("/api/live", HTTP_POST) || !route("/api/dial", HTTP_GET) ||
        !route("/api/session", HTTP_POST) || !route("/api/firmware", HTTP_POST) ||
        !route("/api/firmware", HTTP_GET)) {
        stop();
        return false;
    }
    const auto registerSection = [&](const auto& section) {
        return route(section.path, HTTP_GET) && route(section.path, HTTP_POST) &&
               route(section.preview, HTTP_POST);
    };
    const auto registerQuery = [&](const auto& query) { return route(query.path, HTTP_GET); };
    const auto registerPage = [&](const char* path) { return route(path, HTTP_GET); };
    if (!std::all_of(std::begin(sections), std::end(sections), registerSection) ||
        !std::all_of(std::begin(queries), std::end(queries), registerQuery) ||
        !std::all_of(std::begin(web::paths), std::end(web::paths), registerPage)) {
        stop();
        return false;
    }
    return true;
}

void Portal::stop() {
    if (server)
        httpd_ssl_stop(server);
    server = nullptr;
    sha256.clear();
    host.clear();
    window.close();
    settings = {};
    // Do not reset the login limit on a new connection or local reopening.
}
} // namespace local_admin
