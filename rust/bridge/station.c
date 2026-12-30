// esp_wifi stores its configuration by value. Keep the driver in RAM-only
// mode because the application has its own authenticated storage.
#include "media_sdk.h"
#include <esp_event.h>
#include <esp_netif.h>
#include <esp_wifi.h>
#include <knob_wireless.h>
#include <mbedtls/platform_util.h>
#include <string.h>

// esp_event_handler_t fixes both pointer types.
// cppcheck-suppress constParameterCallback
static void lost(void* ctx, esp_event_base_t base, int32_t id, void* event) {
    media_wifi_lost();
}

bool media_wifi_start(const uint8_t* ssid, size_t sn, const uint8_t* pass, size_t pn) {
    wifi_config_t wifi = {0};
    if (sn > sizeof(wifi.sta.ssid) || pn >= sizeof(wifi.sta.password))
        return false;
    if (knob_wireless_init() || esp_netif_init() || esp_event_loop_create_default() ||
        !esp_netif_create_default_wifi_sta())
        return false;
    wifi_init_config_t config = WIFI_INIT_CONFIG_DEFAULT();
    config.nvs_enable = 0;
    if (esp_wifi_init(&config) ||
        esp_event_handler_register(WIFI_EVENT, WIFI_EVENT_STA_DISCONNECTED, lost, NULL) ||
        esp_wifi_set_storage(WIFI_STORAGE_RAM) || esp_wifi_set_mode(WIFI_MODE_STA))
        return false;
    memcpy(wifi.sta.ssid, ssid, sn);
    memcpy(wifi.sta.password, pass, pn);
    esp_err_t rc = esp_wifi_set_config(WIFI_IF_STA, &wifi);
    mbedtls_platform_zeroize(&wifi, sizeof(wifi));
    return !rc && esp_wifi_start() == ESP_OK;
}

bool media_wifi_read(char* name, uint8_t* ssid, uint8_t* address, uint8_t* mask, int32_t* rssi) {
    if (!esp_netif_get_nr_of_ifs())
        return false;
    esp_netif_t* sta = esp_netif_get_handle_from_ifkey("WIFI_STA_DEF");
    esp_netif_ip_info_t info;
    wifi_ap_record_t ap;
    if (!sta || !esp_netif_is_netif_up(sta) || esp_netif_get_netif_impl_name(sta, name) ||
        esp_netif_get_ip_info(sta, &info) || esp_wifi_sta_get_ap_info(&ap))
        return false;
    memcpy(ssid, ap.ssid, 32);
    memcpy(address, &info.ip.addr, 4);
    memcpy(mask, &info.netmask.addr, 4);
    *rssi = ap.rssi;
    return true;
}
