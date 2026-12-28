#pragma once
#include <esp_transport.h>
#include <nlohmann/json.hpp>

namespace heos {
// Read-only HEOS comparison for the current receiver. Never select the
// first player on a multi-room installation, or expose metadata to a trace.
class Observer {
public:
    Observer() = default;
    Observer(const Observer&) = delete;
    Observer& operator=(const Observer&) = delete;
    ~Observer();
    bool open(std::string receiver);
    bool poll();
    const nlohmann::json& reading() const { return current; }

private:
    esp_transport_handle_t socket{};
    std::string pending, host, player;
    nlohmann::json current;
    bool send(const std::string& command);
    void accept(const nlohmann::json& packet);
};
} // namespace heos
