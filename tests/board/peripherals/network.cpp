#include "network.h"
#include "station.h"
#include "webmin/server.h"
#include "equipment/ha_fixture.h"
#include "settings/account.h"
#include <esp_event.h>
#include <esp_netif.h>
#include <sys/time.h>
#include <cstdio>

namespace maintenance::account {
ha_enrollment::Enrollment session(ota_trial::lan::testLookup);
}

namespace ota_trial::lan {
namespace {
extern const unsigned char cert[] asm("_binary_servercert_pem_start");
extern const unsigned char certEnd[] asm("_binary_servercert_pem_end");
extern const unsigned char key[] asm("_binary_prvtkey_pem_start");
extern const unsigned char keyEnd[] asm("_binary_prvtkey_pem_end");

std::atomic<Client> peer;

bool allowed(const local_admin::Subnet& management) {
    // Guest and admin share the first 24 bits. Only the DHCP /27 counts.
    constexpr uint8_t pc[] = {192, 0, 2, 162}, guest[] = {192, 0, 2, 7};
    constexpr uint8_t v6[] = {0x20, 1, 0xd, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 192, 0, 2, 162};
    constexpr uint8_t mapped[] = {0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 255, 192, 0, 2, 7};
    switch (peer.load()) {
    case Client::guest4:
        return management.allows(guest);
    case Client::guest6:
        return management.allows(v6);
    case Client::mappedGuest:
        return management.allows(mapped);
    default:
        return management.allows(pc);
    }
}

} // namespace
void simulatePeer(Client client) {
    peer = client;
}
bool prepareLoopback() {
    static bool ready = false;
    if (!ready) {
        if (esp_netif_init() != ESP_OK || esp_event_loop_create_default() != ESP_OK)
            return false;
        ready = true;
    }
    // Public SDK example certificates and test time only in ESP-EMU.
    const timeval date{1790000000, 0};
    return settimeofday(&date, nullptr) == 0;
}

bool open(const std::string& css) {
    using namespace maintenance;
    if (!prepareLoopback())
        return job.fail("Loopback unavailable");
    webmin::portal.station = station::current;
    webmin::portal.testPeer = allowed;
    local_admin::Credentials credentials;
    if (!credentials.set("Puck test network", "TEST2-TRJAL-ABCD3-45678") ||
        !webmin::open(credentials, {cert, certEnd}, {key, keyEnd}, css))
        return false;
    std::printf("OTA LAN opened on lo0\n");
    return true;
}
} // namespace ota_trial::lan
