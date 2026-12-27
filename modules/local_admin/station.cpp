#include "access.h"
#include <esp_netif.h>
#include <esp_wifi.h>
#include <cstring>

namespace local_admin {
// Use the station's live association, address and mask, never the default
// route, an AP interface, or a network named by the requesting browser.
Station wifiStation(int* rssi) {
    // The factory screen is available even before the network stack starts.
    if (esp_netif_get_nr_of_ifs() == 0)
        return {};
    auto* sta = esp_netif_get_handle_from_ifkey("WIFI_STA_DEF");
    esp_netif_ip_info_t info{};
    wifi_ap_record_t ap{};
    char name[8]{};
    if (!sta || !esp_netif_is_netif_up(sta) || esp_netif_get_netif_impl_name(sta, name) != ESP_OK ||
        esp_netif_get_ip_info(sta, &info) != ESP_OK || esp_wifi_sta_get_ap_info(&ap) != ESP_OK)
        return {};
    if (rssi)
        *rssi = ap.rssi;
    Station result{name, reinterpret_cast<const char*>(ap.ssid)};
    std::memcpy(result.address.data(), &info.ip.addr, 4);
    std::memcpy(result.mask.data(), &info.netmask.addr, 4);
    return result;
}
} // namespace local_admin
