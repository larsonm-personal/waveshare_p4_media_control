#pragma once

#include <access.h>
#include <puck.h>
#include <cstdio>

namespace maintenance {
// Sample only while this page is visible. Reading status never starts a
// connection or opens the Webmin listener.
inline bool refreshNetwork(puck::Face& face, puck::Millis now) {
    static puck::Millis next = 0;
    if (face.view != puck::View::network || face.screen != puck::Screen::awake) {
        next = 0;
        return false;
    }
    if (now < next)
        return false;
    next = now + 3000;
    int rssi = 0;
    const auto station = local_admin::wifiStation(&rssi);
    auto& info = face.network.emplace();
    info.hint = "This firmware has no Webmin server";
    if (!station.interface.empty()) {
        const auto& ip = station.address;
        char address[16];
        std::snprintf(address, sizeof(address), "%u.%u.%u.%u", ip[0], ip[1], ip[2], ip[3]);
        info.ssid = station.ssid;
        info.ip = address;
        // Each RSSI threshold lights one more bar.
        info.bars = (rssi >= -85) + (rssi >= -75) + (rssi >= -65) + (rssi >= -55);
    }
    return true;
}
} // namespace maintenance
