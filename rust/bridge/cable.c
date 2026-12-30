// ESP-EMU only. This adapter is excluded from every physical image.
// lwIP owns packet allocation, flow control and delivery to the IP stack.
#include "media_sdk.h"
#include <driver/uart.h>
#include <esp_event.h>
#include <esp_netif.h>
#include <esp_netif_net_stack.h>
#include <lwip/esp_netif_net_stack.h>
#include <lwip/netif.h>
#include <lwip/tcpip.h>
#include <mbedtls/private/hmac_drbg.h>
#include <psa/crypto.h>
#include <sys/time.h>
#include <stdlib.h>
#include <string.h>

#define PORT CONFIG_ESP_CONSOLE_UART_NUM
static esp_netif_t* station;
static mbedtls_hmac_drbg_context source;
static bool seeded;

bool media_emu_seed(const uint8_t* seed, size_t len) {
    if (len != 48 || psa_crypto_init() != PSA_SUCCESS)
        return false;
    mbedtls_hmac_drbg_init(&source);
    seeded = !mbedtls_hmac_drbg_seed_buf(&source, mbedtls_md_info_from_type(MBEDTLS_MD_SHA256), seed, len);
    return seeded;
}

void __real_esp_fill_random(void* destination, size_t length);
void __wrap_esp_fill_random(void* destination, size_t length) {
    if (!seeded) {
        __real_esp_fill_random(destination, length);
        return;
    }
    uint8_t* bytes = destination;
    while (length) {
        size_t count = length < 256 ? length : 256;
        if (mbedtls_hmac_drbg_random(&source, bytes, count))
            abort();
        length -= count;
        bytes += count;
    }
}

static esp_err_t transmit(void* ctx, void* buf, size_t n) {
    return media_emu_packet(buf, n) ? ESP_OK : ESP_ERR_INVALID_SIZE;
}
static err_t output(struct netif* iface, struct pbuf* packet, const ip4_addr_t* ip) {
    // Called exclusively by the TCP/IP task.
    static uint8_t frame[1500];
    if (packet->tot_len > sizeof(frame))
        return ERR_BUF;
    size_t n = pbuf_copy_partial(packet, frame, packet->tot_len, 0);
    return esp_netif_transmit(iface->state, frame, n) == ESP_OK ? ERR_OK : ERR_IF;
}
static err_t configure(struct netif* nic) {
    nic->name[0] = 'v';
    nic->name[1] = 'n';
    nic->mtu = 1500;
    nic->flags = NETIF_FLAG_BROADCAST | NETIF_FLAG_IGMP;
    nic->output = output;
    return ERR_OK;
}
static esp_err_t input(void* nic, void* buffer, size_t size, void* unused) {
    struct netif* net = nic;
    struct pbuf* packet = pbuf_alloc(PBUF_RAW, size, PBUF_RAM);
    if (!packet)
        return ESP_ERR_NO_MEM;
    if (pbuf_take(packet, buffer, size) != ERR_OK || net->input(packet, net) != ERR_OK) {
        pbuf_free(packet);
        return ESP_FAIL;
    }
    return ESP_OK;
}

void media_emu_receive(uint8_t* data, size_t size) {
    esp_netif_receive(station, data, size, NULL);
}
int32_t media_emu_uart(uint8_t* buf, size_t size) {
    if (uart_read_bytes(PORT, buf, 1, portMAX_DELAY) != 1)
        return -1;
    return 1 + uart_read_bytes(PORT, buf + 1, size - 1, 0);
}

bool media_emu_start(const uint8_t* address, const uint8_t* mask, const uint8_t* gateway, uint64_t epoch) {
    if (epoch) {
        struct timeval tv = {.tv_sec = epoch};
        settimeofday(&tv, NULL);
    }
    esp_netif_ip_info_t lease;
    memcpy(&lease.ip.addr, address, 4);
    memcpy(&lease.gw.addr, gateway, 4);
    memcpy(&lease.netmask.addr, mask, 4);
    if (esp_netif_init() || esp_event_loop_create_default())
        return false;
    const esp_netif_inherent_config_t base = {.if_key = "WIFI_STA_DEF",
                                              .if_desc = "virtual",
                                              .route_prio = 100,
                                              .flags = ESP_NETIF_FLAG_AUTOUP,
                                              .ip_info = &lease};
    const esp_netif_driver_ifconfig_t driver = {.handle = &station, .transmit = transmit};
    const esp_netif_netstack_config_t stack = {.lwip = {.init_fn = configure, .input_fn = input}};
    esp_netif_config_t config = {.base = &base, .driver = &driver, .stack = &stack};
    station = esp_netif_new(&config);
    if (!station)
        return false;
    esp_netif_action_start(station, NULL, 0, NULL);
    // The virtual gateway is also the resolver. The host adapter only
    // returns addresses that the emulator is allowed to reach.
    esp_netif_dns_info_t dns = {0};
    dns.ip.type = ESP_IPADDR_TYPE_V4;
    dns.ip.u_addr.ip4 = lease.gw;
    if (esp_netif_set_dns_info(station, ESP_NETIF_DNS_MAIN, &dns))
        return false;
    return !uart_driver_install(PORT, 512, 0, 0, NULL, 0) && !uart_set_rx_full_threshold(PORT, 1) &&
           esp_netif_is_netif_up(station);
}
