#pragma once
#include <esp_transport_ssl.h>
#include <string>

namespace lan {
// One owner task per connection. A self-signed LAN device is identified by
// its leaf certificate. Learning a new fingerprint requires an explicit setup.
struct Peer {
    std::string host;
    std::string fingerprint;
    bool enroll = false;
};

enum class Read { idle, message, disconnected };

// Bind a certificate verifier only to the synchronous connection in this
// task. Other devices (including CA-verified Home Assistant) use their own TLS.
class Certificate {
public:
    bool bind(esp_transport_handle_t tls, const std::string& pinned, bool learn);
    const std::string& peerDer() const { return der; }
    const std::string& fingerprint() const { return observed; }

private:
    std::string expected, observed, der;
    static thread_local Certificate* opening;
    static esp_err_t attach(void* config);
};
} // namespace lan
