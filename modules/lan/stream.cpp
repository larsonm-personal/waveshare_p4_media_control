#include "stream.h"
#include <lwip/sockets.h>
namespace lan {
void Stream::close() {
    if (!socket)
        return;
    esp_transport_close(socket);
    esp_transport_destroy(socket);
    socket = nullptr;
}
bool Stream::open(Peer& peer, int port, const Identity* identity) {
    close();
    socket = esp_transport_ssl_init();
    if (!verifier.bind(socket, peer.fingerprint, peer.enroll)) {
        close();
        return false;
    }
    if (identity) {
        esp_transport_ssl_set_client_cert_data(socket, identity->certificate.c_str(),
                                               identity->certificate.size());
        esp_transport_ssl_set_client_key_data(socket, identity->key.c_str(), identity->key.size());
    }
    if (esp_transport_connect(socket, peer.host.c_str(), port, 5500) < 0 || verifier.fingerprint().empty()) {
        close();
        return false;
    }
    peer.fingerprint = verifier.fingerprint();
    peer.enroll = false;
    const int enabled = 1;
    setsockopt(esp_transport_get_socket(socket), IPPROTO_TCP, TCP_NODELAY, &enabled, sizeof(enabled));
    return true;
}
bool Stream::write(std::string_view data) {
    if (!socket)
        return false;
    while (!data.empty()) {
        int sent = esp_transport_write(socket, data.data(), data.size(), 2000);
        if (sent <= 0) {
            close();
            return false;
        }
        data.remove_prefix(sent);
    }
    return true;
}
Read Stream::receive(std::string& buffer, int timeout) {
    if (!socket)
        return Read::disconnected;
    int readable = esp_transport_poll_read(socket, timeout);
    if (!readable)
        return Read::idle;
    char bytes[1024];
    int count = readable < 0 ? -1 : esp_transport_read(socket, bytes, sizeof(bytes), 2000);
    if (count <= 0) {
        close();
        return Read::disconnected;
    }
    buffer.append(bytes, count);
    return Read::message;
}
} // namespace lan
