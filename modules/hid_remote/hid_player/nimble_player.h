#pragma once
#include <navigation_keys.h>
#include <host/ble_gap.h>

namespace media_keys {
// One input characteristic on a previously paired NimBLE connection.
// Use a fresh application link on reconnect, even if NimBLE reuses the handle.
class NimblePlayer {
public:
    NimblePlayer(Link link, uint16_t connection, uint16_t inputHandle, const ble_addr_t& savedIdentity,
                 std::uint8_t id = reportId)
        : token(link), connection(connection), input(inputHandle), identity(savedIdentity), id(id) {}

    // Forward GAP events and send reports in order, on the same task.
    void event(const ble_gap_event& gap);
    Link ready() const { return primed ? token : 0; }
    bool send(Report report) { return send(reportId, report.link, report.payload()); }
    bool send(NavigationReport report) { return send(navigationId, report.link, report.payload()); }

private:
    bool send(uint8_t report, Link destination, uint8_t value);
    bool trusted() const;
    bool notify(uint8_t payload) const;
    Link token;
    uint16_t connection, input;
    ble_addr_t identity;
    uint8_t id;
    bool subscribed = false;
    bool primed = false;
};
} // namespace media_keys
