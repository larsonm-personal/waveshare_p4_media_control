#include "web.h"
#include "timing.h"
#include <peer.h>
#include <esp_random.h>
#include <esp_task.h>
#include <freertos/task.h>
#include <optional>
#include <esp_timer.h>
#include <lwip/sockets.h>
#include <algorithm>
#include <cstdio>
#include <string_view>

namespace live_room {
namespace {
struct Asset {
    std::string_view path;
    const char* mime{};
    const unsigned char* data{};
    size_t bytes{};
};
#include "room_assets.h"

constexpr uint64_t sessionMs = 15 * 60000;
constexpr auto cookie = "puck_session";
constexpr size_t maxInput = 48 * 1024;
std::string token() {
    unsigned char bytes[24];
    esp_fill_random(bytes, sizeof(bytes));
    constexpr char digits[] = "0123456789abcdef";
    std::string value;
    for (const auto b : bytes) {
        value += digits[b >> 4];
        value += digits[b & 15];
    }
    return value;
}
std::string header(httpd_req_t* req, const char* name) {
    char value[128]{};
    return httpd_req_get_hdr_value_str(req, name, value, sizeof(value)) == ESP_OK ? value : "";
}
std::string readCookie(httpd_req_t* req) {
    char value[64]{};
    size_t size = sizeof(value);
    return httpd_req_get_cookie_val(req, cookie, value, &size) == ESP_OK ? value : "";
}
esp_err_t json(httpd_req_t* req, const Json& body, int code = 200) {
    const auto data = body.dump(-1, ' ', false, Json::error_handler_t::replace);
    if (code != 200) {
        const auto* status = code == 401   ? "401 Unauthorized"
                             : code == 403 ? "403 Forbidden"
                             : code == 404 ? "404 Not Found"
                             : code == 409 ? "409 Conflict"
                             : code == 429 ? "429 Too Many Requests"
                             : code == 503 ? "503 Service Unavailable"
                                           : "400 Bad Request";
        httpd_resp_set_status(req, status);
    }
    httpd_resp_set_type(req, "application/json");
    return httpd_resp_send(req, data.data(), data.size());
}

Json receive(httpd_req_t* req) {
    if (!req->content_len || req->content_len > maxInput ||
        !header(req, "Content-Type").starts_with("application/json"))
        throw Problem{"Expected a JSON object."};
    std::string bytes(req->content_len, 0);
    size_t at = 0;
    while (at < bytes.size()) {
        const auto n = httpd_req_recv(req, bytes.data() + at, bytes.size() - at);
        if (n < 1)
            throw Problem{"Incomplete request."};
        at += n;
    }
    auto doc = Json::parse(bytes, nullptr, false);
    if (!doc.is_object())
        throw Problem{"Invalid request."};
    return doc;
}

esp_err_t asset(httpd_req_t* req, std::string_view path) {
    for (const auto& item : assets) {
        if (path != item.path)
            continue;
        httpd_resp_set_type(req, item.mime);
        httpd_resp_set_hdr(req, "Content-Encoding", "gzip");
        httpd_resp_set_hdr(req, "Content-Security-Policy",
                           "default-src 'self'; img-src 'self' data:; frame-ancestors 'none'; object-src "
                           "'none'; base-uri 'none'; form-action 'none'");
        httpd_resp_set_hdr(req, "Cache-Control", path == "/" ? "no-store" : "private, max-age=86400");
        return httpd_resp_send(req, reinterpret_cast<const char*>(item.data), item.bytes);
    }
    throw Problem{"No such file.", 404};
}
} // namespace

bool Web::start(PrivateStore& store, const local_admin::Station& station, Request call) {
    if (server || !store.webmin(auth, identity))
        return false;
    subnet = station.lan(auth.ssid());
    if (!subnet.prefix)
        return false;
    char address[INET_ADDRSTRLEN];
    if (!inet_ntop(AF_INET, station.address.data(), address, sizeof(address)))
        return false;
    host = std::string(address) + ":" + std::to_string(webPort);
    dispatch = std::move(call);
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Wmissing-field-initializers"
    httpd_ssl_config_t config = HTTPD_SSL_CONFIG_DEFAULT();
#pragma GCC diagnostic pop
    config.servercert = reinterpret_cast<const uint8_t*>(identity.certificate.c_str());
    config.servercert_len = identity.certificate.size() + 1;
    config.prvtkey_pem = reinterpret_cast<const uint8_t*>(identity.key.c_str());
    config.prvtkey_len = identity.key.size() + 1;
    config.port_secure = webPort;
    config.httpd.stack_size = 40960;
    config.httpd.max_open_sockets = 6;
    config.httpd.max_resp_headers = 12;
    config.httpd.uri_match_fn = httpd_uri_match_wildcard;
    config.httpd.lru_purge_enable = true;
    if (httpd_ssl_start(&server, &config) != ESP_OK)
        return false;
    for (auto method : {HTTP_GET, HTTP_POST}) {
        httpd_uri_t uri{};
        uri.uri = "/*";
        uri.method = method;
        uri.user_ctx = this;
        uri.handler = [](httpd_req_t* req) { return static_cast<Web*>(req->user_ctx)->handle(req); };
        if (httpd_register_uri_handler(server, &uri) != ESP_OK) {
            stop();
            return false;
        }
    }
    return true;
}
void Web::stop() {
    if (server)
        httpd_ssl_stop(server);
    server = nullptr;
    sessions.clear();
}
esp_err_t Web::handle(httpd_req_t* req) {
    // Small conditional replies and input receipts should not wait
    // for an ACK of a previous TLS record.
    const int yes = 1;
    (void)setsockopt(httpd_req_to_sockfd(req), IPPROTO_TCP, TCP_NODELAY, &yes, sizeof(yes));
    httpd_resp_set_hdr(req, "X-Content-Type-Options", "nosniff");
    httpd_resp_set_hdr(req, "X-Frame-Options", "DENY");
    httpd_resp_set_hdr(req, "Cross-Origin-Resource-Policy", "same-origin");

    try {
        const bool post = req->method == HTTP_POST;
        const auto origin = header(req, "Origin");
        if (!local_admin::allowsPeer(req, subnet) || header(req, "Host") != host ||
            ((post || !origin.empty()) && origin != "https://" + host))
            throw Problem{"Use the Webmin address on this Wi-Fi.", 403};
        std::string_view path(req->uri);
        path = path.substr(0, path.find('?'));
        if (!post && !path.starts_with("/api/"))
            return asset(req, path);
        httpd_resp_set_hdr(req, "Cache-Control", "no-store");
        if (!path.starts_with("/api/") || header(req, "X-Puck") != "1")
            throw Problem{"Open Webmin first.", 403};
        const auto version = header(req, "X-Puck-Build");
        if (!version.empty() && version != dashboardVersion)
            return json(req, {{"reload", true}}, 409);
        return api(req, std::string(path.substr(5)));
    } catch (const Problem& error) {
        return json(req, {{"error", error.message}}, error.status);
    } catch (const std::exception&) {
        return json(req, {{"error", "Check the settings and try again."}}, 400);
    }
}
void Web::verify(const Json& doc, uint64_t now) {
    if (const auto retry = limit.retryAfter(now))
        throw Problem{"Please wait " + std::to_string(retry) + " s before trying again.", 429};
    const auto password = doc.find("password");
    const bool ok = password != doc.end() && password->is_string() &&
                    auth.verify(password->get_ref<const std::string&>());
    limit.record(now, ok);
    if (!ok)
        throw Problem{"Sign-in failed. Check your password and try again.", 401};
}

esp_err_t Web::api(httpd_req_t* req, const std::string& action) {
    const bool post = req->method == HTTP_POST;
    const auto data = post ? receive(req) : Json::object();
    // A slow upload can cross the login or grant deadline.
    const auto now = uint64_t(esp_timer_get_time() / 1000);
    auto session = readCookie(req);
    for (auto it = sessions.begin(); it != sessions.end();) {
        if (it->expiry <= now) {
            dispatch(it->id, "logout", {}, true);
            it = sessions.erase(it);
        } else
            ++it;
    }
    auto pos = std::find_if(sessions.begin(), sessions.end(), [&](const auto& s) { return session == s.id; });
    if (!post && action == "ready")
        return json(req, {{"build", dashboardVersion}});
    if (post && action == "login") {
        verify(data, now);
        if (pos != sessions.end() || sessions.size() >= 6) {
            const auto old = pos != sessions.end() ? pos : sessions.begin();
            dispatch(old->id, "logout", {}, true);
            sessions.erase(old);
        }
        const auto id = token();
        sessions.push_back(
            {id, now + sessionMs, std::to_string(esp_random()) + "-" + std::to_string(esp_random())});
        const auto value = "puck_session=" + id + "; Path=/; HttpOnly; Secure; SameSite=Strict";
        httpd_resp_set_hdr(req, "Set-Cookie", value.c_str());
        return json(req, Json::object());
    }
    if (pos == sessions.end())
        throw Problem{"Sign in to Webmin.", 401};
    if (post && action == "logout") {
        dispatch(session, action, {}, true);
        sessions.erase(pos);
        httpd_resp_set_hdr(req, "Set-Cookie",
                           "puck_session=; Max-Age=0; Path=/; HttpOnly; Secure; SameSite=Strict");
        return json(req, Json::object());
    }
    pos->expiry = now + sessionMs;
    if (post && action == "allow-pairing" && data.at("allow").get<bool>())
        verify(data, now);
    if (!post && (action == "dial" || action == "state")) {
        // Scope validators to one authenticated login. The cookie and any
        // setup authority stay private. Never let a stale client bypass
        // authorization, maintenance mode or the automatic setup timeout.
        const std::string prefix = "\"" + pos->scope + "-";
        const auto tag = header(req, "If-None-Match");
        const bool scoped = action == "dial" && tag.starts_with(prefix) && tag.size() > prefix.size() + 1 &&
                            tag.back() == '"';
        const auto seen = scoped ? tag.substr(prefix.size(), tag.size() - prefix.size() - 1) : std::string{};
        const auto result = dispatch(session, action, seen, false);
#ifdef PUCK_TIMING
        if (action == "state" && header(req, "X-Puck-Timing") == "drain") {
            timing::nextArt(header(req, "X-Puck-Artwork"));
            timing::drain();
        }
#endif
        if (result.is_null()) {
            httpd_resp_set_hdr(req, "ETag", tag.c_str());
            httpd_resp_set_status(req, "304 Not Modified");
            return httpd_resp_send(req, nullptr, 0);
        }
        const auto current = prefix + std::to_string(result.at("dial").at("serial").get<uint64_t>()) + "\"";
        // Equipment reports can change independently of the dial. Do
        // not give that larger response the dial's entity tag.
        httpd_resp_set_hdr(req, action == "dial" ? "ETag" : "X-Puck-Dial-Tag", current.c_str());
        return json(req, result);
    }
    // Let the controller and drawing worker run during both preview layout
    // and the large JSON response. Restore the server priority on every exit,
    // including a rejected draft. Pairing and input keep the normal priority.
    struct PreviewPriority {
        const UBaseType_t normal = uxTaskPriorityGet(nullptr);
        PreviewPriority() { vTaskPrioritySet(nullptr, ESP_TASK_MAIN_PRIO); }
        ~PreviewPriority() { vTaskPrioritySet(nullptr, normal); }
    };
    std::optional<PreviewPriority> preview;
    if (post && action == "buttons" && data.value("action", "") == "preview")
        preview.emplace();
    return json(req, dispatch(session, action, data, post));
}
} // namespace live_room
