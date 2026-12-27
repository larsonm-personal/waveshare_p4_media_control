#include "mdns_lan.h"
#include "station.h"
#include <esp_netif.h>
#include <esp_timer.h>
#include <lwip/inet_chksum.h>
#include <atomic>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <vector>

namespace ota_trial::lan {
namespace {
// An isolated Ethernet driver stands in for the station's link layer. Both
// the outgoing PTR question and incoming DNS-SD answers pass through lwIP.
esp_netif_t* link;
esp_timer_handle_t timer;
std::atomic<int> peers;
constexpr char service[] = "\x0f_home-assistant\x04_tcp\x05local";
using Bytes = std::vector<uint8_t>;

void word(Bytes& bytes, unsigned n) {
    bytes.push_back(n >> 8);
    bytes.push_back(n);
}
void label(Bytes& bytes, std::string_view value) {
    bytes.push_back(value.size());
    bytes.insert(bytes.end(), value.begin(), value.end());
}

void answer(uint8_t host, std::string_view name, unsigned port, std::string_view url) {
    // One PTR and four additional records. Use DNS compression for the
    // instance and target names, as a Home Assistant announcement would.
    Bytes dns{0, 0, 0x84, 0, 0, 0, 0, 1, 0, 0, 0, 4};
    dns.insert(dns.end(), service, service + sizeof(service));
    auto record = [&](unsigned type, size_t length) {
        word(dns, type);
        word(dns, 1);
        word(dns, 0);
        word(dns, 120);
        word(dns, length);
    };
    record(12, name.size() + 3);
    const auto instance = 0xc000 | dns.size();
    label(dns, name);
    word(dns, 0xc00c);
    word(dns, instance);
    record(33, 6 + name.size() + 8);
    word(dns, 0);
    word(dns, 0);
    word(dns, port);
    const auto target = 0xc000 | dns.size();
    label(dns, name);
    label(dns, "local");
    dns.push_back(0);
    word(dns, instance);
    constexpr std::string_view external = "base_url=https://public.example:443";
    record(16, external.size() + url.size() + 2);
    label(dns, external);
    label(dns, url);
    word(dns, target);
    record(1, 4);
    dns.insert(dns.end(), {192, 0, 2, host});
    // A second adapter is outside the station's /27 and must never be offered.
    word(dns, target);
    record(1, 4);
    dns.insert(dns.end(), {192, 0, 2, 7});

    Bytes frame{1, 0, 0x5e, 0, 0, 0xfb, 2, 0, 0, 0, 0, host, 8, 0, 0x45, 0};
    word(frame, 28 + dns.size());
    frame.insert(frame.end(), {0, 0, 0, 0, 255, 17, 0, 0, 192, 0, 2, host, 224, 0, 0, 251});
    const auto checksum = inet_chksum(frame.data() + 14, 20);
    std::memcpy(frame.data() + 24, &checksum, sizeof(checksum));
    word(frame, 5353);
    word(frame, 5353);
    word(frame, 8 + dns.size());
    word(frame, 0);
    frame.insert(frame.end(), dns.begin(), dns.end());
    // The Ethernet input path owns its receive buffer until lwIP releases it.
    if (auto* buffer = std::malloc(frame.size())) {
        std::memcpy(buffer, frame.data(), frame.size());
        esp_netif_receive(link, buffer, frame.size(), nullptr);
    }
}

void respond(void*) {
    const auto count = peers.load();
    if (count) {
        answer(163, "Cinema", 8444, "internal_url=https://cinema.local:8444");
        if (count == 2)
            answer(164, "Workshop", 8123, "internal_url=http://workshop.local:8123");
        std::puts("OTA mDNS reply");
    }
}

// esp_netif_driver_ifconfig_t requires a mutable buffer in its transmit callback.
// cppcheck-suppress constParameterCallback
esp_err_t transmit(void*, void* packet, size_t size) {
    const auto* bytes = static_cast<const uint8_t*>(packet);
    constexpr size_t question = 14 + 20 + 8 + 12;
    if (size >= question + sizeof(service) + 4 && bytes[23] == 17 &&
        !std::memcmp(bytes + question, service, sizeof(service)) &&
        bytes[question + sizeof(service) + 1] == 12) {
        std::puts("OTA mDNS query");
        if (peers && !esp_timer_is_active(timer))
            esp_timer_start_once(timer, 350000);
    }
    return ESP_OK;
}
} // namespace

bool prepareDiscovery(std::string_view mode) {
    peers = mode == "none" ? 0 : mode == "two" ? 2 : 1;
    if (link)
        return esp_netif_is_netif_up(link);
    esp_timer_create_args_t args{};
    args.callback = respond;
    args.name = "ha_reply";
    if (esp_timer_create(&args, &timer) != ESP_OK)
        return false;
    const auto sta = station::current();
    esp_netif_ip_info_t lease{};
    std::memcpy(&lease.ip.addr, sta.address.data(), 4);
    std::memcpy(&lease.netmask.addr, sta.mask.data(), 4);
    esp_netif_inherent_config_t base = ESP_NETIF_INHERENT_DEFAULT_ETH();
    base.flags = esp_netif_flags_t{};
    base.if_key = "WIFI_STA_DEF";
    base.ip_info = &lease;
    base.mac[0] = 2;
    base.mac[5] = sta.address[3];
    esp_netif_driver_ifconfig_t driver{};
    driver.handle = &link;
    driver.transmit = transmit;
    driver.driver_free_rx_buffer = [](void*, void* buffer) { std::free(buffer); };
    const esp_netif_config_t config{&base, &driver, ESP_NETIF_NETSTACK_DEFAULT_ETH};
    link = esp_netif_new(&config);
    if (!link)
        return false;
    esp_netif_action_start(link, nullptr, 0, nullptr);
    esp_netif_action_connected(link, nullptr, 0, nullptr);
    return esp_netif_is_netif_up(link);
}
} // namespace ota_trial::lan
