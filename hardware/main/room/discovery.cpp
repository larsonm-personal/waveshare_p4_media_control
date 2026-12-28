#include "equipment.h"
#include <denon/esp_idf.h>
#include <ha_discovery.h>
#include <esp_netif.h>
#include <lwip/sockets.h>
#include <mdns.h>
#include <algorithm>
#include <cctype>
#include <set>
#include <unistd.h>

namespace live_room {
namespace {
using Nearby = std::function<bool(const std::string&)>;
struct Results {
    Json devices = Json::array(), failed = Json::array();
    void add(const std::string& device, const std::string& host, std::string name) {
        if (std::any_of(devices.begin(), devices.end(), [&](const Json& row) {
                return row.at("device") == device && row.at("host") == host;
            }))
            return;
        devices.push_back({{"device", device}, {"host", host}, {"name", std::move(name)}});
    }
};
class Search final : public Driver {
public:
    explicit Search(Nearby allowed) : nearby(std::move(allowed)) {}
    void reset(const Json&) override {}
    unsigned period() const override { return 0; }
    Response run(const Job& job, Observation&) override {
        Response reply;
        if (job.op != Op::discover)
            return reply;
        const auto kind = job.data.at("device").get<std::string>();
        auto want = [&](const char* name) { return kind == "all" || kind == name; };
        Results result;
        if (want("tv") || want("denon"))
            ssdp(result, want("tv"), want("denon"));
        if (want("shield") && !cancelled())
            android(result);
        if (want("home_assistant") && !cancelled()) {
            auto servers = ha_discovery::search();
            if (!servers)
                result.failed.push_back("home_assistant");
            else
                for (auto& server : *servers)
                    result.devices.push_back(
                        {{"device", "home_assistant"}, {"name", server.name}, {"origin", server.origin}});
        }
        reply.value = {{"devices", std::move(result.devices)}, {"failed", std::move(result.failed)}};
        return reply;
    }

private:
    Nearby nearby;
    void android(Results& result) {
        mdns_result_t* first = nullptr;
        if (mdns_init() != ESP_OK || mdns_query_ptr("_androidtvremote2", "_tcp", 1500, 8, &first) != ESP_OK) {
            result.failed.push_back("shield");
            return;
        }
        std::unique_ptr<mdns_result_t, decltype(&mdns_query_results_free)> cleanup(first,
                                                                                   mdns_query_results_free);
        auto* station = esp_netif_get_handle_from_ifkey("WIFI_STA_DEF");
        for (auto* entry = first; entry; entry = entry->next) {
            if (entry->esp_netif != station || entry->port != 6466)
                continue;
            for (auto* address = entry->addr; address; address = address->next) {
                if (address->addr.type != ESP_IPADDR_TYPE_V4)
                    continue;
                char host[INET_ADDRSTRLEN];
                esp_ip4addr_ntoa(&address->addr.u_addr.ip4, host, sizeof(host));
                if (nearby(host))
                    result.add("shield", host, entry->instance_name ? entry->instance_name : "Android TV");
            }
        }
    }

    // Ask only for relevant UPnP service types. Never follow a LOCATION
    // URL supplied in a response. A speaker can advertise the same HEOS
    // service as an AVR, so verify its model at the sender's own address.
    void ssdp(Results& result, bool tv, bool denon) {
        const int fd = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP);
        sockaddr_in group{};
        group.sin_family = AF_INET;
        group.sin_port = htons(1900);
        inet_pton(AF_INET, "239.255.255.250", &group.sin_addr);
        auto ask = [&](const char* service) {
            std::string query = "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\n"
                                "MAN: \"ssdp:discover\"\r\nMX: 2\r\nST: ";
            query += service;
            query += "\r\n\r\n";
            return fd >= 0 && sendto(fd, query.data(), query.size(), 0, reinterpret_cast<sockaddr*>(&group),
                                     sizeof(group)) == int(query.size());
        };
        if (tv && !ask("urn:lge-com:service:webos-second-screen:1"))
            result.failed.push_back("tv");
        if (denon && !ask("urn:schemas-denon-com:device:AiosDevice:1"))
            result.failed.push_back("denon");
        if (fd < 0)
            return;
        ask("urn:schemas-upnp-org:device:MediaRenderer:1");
        timeval timeout{0, 200000};
        setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &timeout, sizeof(timeout));
        std::set<std::string> found;
        const auto until = nowMs() + 2500;
        while (!cancelled() && nowMs() < until) {
            char data[1500], ip[INET_ADDRSTRLEN];
            sockaddr_in from{};
            socklen_t len = sizeof(from);
            int bytes = recvfrom(fd, data, sizeof(data), 0, reinterpret_cast<sockaddr*>(&from), &len);
            if (bytes <= 0 || !inet_ntop(AF_INET, &from.sin_addr, ip, sizeof(ip)) || !nearby(ip))
                continue;
            std::string line(data, bytes);
            std::ranges::transform(line, line.begin(), [](unsigned char c) { return std::tolower(c); });
            if (!line.starts_with("http/1.1 200"))
                continue;
            if (tv && (line.contains("lge-com") || line.contains("webos") || line.contains("lg tv") ||
                       line.contains("lg smart")))
                result.add("tv", ip, "LG webOS");
            if (denon && line.contains("denon") && found.size() < 8)
                found.insert(ip);
        }
        close(fd);
        for (const auto& host : found) {
            if (cancelled())
                return;
            auto model = denon::EspReader::probeModel(host);
            if (!model || model->size() < 3 || model->size() > 48 ||
                model->find_first_not_of(
                    "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 -") != std::string::npos)
                continue;
            result.add("denon", host, *model);
            result.devices.back()["model"] = *model;
        }
    }
};
} // namespace

std::unique_ptr<Driver> discoveryDriver(std::function<bool(const std::string&)> nearby) {
    return std::make_unique<Search>(std::move(nearby));
}
} // namespace live_room
