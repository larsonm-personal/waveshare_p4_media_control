// Only the virtual board has an extra 2 MiB boot window. The persistent
// partitions have the same offsets and contents as the physical device.
#include "room/media.h"
#include "storage/wheel_record.h"
#include "remote_store/handset_digest.h"
#include "netif.h"
#include "entropy.h"
#include <esp_flash.h>
#include <sys/time.h>
#include <lwip/sockets.h>
#include <nlohmann/json.hpp>
#include <cstring>
#include <cstdio>
#include <stdexcept>

namespace live_room {
namespace {
constexpr char pendingKey[] = "usb_unwritten";
constexpr unsigned capacity = 2 * 1024 * 1024, offset = 32 * 1024 * 1024 - capacity;
void append(std::string& data, const std::string& bytes) {
    const uint32_t size = bytes.size();
    data.append(reinterpret_cast<const char*>(&size), sizeof(size));
    data += bytes;
}
std::string next(std::string_view& data) {
    uint32_t n;
    if (data.size() < sizeof(n))
        throw std::invalid_argument("Short virtual disk");
    std::memcpy(&n, data.data(), sizeof(n));
    data.remove_prefix(sizeof(n));
    if (n > data.size())
        throw std::invalid_argument("Short virtual file");
    std::string value(data.substr(0, n));
    data.remove_prefix(n);
    return value;
}
} // namespace

bool Media::mount() {
    uint32_t size{};
    if (esp_flash_read(nullptr, &size, offset, sizeof(size)) != ESP_OK || size > capacity - sizeof(size))
        return false;
    std::string bytes(size, 0);
    if (esp_flash_read(nullptr, bytes.data(), offset + sizeof(size), size) != ESP_OK)
        return false;
    std::string_view data(bytes);
    auto wifi = nlohmann::json::parse(next(data));
    const auto noise = next(data);
    if (!virtualEntropy(noise))
        return false;
    const auto entropy = next(data);
    if (entropy.size() != random.size())
        return false;
    std::memcpy(random.data(), entropy.data(), random.size());
    while (!data.empty()) {
        auto name = next(data);
        files.emplace(std::move(name), next(data));
    }
    // Only the virtual board auto-reads a mounted drive at boot. Never
    // re-import the exact stale bytes of a failed firmware export. A file
    // edited in the meantime is a fresh proposal for normal validation.
    std::string pending;
    if (!wheel_record::readRecord(pending, pendingKey))
        return false;
    if (!pending.empty()) {
        const auto entries = nlohmann::json::parse(pending, nullptr, false);
        if (!entries.is_object())
            return false;
        for (const auto& pair : wheel_files::pairs) {
            if (!entries.contains(pair.live))
                continue;
            const auto old = files.find(pair.live);
            if (old != files.end() && entries.at(pair.live) == remote_store::checksum(old->second)) {
                stale.emplace(pair.live, entries.at(pair.live).get<std::string>());
                files.erase(
                    old); // Only the in-memory mount. The drive stays intact until a successful write.
            }
        }
        if (entries.size() != stale.size())
            rememberFailures({}, false);
    }
    if (wifi.contains("epoch")) {
        const timeval time{wifi.at("epoch").get<time_t>(), 0};
        settimeofday(&time, nullptr);
    }
    const auto ip = wifi.at("ip").get<std::string>();
    const auto prefix = wifi.at("prefix").get<unsigned>();
    const auto peer = wifi.at("gateway").get<std::string>();
    if (prefix < 8 || prefix > 30 || inet_pton(AF_INET, ip.c_str(), station.address.data()) != 1)
        return false;
    const auto mask = htonl(0xffffffffU << (32 - prefix));
    std::memcpy(station.mask.data(), &mask, sizeof(mask));
    station.ssid = wifi.at("ssid").get<std::string>();
    station.interface = "wifi";
    if (wifi.contains("bars") && wifi.at("bars").is_number_integer())
        bars = wifi.at("bars").get<int>();
    virtual_lan::startNetwork(ip.c_str(), prefix, peer.c_str());
    return true;
}
void Media::rememberFailures(const Files& changes, bool failed) {
    bool changed = changes.empty();
    for (const auto& pair : wheel_files::pairs) {
        if (!changes.contains(pair.live))
            continue;
        if (!failed)
            changed |= stale.erase(pair.live) != 0;
        else if (const auto old = files.find(pair.live); old != files.end()) {
            stale[pair.live] = remote_store::checksum(old->second);
            changed = true;
        }
    }
    if (!changed)
        return;
    auto handle = nvs::open_nvs_handle(wheel_record::space, NVS_READWRITE);
    const auto pending = nlohmann::json(stale).dump();
    if (!handle || handle->set_blob(pendingKey, pending.data(), pending.size()) != ESP_OK ||
        handle->commit() != ESP_OK)
        throw std::runtime_error("Cannot save virtual USB status");
}

bool Media::publish(const Files& changes) {
    if (changes.empty())
        return true;
    std::string bytes;
    for (const auto& [name, value] : changes) {
        append(bytes, name);
        append(bytes, value);
    }
    const bool failed = bytes.size() > capacity || !virtual_lan::transfer(bytes.data(), bytes.size());
    if (failed || !stale.empty())
        rememberFailures(changes, failed);
    if (failed)
        return false;
    for (const auto& [name, value] : changes)
        files[name] = value;
    return true;
}
void Media::sync() {
    std::puts("FLASH sync");
}
} // namespace live_room
