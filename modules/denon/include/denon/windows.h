#pragma once
#include "avr.h"

namespace denon {
// Blocking WinHTTP adapter. Use one owner per receiver.
class WindowsReceiver {
public:
    explicit WindowsReceiver(std::string host, std::string expectedModel, unsigned short port = 8080);
    Zone readZone();
    // Continue a fresh readZone() on this receiver. Recheck the zone after diagnostics.
    Reading readDetails(const Zone& before);
    Reading read() { return readDetails(readZone()); }
    Reading readFor(const Command& command);
    // One explicit request. Read again to verify the setting took effect.
    void send(const Command& command);
private:
    std::string host_, model_;
    unsigned short port_;
    bool identified_ = false;
};
} // namespace denon
