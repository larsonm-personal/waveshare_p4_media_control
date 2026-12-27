#include "station.h"
#include "settings/setup.h"
#include <atomic>
#include <cstdio>

namespace ota_trial::station {
namespace {
enum class Link { up, lost, joining, guest, moved };
// The HTTPS task samples the station. Only the LVGL task changes it.
std::atomic<Link> link{Link::up};
puck::Millis joinedAt = 0;

void change(sim::DemoDial& dial, Link next, puck::Millis now) {
    link = next;
    dial.worker.setConnected(next == Link::up, now);
    const char* status = next == Link::up        ? "online"
                         : next == Link::joining ? "joining"
                         : next == Link::guest   ? "guest"
                         : next == Link::moved   ? "subnet"
                                                 : "noip";
    std::printf("OTA station %s\n", status);
}
} // namespace

local_admin::Station current() {
    const auto value = link.load();
    if (value == Link::lost || value == Link::joining)
        return {};
    local_admin::Station station{"st1",
                                 maintenance::setup::configured() ? maintenance::setup::network()
                                                                  : "Puck test network",
                                 {192, 0, 2, 161},
                                 {255, 255, 255, 224}};
    if (value == Link::guest)
        station.ssid = "Guest";
    if (value == Link::moved)
        station.address = {192, 0, 2, 65}; // Same SSID, different /27.
    return station;
}

void reconnect(sim::DemoDial& dial, puck::Millis now) {
    if (link != Link::up)
        change(dial, Link::up, now);
}

bool interrupt(sim::DemoDial& dial, std::string_view event, puck::Millis now) {
    if (event == "switchwifi")
        change(dial, Link::guest, now);
    else if (event == "noip")
        change(dial, Link::lost, now);
    else if (event == "subnet")
        change(dial, Link::moved, now);
    else
        return false;
    return true;
}

bool roomEvent(sim::DemoDial& dial, std::string_view event, puck::Millis now) {
    if (event == "n") {
        change(dial, link == Link::up ? Link::lost : Link::up, now);
    } else if (event == "rejoin") {
        joinedAt = now + 3000;
        change(dial, Link::joining, now);
    } else if (event == "outlets") {
        const bool online = !dial.devices.switchServiceOnline();
        dial.devices.setSwitchServiceOnline(online);
        std::printf("OTA switches %s\n", online ? "online" : "offline");
    } else {
        if (link == Link::joining && now >= joinedAt)
            reconnect(dial, now);
        return false;
    }
    return true;
}
} // namespace ota_trial::station
