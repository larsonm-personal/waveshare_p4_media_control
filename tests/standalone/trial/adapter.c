// Only linked by the isolated recovery target. The test CA has no
// authority for any other host. Its private key is never written.
#include "media_sdk.h"
#include "../../../rust/bridge/clock.h"
#include <esp_netif.h>
#include <string.h>

#if !defined(PUCK_NETWORK_TRIAL) || !defined(PUCK_EMULATOR) || defined(PUCK_BOARD_RELEASE)
#error "Recovery fixtures require the isolated ESP-EMU build"
#endif

extern const char _binary_trial_ca_pem_start[];
extern __typeof__(media_http_init) __real_media_http_init;

void* __wrap_media_http_init(const char* url, bool assistant, bool tls, const char* ca) {
    static const char origin[] = "https://ha.fixture.test:8123/";
    if (assistant && tls && strncmp(url, origin, sizeof(origin) - 1) == 0)
        ca = _binary_trial_ca_pem_start;
    return __real_media_http_init(url, assistant, tls, ca);
}

bool media_trial_lease(uint8_t host, uint8_t mask) {
    esp_netif_t* nic = esp_netif_get_handle_from_ifkey("WIFI_STA_DEF");
    esp_netif_ip_info_t lease;
    if (!nic || esp_netif_get_ip_info(nic, &lease))
        return false;
    const uint8_t address[] = {192, 0, 2, host};
    const uint8_t subnet[] = {255, 255, 255, mask};
    if (!memcmp(&lease.ip.addr, address, 4) && !memcmp(&lease.netmask.addr, subnet, 4))
        return true;
    memcpy(&lease.ip.addr, address, 4);
    memcpy(&lease.netmask.addr, subnet, 4);
    return esp_netif_set_ip_info(nic, &lease) == ESP_OK;
}

bool media_trial_time(void) {
    return prepare_network_clock(0xc0000201U) == ESP_OK && esp_netif_sntp_start() == ESP_OK;
}
