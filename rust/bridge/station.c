// esp_wifi stores its configuration by value. Keep the driver in RAM-only
// mode because the application has its own authenticated storage.
#include "media_sdk.h"
#include <esp_event.h>
#include <esp_netif.h>
#include <esp_wifi.h>
#include <esp_wifi_default.h>
#ifdef PUCK_BOARD_RELEASE
#include "clock.h"
#if !defined(CONFIG_LWIP_DHCP_GET_NTP_SRV)
#error "Enable PUCK_ROOM_CLOCK in menuconfig before building the room."
#endif
#endif
#include <knob_wireless.h>
#include <mbedtls/platform_util.h>
#include <string.h>

// The only date-dependent client is HTTPS. Do not wait for a clock in
// the room loop or use wall time for any control or retry deadline.
#ifdef PUCK_BOARD_RELEASE
static bool clock_ready;
static uint32_t time_server;
static void prepare_clock(void) {
    if (clock_ready)
        return;
    clock_ready = prepare_network_clock(time_server) == ESP_OK;
}

bool media_wifi_clock(void) {
    prepare_clock();
    return clock_ready && esp_netif_sntp_start() == ESP_OK;
}
#endif

// esp_event_handler_t fixes both pointer types.
// cppcheck-suppress constParameterCallback
static void lost(void* ctx, esp_event_base_t base, int32_t id, void* event) {
    media_wifi_lost();
}

bool media_wifi_start(const uint8_t* ssid, size_t sn, const uint8_t* pass, size_t pn, uint32_t clock) {
    wifi_config_t wifi = {0};
    if (sn > sizeof(wifi.sta.ssid) || pn >= sizeof(wifi.sta.password))
        return false;
    // These are process-lifetime SDK resources. Only the room calls this
    // function. Resume after the last successful step on a transient error.
    static enum { BOARD, NETIF, EVENTS, STATION, HANDLERS, DRIVER, CALLBACK, READY } step;
    if (step == BOARD) {
        if (knob_wireless_init())
            return false;
        step = NETIF;
    }
    if (step == NETIF) {
        if (esp_netif_init())
            return false;
        step = EVENTS;
    }
    if (step == EVENTS) {
        esp_err_t result = esp_event_loop_create_default();
        if (result != ESP_OK && result != ESP_ERR_INVALID_STATE)
            return false;
        step = STATION;
    }
    if (step == STATION) {
        // The SDK convenience helper aborts on allocation or setup failure.
        esp_netif_config_t cfg = ESP_NETIF_DEFAULT_WIFI_STA();
        esp_netif_t* sta = esp_netif_new(&cfg);
        if (!sta)
            return false;
        if (esp_netif_attach_wifi_station(sta)) {
            esp_netif_destroy_default_wifi(sta);
            return false;
        }
        step = HANDLERS;
    }
    if (step == HANDLERS) {
        if (esp_wifi_set_default_wifi_sta_handlers())
            return false;
#ifdef PUCK_BOARD_RELEASE
        // Register for the DHCP option before the first association.
        time_server = clock;
        prepare_clock();
#endif
        step = DRIVER;
    }
    if (step == DRIVER) {
        wifi_init_config_t config = WIFI_INIT_CONFIG_DEFAULT();
        config.nvs_enable = 0;
        if (esp_wifi_init(&config))
            return false;
        step = CALLBACK;
    }
    if (step == CALLBACK) {
        if (esp_event_handler_register(WIFI_EVENT, WIFI_EVENT_STA_DISCONNECTED, lost, NULL))
            return false;
        step = READY;
    }
    if (esp_wifi_set_storage(WIFI_STORAGE_RAM) || esp_wifi_set_mode(WIFI_MODE_STA))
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
    if (!sta || esp_netif_get_netif_impl_name(sta, name) || esp_wifi_sta_get_ap_info(&ap))
        return false;
    // The network identity can arrive before the DHCP lease.
    if (!esp_netif_is_netif_up(sta) || esp_netif_get_ip_info(sta, &info))
        memset(&info, 0, sizeof(info));
    memcpy(ssid, ap.ssid, 32);
    memcpy(address, &info.ip.addr, 4);
    memcpy(mask, &info.netmask.addr, 4);
    *rssi = ap.rssi;
    return true;
}
