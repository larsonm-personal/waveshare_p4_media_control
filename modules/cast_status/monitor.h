#pragma once
#include <stream.h>
#include <nlohmann/json.hpp>
#include <optional>

namespace cast_status {
// A watch is opt-in and bound to one existing receiver. No launch, transport
// or volume methods. The receiver's certificate is retained for this watch.
class Monitor {
public:
    explicit Monitor(std::string host) : peer{std::move(host), {}, true} {}
    std::optional<nlohmann::json> read();

private:
    using Json = nlohmann::json;
    lan::Stream channel;
    lan::Peer peer;
    std::string buffer, application;
    int request{};
    void send(std::string_view target, std::string_view topic, const Json& payload);
    void connect(std::string_view target);
    Json status(std::string_view target, std::string_view topic, std::string_view expected);
    std::string frame();
};
} // namespace cast_status
