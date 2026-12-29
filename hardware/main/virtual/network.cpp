// ESP-EMU point-to-point IPv4 interface. lwIP owns TCP, retransmission
// and timeouts. The serial link carries complete IP packets and flow control.
#include "netif.h"
#ifdef PUCK_TIMING
#include "room/timing.h"
#endif
#include <esp_event.h>
#include <esp_netif.h>
#include <esp_netif_net_stack.h>
#include <lwip/esp_netif_net_stack.h>
#include <freertos/FreeRTOS.h>
#include <freertos/task.h>
#include <lwip/netif.h>
#include <lwip/tcpip.h>
#include <atomic>
#include <cstdio>
#include <cstdlib>
#include <driver/uart.h>

namespace virtual_lan {
namespace {
constexpr unsigned mtu = 1500;
constexpr auto port = static_cast<uart_port_t>(CONFIG_ESP_CONSOLE_UART_NUM);
esp_netif_t* station{};
std::atomic<int> status{};
constexpr char digits[] = "0123456789abcdef";

esp_err_t transmit(const void* buffer, size_t size) {
    if (size > mtu)
        return ESP_ERR_INVALID_SIZE;
#ifdef PUCK_TIMING
    live_room::timing::packet(buffer, size);
#endif
    // Only the TCP/IP task calls this. Keep the line off its small stack.
    static char line[2 * mtu + 1];
    auto* data = static_cast<const unsigned char*>(buffer);
    for (unsigned i = 0; i < size; ++i) {
        line[2 * i] = digits[data[i] >> 4];
        line[2 * i + 1] = digits[data[i] & 15];
    }
    line[2 * size] = 0;
    std::printf("IP %s\n", line);
    return ESP_OK;
}

err_t configure(netif* nic) {
    nic->name[0] = 'v';
    nic->name[1] = 'n';
    nic->mtu = mtu;
    nic->flags = NETIF_FLAG_BROADCAST | NETIF_FLAG_IGMP;
    nic->output = [](netif* iface, pbuf* packet, const ip4_addr_t*) -> err_t {
        static uint8_t frame[mtu];
        if (packet->tot_len > mtu)
            return ERR_BUF;
        auto size = pbuf_copy_partial(packet, frame, packet->tot_len, 0);
        return esp_netif_transmit(static_cast<esp_netif_t*>(iface->state), frame, size) == ESP_OK ? ERR_OK
                                                                                                  : ERR_IF;
    };
    return ERR_OK;
}

esp_err_t input(void* nic, void* buffer, size_t size, void*) {
    auto* net = static_cast<netif*>(nic);
    auto* packet = pbuf_alloc(PBUF_RAW, size, PBUF_RAM);
    if (!packet)
        return ESP_ERR_NO_MEM;
    if (pbuf_take(packet, buffer, size) != ERR_OK || net->input(packet, net) != ERR_OK) {
        pbuf_free(packet);
        return ESP_FAIL;
    }
    return ESP_OK;
}

void receive(void*) {
    static unsigned char data[mtu];
    unsigned size = 0;
    int high = -1;
    // Each line starts with '+' (more) or '=' (last). One line per
    // acknowledgement keeps the emulated UART's 128 byte FIFO bounded.
    char prefix = 0;
    char fragment[128];
    int next = 0, end = 0;
    for (;;) {
        if (next == end) {
            // Block only for the first byte. A short last fragment must not
            // wait for bytes from a packet we have yet to acknowledge.
            if (uart_read_bytes(port, fragment, 1, portMAX_DELAY) != 1)
                std::abort();
            const auto extra = uart_read_bytes(port, fragment + 1, sizeof(fragment) - 1, 0);
            if (extra < 0)
                std::abort();
            next = 0;
            end = 1 + extra;
        }
        const char c = fragment[next++];
        if (c == '\r')
            continue;
        if (c == '\n') {
            if (prefix == '!' || prefix == '?')
                status = prefix == '!' ? 1 : -1;
            else if (prefix == '=' && size && high < 0) {
                esp_netif_receive(station, data, size, nullptr);
            }
            if (prefix != '+')
                size = 0;
            prefix = 0;
            high = -1;
            std::puts("IP ready");
        } else if (!prefix) {
            prefix = c;
        } else {
            const int digit = c >= '0' && c <= '9' ? c - '0' : c - 'a' + 10;
            if (digit < 0 || digit > 15 || size == mtu)
                std::abort(); // The test harness sent a malformed frame.
            if (high < 0)
                high = digit;
            else {
                data[size++] = (high << 4) | digit;
                high = -1;
            }
        }
    }
}
} // namespace

// A virtual disk write uses DMA into the host from an immutable buffer.
// Hold it until ESP-EMU has copied it. The UART carries only the descriptor.
bool transfer(const void* source, size_t bytes) {
    status = 0;
    std::printf("MEDIA %p %u\n", source, unsigned(bytes));
    for (unsigned i = 0; i < 200 && !status; ++i)
        vTaskDelay(1);
    return status > 0;
}

void startNetwork(const char* ip, unsigned prefix, const char* gateway) {
    esp_netif_ip_info_t lease{};
    if (!prefix || prefix > 30 || esp_netif_str_to_ip4(ip, &lease.ip) != ESP_OK ||
        esp_netif_str_to_ip4(gateway, &lease.gw) != ESP_OK)
        std::abort();
    lease.netmask.addr = lwip_htonl(0xffffffffU << (32 - prefix));
    ESP_ERROR_CHECK(esp_netif_init());
    ESP_ERROR_CHECK(esp_event_loop_create_default());
    // Give IDF's mDNS client the same station it sees on the board. The
    // virtual link starts at IPv4, so neither ARP nor DHCP is needed.
    esp_netif_inherent_config_t base{};
    base.if_key = "WIFI_STA_DEF";
    base.if_desc = "virtual";
    base.route_prio = 100;
    base.flags = ESP_NETIF_FLAG_AUTOUP;
    base.ip_info = &lease;
    esp_netif_driver_ifconfig_t driver{};
    driver.handle = &station;
    driver.transmit = [](void*, void* buffer, size_t size) { return transmit(buffer, size); };
    esp_netif_netstack_config_t stack{.lwip = {.init_fn = configure, .input_fn = input}};
    esp_netif_config_t config{.base = &base, .driver = &driver, .stack = &stack};
    station = esp_netif_new(&config);
    if (!station)
        std::abort();
    esp_netif_action_start(station, nullptr, 0, nullptr);
    // Wake on a fragment rather than polling once per RTOS tick. The
    // virtual cable never sends the next fragment until this one is read.
    ESP_ERROR_CHECK(uart_driver_install(port, 512, 0, 0, nullptr, 0));
    ESP_ERROR_CHECK(uart_set_rx_full_threshold(port, 1));
    if (!esp_netif_is_netif_up(station) ||
        xTaskCreate(receive, "net-in", 4096, nullptr, 4, nullptr) != pdPASS)
        std::abort();
    std::puts("IP ready");
}
} // namespace virtual_lan
