#include "ha_discovery.h"
#include <mdns.h>
#include <esp_netif.h>
#include <algorithm>
#include <memory>
#include <string_view>

namespace ha_discovery {
namespace {
std::string_view property(const mdns_result_t& result, std::string_view key) {
    for (size_t i = 0; i < result.txt_count; ++i) {
        const auto& item = result.txt[i];
        if (item.key && key == item.key && item.value)
            return {item.value, result.txt_value_len[i]};
    }
    return {};
}

void collect(std::vector<Server>& servers, const mdns_result_t& result, const esp_netif_ip_info_t& lease) {
    if (!result.port)
        return;
    auto label = property(result, "location_name");
    if (label.empty() && result.instance_name)
        label = result.instance_name;
    if (label.empty() || label.size() > 96)
        label = "Home Assistant";
    // A TXT URL may point outside the LAN. Use only its protocol hint.
    auto url = property(result, "internal_url");
    if (url.empty())
        url = property(result, "base_url");
    const bool tls = url.starts_with("https://") || (url.empty() && result.port == 443);
    for (auto* entry = result.addr; entry; entry = entry->next) {
        if (entry->addr.type != ESP_IPADDR_TYPE_V4)
            continue;
        const auto& ip = entry->addr.u_addr.ip4;
        const auto mask = lease.netmask.addr;
        if (!mask || (ip.addr & mask) != (lease.ip.addr & mask) || ip.addr == lease.ip.addr ||
            !(ip.addr & ~mask) || (ip.addr | mask) == UINT32_MAX)
            continue;
        char address[16];
        esp_ip4addr_ntoa(&ip, address, sizeof(address));
        std::string origin = tls ? "https://" : "http://";
        origin += std::string(address) + ":" + std::to_string(result.port);
        if (std::ranges::find(servers, origin, &Server::origin) == servers.end())
            servers.push_back({std::string(label), std::move(origin)});
    }
}
} // namespace

std::optional<std::vector<Server>> search() {
    auto* station = esp_netif_get_handle_from_ifkey("WIFI_STA_DEF");
    esp_netif_ip_info_t lease{};
    if (!station || !esp_netif_is_netif_up(station) || esp_netif_get_ip_info(station, &lease) != ESP_OK ||
        !lease.ip.addr || mdns_init() != ESP_OK)
        return std::nullopt;
    mdns_result_t* replies = nullptr;
    const auto status = mdns_query_ptr("_home-assistant", "_tcp", 1500, 8, &replies);
    std::unique_ptr<mdns_result_t, decltype(&mdns_query_results_free)> cleanup(replies,
                                                                               mdns_query_results_free);
    if (status != ESP_OK)
        return std::nullopt;
    std::vector<Server> servers;
    for (auto* item = replies; item; item = item->next)
        if (item->esp_netif == station)
            collect(servers, *item, lease);
    std::ranges::sort(servers, {}, &Server::origin);
    return servers;
}
} // namespace ha_discovery
