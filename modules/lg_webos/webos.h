#pragma once
#include <websocket.h>
#include <nlohmann/json.hpp>
#include <chrono>
#include <functional>
#include <optional>

namespace webos {
using Json = nlohmann::json;
enum class Registration { connected, offline, rejected, cancelled };
enum class Delivery { unavailable, submitted, uncertain, unchanged, confirmed };

// One task owns both sockets. A caller may cancel a pending pairing, store
// the returned client key privately and publish only the public observation.
class Client {
public:
    Registration connect(lan::Peer host, const std::string& savedKey, const std::string& client,
                         const std::function<bool()>& cancelled = {});
    bool poll(int waitMs = 0);
    void close();
    bool connected() const { return control.connected() && !key.empty(); }
    const std::string& clientKey() const { return key; }
    const std::string& fingerprint() const { return peer.fingerprint; }
    Json observation() const;
    unsigned routeRevision() const { return revision; }
    Json keys() const;
    const Json& ports() const { return inputs; }
    Delivery press(std::string_view name);
    Delivery selectInput(const std::string& id);
    Json picture(const std::string& group);

private:
    using Clock = std::chrono::steady_clock;
    bool send(const std::string& id, const char* endpoint, bool subscribe = false,
              const Json& payload = Json::object());
    bool listen();
    bool update(const Json& message);
    bool activateInput(std::string_view url);
    bool on() const;
    std::string currentInput() const;
    lan::Peer peer;
    lan::WebSocket control, input;
    std::string key, model, power, app, sound;
    Json inputs = Json::object(), appPorts = Json::object();
    Clock::time_point nextPing{}, nextInput{};
    unsigned serial = 0, revision = 0;
    std::string collecting;
    Json settings;
};
} // namespace webos
