#pragma once
#include <algorithm>
#include <array>
#include <cstdint>
#include <span>
#include <string>
#include <string_view>
#include <utility>

namespace local_admin {

// Addresses come from the accepted socket, in network byte order.
// An IPv4 policy accepts mapped IPv4 peers but grants no native IPv6 access.
using IPv4 = std::array<uint8_t, 4>;
struct Subnet {
    IPv4 network{};
    unsigned prefix{};

    bool allows(std::span<const uint8_t> peer) const {
        constexpr uint8_t mapped[] = {0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff};
        if (peer.size() == 16 && std::equal(mapped, mapped + 12, peer.begin()))
            peer = peer.last(4);
        if (peer.size() != 4 || !prefix || prefix > 32)
            return false;
        for (unsigned i = 0; i * 8 < prefix; ++i) {
            const auto bits = std::min(8u, prefix - i * 8);
            if ((network[i] ^ peer[i]) >> (8 - bits))
                return false;
        }
        return true;
    }
};

// The policy follows the configured station and its lease. Never accept a
// subnet from the login request. A changed lease requires a new local opening.
struct Station {
    std::string interface, ssid;
    IPv4 address{}, mask{};

    bool operator==(const Station&) const = default;

    Subnet lan(std::string_view configuredSsid) const {
        if (interface.empty() || ssid.empty() || ssid != configuredSsid || !address[0] || address[0] == 127 ||
            address[0] >= 224)
            return {};
        unsigned prefix = 0;
        bool hostBits = false;
        for (auto byte : mask) {
            for (unsigned bit = 128; bit; bit >>= 1) {
                if (!(byte & bit))
                    hostBits = true;
                else if (hostBits)
                    return {}; // Non-contiguous mask.
                else
                    ++prefix;
            }
        }
        return {address, prefix};
    }
};

// Signal changes do not change the station identity used to guard the listener.
Station wifiStation(int* rssi = nullptr);

// One budget across clients. Keep it across listener restarts. Early requests
// consume no CPU for password verification and cannot extend the cooldown.
class LoginLimit {
public:
    unsigned retryAfter(uint64_t nowMs) const {
        return nowMs < next ? unsigned((next - nowMs + 999) / 1000) : 0;
    }
    void record(uint64_t nowMs, bool accepted) {
        if (accepted)
            delay = 1;
        next = nowMs + delay * 1000;
        if (!accepted)
            delay = std::min(delay * 2, 10u);
    }

private:
    uint64_t next{};
    unsigned delay{1};
};

// One locally opened window, one client, one write. The host adapter owns
// password verification, random ticket generation and the monotonic clock.
class Window {
public:
    static constexpr unsigned seconds = 3600;

    void open(uint64_t nowMs) {
        close();
        deadline = nowMs + seconds * 1000;
    }
    void close() { *this = {}; }
    unsigned remaining(uint64_t nowMs) const {
        return nowMs < deadline ? unsigned((deadline - nowMs + 999) / 1000) : 0;
    }

    bool canSignIn(uint64_t nowMs) const { return remaining(nowMs) && session.empty(); }
    bool signIn(uint64_t nowMs, std::string key, std::string grant) {
        if (!canSignIn(nowMs) || key.empty() || grant.empty() || key == grant)
            return false;
        session = std::move(key);
        permission = std::move(grant);
        return true;
    }
    bool authenticated(uint64_t nowMs, std::string_view key) const {
        return remaining(nowMs) && !session.empty() && key == session;
    }
    bool permits(uint64_t nowMs, std::string_view key, std::string_view grant) const {
        return authenticated(nowMs, key) && !permission.empty() && grant == permission;
    }
    bool claim(uint64_t nowMs, std::string_view key, std::string_view grant) {
        if (!permits(nowMs, key, grant))
            return false;
        permission.clear();
        return true;
    }

private:
    uint64_t deadline{};
    std::string session, permission;
};
} // namespace local_admin
