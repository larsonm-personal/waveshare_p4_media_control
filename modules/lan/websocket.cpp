#include "websocket.h"
#include <esp_transport_ws.h>
#include <lwip/sockets.h>
#include <utility>

namespace lan {
namespace {
constexpr int ioTimeout = 2000;
constexpr size_t maxMessage = 256 * 1024;
} // namespace

WebSocket::~WebSocket() {
    close();
}

void WebSocket::close() {
    if (ws) {
        esp_transport_close(ws);
        esp_transport_destroy(ws);
        ws = nullptr;
    }
    if (stream) {
        esp_transport_destroy(stream);
        stream = nullptr;
    }
    fragment.clear();
    remaining = 0;
}

bool WebSocket::open(Peer& peer, int port, const std::string& path) {
    close();
    stream = esp_transport_ssl_init();
    if (!certificate.bind(stream, peer.fingerprint, peer.enroll)) {
        close();
        return false;
    }
    ws = esp_transport_ws_init(stream);
    if (!ws) {
        close();
        return false;
    }
    esp_transport_ws_set_path(ws, path.c_str());
    if (esp_transport_connect(ws, peer.host.c_str(), port, 4000) < 0 || certificate.fingerprint().empty()) {
        close();
        return false;
    }
    peer.fingerprint = certificate.fingerprint();
    peer.enroll = false;
    // The transport writes a small header first, then the masked text.
    const int enabled = 1;
    setsockopt(esp_transport_get_socket(stream), IPPROTO_TCP, TCP_NODELAY, &enabled, sizeof(enabled));
    return true;
}

bool WebSocket::sendFrame(int opcode, std::span<char> bytes) {
    const auto frame = static_cast<ws_transport_opcodes_t>(opcode | WS_TRANSPORT_OPCODES_FIN);
    if (ws &&
        esp_transport_ws_send_raw(ws, frame, bytes.data(), bytes.size(), ioTimeout) == int(bytes.size()))
        return true;
    close();
    return false;
}

bool WebSocket::send(std::string&& text) {
    // ESP-IDF masks the supplied bytes in place.
    return sendFrame(WS_TRANSPORT_OPCODES_TEXT, text);
}

bool WebSocket::ping() {
    return sendFrame(WS_TRANSPORT_OPCODES_PING, {});
}

Read WebSocket::receive(std::string& message, int waitMs) {
    if (!ws)
        return Read::disconnected;
    const int available = esp_transport_poll_read(ws, waitMs);
    if (!available)
        return Read::idle;
    char chunk[1024];
    const int count = available < 0 ? -1 : esp_transport_read(ws, chunk, sizeof(chunk), ioTimeout);
    if (count >= 0) {
        const auto opcode = esp_transport_ws_get_read_opcode(ws);
        if (opcode == WS_TRANSPORT_OPCODES_NONE || opcode == WS_TRANSPORT_OPCODES_PONG ||
            opcode == WS_TRANSPORT_OPCODES_PING)
            return Read::idle;
        if (opcode == WS_TRANSPORT_OPCODES_TEXT || opcode == WS_TRANSPORT_OPCODES_CONT) {
            if (!remaining)
                remaining = esp_transport_ws_get_read_payload_len(ws);
            if (remaining >= size_t(count) && remaining <= maxMessage - fragment.size()) {
                fragment.append(chunk, count);
                remaining -= count;
                if (remaining || !esp_transport_ws_get_fin_flag(ws))
                    return Read::idle;
                message = std::exchange(fragment, {});
                return Read::message;
            }
        }
    }
    close();
    return Read::disconnected;
}
} // namespace lan
