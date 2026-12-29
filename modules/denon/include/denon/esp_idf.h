#pragma once
#include "avr.h"
#include <esp_http_client.h>
#include <chrono>
#include <functional>
#include <cstdint>

namespace denon {
// One blocking ESP-IDF client per receiver. Call from a single worker task.
class EspReader {
public:
    EspReader(std::string host, std::string expectedModel, uint16_t port = 8080);
    virtual ~EspReader();
    EspReader(const EspReader&) = delete;
    EspReader& operator=(const EspReader&) = delete;

    // Discovery reads the model only. Normal readers require an exact match.
    static std::optional<std::string> probeModel(const std::string& host);
    std::optional<Zone> readZone();
    InputList readInputs(uint16_t menuPort = webControlPort);
    // Pass the fresh zone from this reader. Returns the latest zone even if diagnostics failed.
    std::optional<Reading> readDetails(const Zone& before);
    std::optional<Reading> read();
    void reset(); // Drop the session on a network change or wake.

private:
    friend class EspReceiver;
    bool openClient();
    std::optional<std::string> identify();
    std::optional<std::string> request(const Query& query);
    std::optional<std::string> readReply();

    std::string host_, model_;
    uint16_t port_;
    esp_http_client_handle_t client_ = nullptr;
};

// Only callers that explicitly opt in to control need this interface.
class EspReceiver final : public EspReader {
public:
    using EspReader::EspReader;
    SendResult sendIfUnchanged(const Command& command, const Zone& expected,
                               std::chrono::steady_clock::time_point deadline,
                               const std::function<bool()>& cancelled = {},
                               const Signal* expectedSignal = nullptr);
};
} // namespace denon
