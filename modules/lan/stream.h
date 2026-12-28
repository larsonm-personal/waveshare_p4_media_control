#pragma once
#include "identity.h"
#include "trust.h"
#include <string_view>
namespace lan {
// One TLS stream per device task. An idle read keeps partial frames intact.
class Stream {
public:
    Stream() = default;
    ~Stream() { close(); }
    Stream(const Stream&) = delete;
    Stream& operator=(const Stream&) = delete;
    bool open(Peer& peer, int port, const Identity* identity = nullptr);
    bool connected() const { return socket != nullptr; }
    const std::string& peerDer() const { return verifier.peerDer(); }
    bool write(std::string_view data);
    Read receive(std::string& buffer, int timeout);
    void close();

private:
    esp_transport_handle_t socket{};
    Certificate verifier;
};
} // namespace lan
