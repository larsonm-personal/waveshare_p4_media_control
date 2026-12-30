// Start only after a usable lease. Register the DHCP option before
// association. Neither path waits for wall time on the room thread.
#pragma once
#include <esp_netif.h>
#include <esp_netif_sntp.h>
#include <lwip/inet.h>

static inline esp_err_t prepare_network_clock(uint32_t address) {
    // lwIP retains the configured server name for later resynchronization.
    static char server[16];
    esp_ip4_addr_t ip = {.addr = htonl(address)};
    if (address && !esp_ip4addr_ntoa(&ip, server, sizeof(server)))
        return ESP_ERR_INVALID_ARG;
    esp_sntp_config_t cfg = ESP_NETIF_SNTP_DEFAULT_CONFIG(server);
    cfg.start = false;
    cfg.wait_for_sync = false;
    if (!address) {
        cfg.num_of_servers = 0;
        cfg.server_from_dhcp = true;
    }
    return esp_netif_sntp_init(&cfg);
}
