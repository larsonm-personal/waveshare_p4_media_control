#pragma once
#include "access.h"
#include "credentials.h"
#include <esp_https_server.h>
#include <string_view>
#include <mutex>
#include <atomic>

namespace local_admin {
// The owner validates a settings section and returns an opaque proposal.
// An empty proposal means no changes. Only the owner can apply it after stop().
struct SettingsEditor {
    std::string (*read)(void*, std::string_view section){};
    bool (*validate)(void*, std::string_view section, std::string& input, bool preview,
                     std::string& proposal){};
    // Draw a validated proposal without storing or claiming it.
    std::string (*preview)(void*, const std::string& proposal){};
    std::string pending, pendingSection;
};

// Keep the instance alive across windows. Call stop from a worker,
// outside the HTTP task, on local close, loss of the station or expiry.
class Portal {
public:
    using Bytes = std::span<const uint8_t>;
    using Handler = esp_err_t (*)(httpd_req_t*, void*);
    bool start(const Credentials& credentials, Bytes certificate, Bytes key, const std::string& themeCss,
               Handler handler, void* context, SettingsEditor& settingsEditor);
    void stop();
    // Read from the local dial while the listener is open.
    const std::string& endpoint() const { return host; }
    const std::string& certificateSha256() const { return sha256; }
    // Sharing replaces setup. The local UI alone chooses whether to enable input.
    void publish(std::string commands, bool control, bool invalidate);
    std::string inputTag();
    int (*input)(void*, std::string_view version, std::string_view gesture, std::string& nextTag){};
    unsigned remaining() const;
    unsigned retryAfter() const;
    bool connected() const;
#ifdef PUCK_OTA_DEMO
    // A trial can only bind to loopback. Inject a station and peer there.
    Station (*station)(){};
    bool (*testPeer)(const Subnet&){};
    void lastSeconds();
#endif
private:
    std::mutex frameLock;
    std::string frame;
    unsigned revision{}, inputVersion{};
    esp_err_t live(httpd_req_t* req);
    uint64_t now() const;
    bool trusted(httpd_req_t* req) const;
    esp_err_t handle(httpd_req_t* req);
    esp_err_t login(httpd_req_t* req);
    esp_err_t edit(httpd_req_t* req, const std::string& session, std::string_view section,
                   bool preview = false);
    httpd_handle_t server{};
    Handler firmware{};
    SettingsEditor* editor{};
    void* user{};
    Station initial;
    Subnet subnet;
    Credentials settings;
    std::string host, sha256, css;
    Window window;
    LoginLimit limit;
#ifdef PUCK_OTA_DEMO
    std::atomic<unsigned> skipped{};
#else
    static Station station() { return wifiStation(); }
#endif
};
} // namespace local_admin
