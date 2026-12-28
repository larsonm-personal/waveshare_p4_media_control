#pragma once
#include "access.h"
#include <esp_http_server.h>
#include <lwip/sockets.h>

namespace local_admin {
inline bool allowsPeer(httpd_req_t* req, const Subnet& subnet) {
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
    return subnet.allows(peer);
}
} // namespace local_admin
