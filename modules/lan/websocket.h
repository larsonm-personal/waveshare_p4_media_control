#pragma once
#include "trust.h"
#include <esp_transport.h>
#include <span>
#include <string>
#include <string_view>

namespace lan {
class WebSocket {
public:
    WebSocket() = default;
    WebSocket(const WebSocket&) = delete;
    WebSocket& operator=(const WebSocket&) = delete;
    ~WebSocket();
    bool open(Peer& peer, int port, const std::string& path);
    bool send(std::string&& text);
    bool ping();
    Read receive(std::string& message, int waitMs = 0);
    void close();
    bool connected() const { return ws != nullptr; }

private:
    esp_transport_handle_t stream{}, ws{};
    Certificate certificate;
    std::string fragment;
    size_t remaining = 0;
    bool sendFrame(int opcode, std::span<char> bytes);
};
} // namespace lan
