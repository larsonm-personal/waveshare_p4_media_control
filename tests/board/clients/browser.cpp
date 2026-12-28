// Virtual PC. Use the IDF client for every request, including status after
// a lost upload reply. No tokens or credentials cross the serial monitor.
#include "browser.h"
#include "webmin/server.h"
#include <certificate.h>
#include <esp_tls.h>
#include <mbedtls/ssl.h>
#include <cJSON.h>
#include <zlib.h>
#include <esp_http_client.h>
#include <esp_timer.h>
#include <esp_system.h>
#include <freertos/FreeRTOS.h>
#include <freertos/task.h>
#include <cstdio>
#include <cstring>
#include <strings.h>
#include <mutex>

namespace ota_trial::lan {
namespace {
extern const unsigned char ca[] asm("_binary_cacert_pem_start");
std::string session, grant;
std::mutex inputLock;
std::string pendingInput;

enum class Request {
    page,
    style,
    editor,
    pagesEditor,
    scenesEditor,
    roomEditor,
    login,
    upload,
    status,
    replay,
    readSettings,
    writeSettings,
    previewSettings,
    dial,
    live
};

std::string endpoint(Request request, const std::string& section = {}) {
    switch (request) {
    case Request::previewSettings:
        return "/api/preview/" + section;
    case Request::readSettings:
    case Request::writeSettings:
        return "/api/" + section;
    case Request::live:
        return "/api/live";
    case Request::dial:
        return "/api/dial";
    case Request::page:
        return "/";
    case Request::style:
        return "/webmin.css";
    case Request::editor:
        return "/display.js";
    case Request::pagesEditor:
        return "/pages.js";
    case Request::roomEditor:
        return "/room.js";
    case Request::scenesEditor:
        return "/scenes.js";
    case Request::login:
        return "/api/session";
    default:
        return "/api/firmware";
    }
}

// Decode the public scripts in the virtual browser, as a real browser does.
bool unpackScript(std::string& body) {
    std::string script(32768, '\0');
    z_stream stream{};
    stream.next_in = reinterpret_cast<Bytef*>(body.data());
    stream.avail_in = body.size();
    stream.next_out = reinterpret_cast<Bytef*>(script.data());
    stream.avail_out = script.size();
    if (inflateInit2(&stream, MAX_WBITS + 16) != Z_OK)
        return false;
    const bool ok = inflate(&stream, Z_FINISH) == Z_STREAM_END;
    inflateEnd(&stream);
    if (ok)
        body.assign(script, 0, stream.total_out);
    return ok;
}

int request(Request op, std::string& body, File* requestFile = nullptr, std::string_view password = {},
            const std::string& section = {}) {
    const bool login = op == Request::login;
    const bool reading = op == Request::live || op == Request::dial || op == Request::readSettings;
    const bool preview = op == Request::previewSettings;
    const bool writing = preview || op == Request::writeSettings;
    const bool file = op == Request::upload || writing;
    if (file && !requestFile)
        return 0;
    const auto fault = file ? requestFile->fault : Fault::none;
    const bool asset = op == Request::page || op == Request::style || op == Request::editor ||
                       op == Request::pagesEditor || op == Request::scenesEditor || op == Request::roomEditor;
    const bool get = asset || op == Request::status || reading;
    const std::string url = std::string(origin) + endpoint(op, section);
    esp_http_client_config_t config{};
    config.url = url.c_str();
    config.common_name = "localhost";
    config.cert_pem = reinterpret_cast<const char*>(ca);
    config.method = get ? HTTP_METHOD_GET : HTTP_METHOD_POST;
    config.timeout_ms = 8000;
    bool gzip{};
    config.user_data = &gzip;
    config.event_handler = [](esp_http_client_event_t* event) -> esp_err_t {
        if (event->event_id == HTTP_EVENT_ON_HEADER && !strcasecmp(event->header_key, "Content-Encoding"))
            *static_cast<bool*>(event->user_data) = !strcasecmp(event->header_value, "gzip");
        if (event->event_id == HTTP_EVENT_ON_HEADER && !strcasecmp(event->header_key, "Retry-After"))
            std::printf("OTA HTTPS wait %s\n", event->header_value);
        return ESP_OK;
    };
    auto client = esp_http_client_init(&config);
    if (!client)
        return 0;
    const bool script = url.ends_with(".js");
    if (script)
        esp_http_client_set_header(client, "Accept-Encoding", "gzip");
    if (!get)
        esp_http_client_set_header(client, "Origin",
                                   fault == Fault::foreignOrigin ? "https://other.invalid" : origin);
    if (!login && !asset && fault != Fault::noSession)
        esp_http_client_set_header(client, "X-Puck-Session", session.c_str());
    if (file || op == Request::replay) {
        esp_http_client_set_header(client, "Content-Type",
                                   writing ? "application/json" : "application/octet-stream");
        if (fault != Fault::noGrant)
            esp_http_client_set_header(client, "X-Puck-Upload", grant.c_str());
    }
    // A refused request only needs a prefix. Never block the mock PC sending
    // a full app to a handler which has already refused the request.
    const bool refusal = fault == Fault::noGrant || fault == Fault::noSession ||
                         fault == Fault::foreignOrigin || op == Request::replay;
    const size_t size = login ? password.size() : refusal ? 1 : file ? requestFile->size : 0;
    bool ok = esp_http_client_open(client, size) == ESP_OK;
    if (ok && login)
        ok = esp_http_client_write(client, password.data(), size) == int(size);
    if (ok && !login) {
        for (size_t n = 0; n < size;) {
            const auto chunk = readHost(n, size);
            if (chunk.empty() || maintenance::job.cancel ||
                esp_http_client_write(client, reinterpret_cast<const char*>(chunk.data()), chunk.size()) !=
                    int(chunk.size())) {
                ok = false;
                break;
            }
            n += chunk.size();
        }
    }
    int status = 0;
    body.clear();
    if (ok) {
        const auto length = esp_http_client_fetch_headers(client);
        status = esp_http_client_get_status_code(client);
        const bool drop = status == 202 && (fault == Fault::lostReply || fault == Fault::offline);
        if (drop) {
            std::printf("OTA HTTPS reply lost\n");
            status = 0;
        } else if (length > 0 && length <= (asset || reading || preview ? 32768 : 2048)) {
            body.resize(length);
            if (esp_http_client_read_response(client, body.data(), length) != length)
                status = 0;
        } else
            status = 0;
    }
    esp_http_client_cleanup(client);
    if (status == 200 && script && (!gzip || !unpackScript(body)))
        return 0;
    return status;
}
} // namespace

// Like opening the browser certificate viewer before sending credentials.
// Use a verified TLS connection, independent of the dial and its HTTP handlers.
std::string peerFingerprint() {
    esp_tls_cfg_t config{};
    config.cacert_buf = ca;
    config.cacert_bytes = std::strlen(reinterpret_cast<const char*>(ca)) + 1;
    config.common_name = "localhost";
    config.timeout_ms = 8000;
    auto* tls = esp_tls_init();
    if (!tls)
        return {};
    std::string result;
    if (esp_tls_conn_http_new_sync(origin, &config, tls) == 1) {
        auto* ssl = static_cast<mbedtls_ssl_context*>(esp_tls_get_ssl_context(tls));
        if (const auto* leaf = mbedtls_ssl_get_peer_cert(ssl))
            result = local_admin::fingerprint(*leaf);
    }
    esp_tls_conn_destroy(tls);
    return result;
}

void forgetClient() {
    session.clear();
    grant.clear();
}

int signIn(Client client, File& requestFile) {
    simulatePeer(client);
    std::string body;
    // Keep the public asset and access checks out of interactive sign-in.
    // A password retry sends just one request.
    if (client == Client::webTest) {
        if (request(Request::page, body) != 200 || body.find("id=\"password\"") == body.npos ||
            body.find("@seconds@") != body.npos || request(Request::style, body) != 200 ||
            !body.starts_with(":root{--fg:"))
            return 0;
        std::printf("OTA HTTPS style %s\n", body.substr(6, body.find('}') - 6).c_str());
        if (request(Request::editor, body) != 200 || body.find("function displayFields(") == body.npos ||
            request(Request::roomEditor, body) != 200 || body.find("function roomFields(") == body.npos ||
            request(Request::scenesEditor, body) != 200 || body.find("function sceneFields(") == body.npos ||
            request(Request::pagesEditor, body) != 200 || body.find("function pageFields(") == body.npos)
            return 0;
        std::printf("OTA HTTPS private live %d\n", request(Request::live, body));
        std::printf("OTA HTTPS private dial %d\n", request(Request::dial, body));
        for (const char* section : {"pages", "display", "scenes", "room", "ha", "ha-search", "ha-check"})
            std::printf("OTA HTTPS private %s %d\n", section,
                        request(Request::readSettings, body, nullptr, {}, section));
    } else if (client == Client::guest4) {
        std::printf("OTA HTTPS guest page %d\n", request(Request::page, body));
    }
    std::string_view password = client == Client::wrongPassword ? "incorrect" : "TEST2-TRJAL-ABCD3-45678";
    if (client == Client::typed) {
        // The test field uses the same read-only PC transport as an app
        // file. No typed text passes through the commands or serial log.
        if (!openHost(requestFile))
            return 0;
        const auto data = readHost(0, 129);
        if (data.empty() || !data[0] || data[0] > 128) {
            closeHost();
            return 0;
        }
        password = {reinterpret_cast<const char*>(data.data() + 1), data[0]};
    }
    const auto code = request(Request::login, body, nullptr, password);
    // The password view borrows the SD buffer until the request completes.
    if (client == Client::typed)
        closeHost();
    std::printf("OTA HTTPS login %d\n", code);
    if (code != 200)
        return code;
    auto* response = cJSON_Parse(body.c_str());
    const auto* id = cJSON_GetStringValue(cJSON_GetObjectItemCaseSensitive(response, "session"));
    const auto* ticket = cJSON_GetStringValue(cJSON_GetObjectItemCaseSensitive(response, "grant"));
    if (id && ticket) {
        session = id;
        grant = ticket;
    }
    cJSON_Delete(response);
    return session.empty() || grant.empty() ? 0 : 200;
}

bool readSettings(File& requestFile) {
    std::string body;
    const auto operation = requestFile.changed == "dial" ? Request::dial : Request::readSettings;
    if (request(operation, body, nullptr, {}, requestFile.changed) != 200)
        return requestFile.fail("Settings unavailable");
    std::printf("OTA %s %s\n", requestFile.changed.c_str(), body.c_str());
    return true;
}

int sendSettings(File& requestFile) {
    const size_t limit = requestFile.changed == "pages" ? 16384 : 8192;
    if (!requestFile.size || requestFile.size > limit || !openHost(requestFile))
        return 0;
    std::string body;
    const auto operation = requestFile.preview ? Request::previewSettings : Request::writeSettings;
    const int status = request(operation, body, &requestFile, {}, requestFile.changed);
    if (status == 202 && requestFile.fault == Fault::replay) {
        // A successful settings edit must also consume the firmware grant.
        std::printf("OTA HTTPS replay %d\n", request(Request::replay, body, &requestFile));
    }
    closeHost();
    if (requestFile.preview && status == 200)
        std::printf("OTA draft %s\n", body.c_str());
    std::printf("OTA HTTPS %s %d\n", requestFile.preview ? "draft" : requestFile.changed.c_str(), status);
    return status;
}

// The UART supplies only coordinates and a public frame number. Session
// credentials stay with the virtual PC, just as for settings requests.
void sendGesture(std::string_view command) {
    std::lock_guard lock(inputLock);
    if (pendingInput.empty())
        pendingInput = command;
}

// The virtual browser keeps one TLS connection open. Only the P4 produces frames.
void follow() {
    struct Response {
        std::string tag, body, version;

        bool perform(esp_http_client_handle_t client) {
            body.clear();
            // The HTTP data callback appends each chunk before perform returns.
            return esp_http_client_perform(client) == ESP_OK;
        }
    } response;
    const auto url = std::string(origin) + endpoint(Request::live);
    esp_http_client_config_t config{};
    config.url = url.c_str();
    config.common_name = "localhost";
    config.cert_pem = reinterpret_cast<const char*>(ca);
    config.timeout_ms = 5000;
    config.user_data = &response;
    config.event_handler = [](esp_http_client_event_t* event) -> esp_err_t {
        auto& data = *static_cast<Response*>(event->user_data);
        if (event->event_id == HTTP_EVENT_ON_HEADER && !strcasecmp(event->header_key, "ETag"))
            data.tag = event->header_value;
        if (event->event_id == HTTP_EVENT_ON_HEADER && !strcasecmp(event->header_key, "X-Puck-Input"))
            data.version = event->header_value;
        if (event->event_id == HTTP_EVENT_ON_DATA)
            data.body.append(static_cast<const char*>(event->data), event->data_len);
        return ESP_OK;
    };
    auto client = esp_http_client_init(&config);
    if (!client)
        return;
    esp_http_client_set_header(client, "X-Puck-Session", session.c_str());
    unsigned seconds = 0, frames = 0, unchanged = 0;
    while (!maintenance::job.cancel && maintenance::webmin::portal.connected() &&
           maintenance::webmin::portal.remaining()) {
        if (seconds != maintenance::webmin::portal.remaining()) {
            seconds = maintenance::webmin::portal.remaining();
            std::printf("OTA LAN time %u\n", seconds);
        }
        std::string input;
        {
            std::lock_guard lock(inputLock);
            input.swap(pendingInput);
        }
        if (auto split = input.find(' '); split != input.npos) {
            input[split] = 0;
            esp_http_client_set_method(client, HTTP_METHOD_POST);
            esp_http_client_delete_header(client, "If-None-Match");
            esp_http_client_set_header(client, "Origin", origin);
            esp_http_client_set_header(client, "X-Puck-Input", input.c_str());
            esp_http_client_set_header(client, "X-Puck-Gesture", input.c_str() + split + 1);
            response.version.clear();
            if (!response.perform(client))
                break;
            std::printf("OTA input-status %d %s\n", esp_http_client_get_status_code(client),
                        response.version.c_str());
            esp_http_client_delete_header(client, "X-Puck-Input");
            esp_http_client_delete_header(client, "X-Puck-Gesture");
            esp_http_client_set_method(client, HTTP_METHOD_GET);
        }
        if (!response.tag.empty())
            esp_http_client_set_header(client, "If-None-Match", response.tag.c_str());
        const auto start = esp_timer_get_time();
        if (!response.perform(client) || maintenance::job.cancel ||
            !maintenance::webmin::portal.connected() || !maintenance::webmin::portal.remaining())
            break;
        const int status = esp_http_client_get_status_code(client);
        if (status == 200 && !response.body.empty()) {
            ++frames;
            std::printf("OTA input-version %s\n", response.version.empty() ? "0" : response.version.c_str());
            std::printf("OTA live %s\n", response.body.c_str());
            std::printf("OTA frame %u bytes %u ms %u free\n", unsigned(response.body.size()),
                        unsigned((esp_timer_get_time() - start) / 1000), unsigned(esp_get_free_heap_size()));
        } else if (status == 304 && response.body.empty())
            ++unchanged;
        else
            break;
        vTaskDelay(pdMS_TO_TICKS(250));
    }
    esp_http_client_cleanup(client);
    std::printf("OTA live-end %u frames %u unchanged\n", frames, unchanged);
}

void upload(File& requestFile) {
    const auto status = request(Request::upload, requestFile.pcReply, &requestFile);
    if (maintenance::job.cancel)
        return;
    if (status == 202) {
        std::printf("OTA HTTPS 202 application/json\n");
        if (requestFile.fault == Fault::replay) {
            std::string ignored;
            const auto repeat = request(Request::replay, ignored, &requestFile);
            std::printf("OTA HTTPS replay %d\n", repeat);
        }
        return;
    }
    requestFile.pcReply.clear();
    if (status == 401)
        requestFile.fail("Session required");
    else if (status == 403)
        requestFile.fail("Upload refused");
    else if (!status && requestFile.fault != Fault::offline) {
        // Never repeat the POST. A status request can only read the offer.
        const auto check = request(Request::status, requestFile.pcReply);
        std::printf("OTA HTTPS status %d\n", check);
        if (check != 200)
            requestFile.pcReply.clear();
    }
}
} // namespace ota_trial::lan
