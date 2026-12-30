// A virtual receive/transmit adapter. IDF owns the link and timer,
// lwIP owns each receive buffer, and Rust supplies the DNS packets.
#include "media_sdk.h"
#include <esp_netif.h>
#include <esp_timer.h>
#include <stdlib.h>
#include <string.h>

static esp_netif_t* link;
static esp_timer_handle_t timer;
// esp_timer_cb_t fixes the context type.
// cppcheck-suppress constParameterCallback
static void answer(void* unused) {
    media_mdns_answer();
}
static void release(void* unused, void* buffer) {
    free(buffer);
}
static esp_err_t transmit(void* unused, void* packet, size_t size) {
    if (media_mdns_question(packet, size) && !esp_timer_is_active(timer))
        esp_timer_start_once(timer, 350000);
    return ESP_OK;
}
bool media_virtual_station(const uint8_t* ip, const uint8_t* mask) {
    if (link)
        return esp_netif_is_netif_up(link);
    esp_timer_create_args_t args = {.callback = answer, .name = "ha_reply"};
    if (esp_timer_create(&args, &timer) != ESP_OK)
        return false;
    esp_netif_ip_info_t lease = {0};
    memcpy(&lease.ip.addr, ip, 4);
    memcpy(&lease.netmask.addr, mask, 4);
    esp_netif_inherent_config_t base = ESP_NETIF_INHERENT_DEFAULT_ETH();
    base.flags = 0;
    base.if_key = "WIFI_STA_DEF";
    base.ip_info = &lease;
    base.mac[0] = 2;
    base.mac[5] = ip[3];
    esp_netif_driver_ifconfig_t driver = {
        .handle = &link, .transmit = transmit, .driver_free_rx_buffer = release};
    const esp_netif_config_t config = {&base, &driver, ESP_NETIF_NETSTACK_DEFAULT_ETH};
    link = esp_netif_new(&config);
    if (!link)
        return false;
    esp_netif_action_start(link, NULL, 0, NULL);
    esp_netif_action_connected(link, NULL, 0, NULL);
    return esp_netif_is_netif_up(link);
}
void media_virtual_receive(const uint8_t* data, size_t n) {
    void* copy = malloc(n);
    if (copy) {
        memcpy(copy, data, n);
        esp_netif_receive(link, copy, n, NULL);
    }
}
