#pragma once
#include "avr.h"
#include <chrono>
#include <functional>

namespace denon {
// Blocking WinHTTP adapter. Use one owner per receiver.
class WindowsReceiver {
public:
    explicit WindowsReceiver(std::string host, std::string expectedModel, unsigned short port = 8080);
    Zone readZone();
    InputList readInputs(unsigned short menuPort = webControlPort) const;
    // Continue a fresh readZone() on this receiver. Recheck the zone after diagnostics.
    Reading readDetails(const Zone& before);
    Reading read() { return readDetails(readZone()); }
    Reading readFor(const Command& command);
    // Optional source check runs after model identification, immediately before the write.
    // onSent runs synchronously after dispatch of the command, before its reply.
    void send(const Command& command, const Zone* expectedSource = nullptr,
              const std::function<void()>& onSent = {}) const;
    // Re-identify and compare the main zone immediately before the write.
    // As on ESP-IDF, distinguish a failed guard from a lost reply.
    SendResult sendIfUnchanged(const Command& command, const Zone& expected,
                               std::chrono::steady_clock::time_point deadline);

private:
    std::string host_, model_;
    unsigned short port_;
    bool identified_ = false;
};
} // namespace denon
