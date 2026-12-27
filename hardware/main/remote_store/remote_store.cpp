#include "remote_store.h"
#include <esp_heap_caps.h>
#include <esp_partition.h>
#include <esp_timer.h>
#include <nlohmann/json.hpp>
#include <zlib.h>
#include <cstring>
#include <sstream>
#include <stdexcept>

namespace remote_store {
namespace {
using Json = nlohmann::json;

void read(const esp_partition_t* part, size_t offset, void* destination, size_t size) {
    if (!part || esp_partition_read(part, offset, destination, size) != ESP_OK)
        throw std::runtime_error("Remote storage unavailable");
}

uint32_t word(std::string_view bytes, size_t at) {
    // P4 and the pack both use little endian. Records can be unaligned.
    uint32_t n;
    std::memcpy(&n, bytes.data() + at, sizeof(n));
    return n;
}

// The four lengths are in the slot order used by desktop/remotes/pack.py.
// Only touch the map and image for the device being opened.
std::string record(std::string_view role) {
    // The partition starts above the 24-bit cache window on the 32 MiB board.
    const auto* part =
        esp_partition_find_first(ESP_PARTITION_TYPE_DATA, ESP_PARTITION_SUBTYPE_ANY, "remotes");
    char header[20];
    read(part, 0, header, sizeof(header));
    const std::string_view bytes(header, sizeof(header));
    constexpr std::string_view roles[] = {"receiver", "tv", "disc", "shield"};
    size_t offset = sizeof(header);
    if (bytes.substr(0, 4) != "RMT2")
        throw std::runtime_error("No installed remote pack");
    for (size_t i = 0; i < std::size(roles); ++i) {
        const size_t length = word(bytes, 4 + i * 4);
        if (length > part->size - offset)
            throw std::runtime_error("Incomplete handset");
        if (roles[i] == role && length) {
            std::string payload(length, '\0');
            read(part, offset, payload.data(), payload.size());
            return payload;
        }
        offset += length;
    }
    throw std::runtime_error("No selected remote");
}

// RMT2 compresses the JSON and SVG together. The inner length is protected
// by the same zlib checksum as the two documents.
constexpr size_t maxMap = 64 * 1024;
constexpr size_t maxSvg = 128 * 1024;

std::string inflateRecord(std::string_view packed) {
    if (packed.size() <= 4)
        throw std::runtime_error("Missing handset header");
    const size_t length = word(packed, 0);
    if (length <= 4 || length > 4 + maxMap + maxSvg)
        throw std::runtime_error("Invalid handset size");
    packed.remove_prefix(4);
    std::string data(length, '\0');
    uLongf out = length;
    uLong in = packed.size();
    if (uncompress2(reinterpret_cast<Bytef*>(data.data()), &out,
                    reinterpret_cast<const Bytef*>(packed.data()), &in) != Z_OK ||
        out != length || in != packed.size())
        throw std::runtime_error("Cannot decode handset");
    return data;
}

Handset decode(std::string_view role, Json* stats) {
    const auto packed = record(role);
    const auto start = esp_timer_get_time();
    const auto data = inflateRecord(packed);
    const auto inflated = esp_timer_get_time();
    const size_t mapBytes = word(data, 0);
    if (!mapBytes || mapBytes > maxMap || mapBytes >= data.size() - 4 || data.size() - 4 - mapBytes > maxSvg)
        throw std::runtime_error("Invalid handset documents");
    Handset result;
    {
        std::istringstream input(data.substr(4, mapBytes));
        const auto doc = image_remote::readDocument(input);
        if (doc.at("device") != role)
            throw std::runtime_error("Wrong handset slot");
        result.profile = image_remote::parse(doc);
    }
    const auto decodedMap = esp_timer_get_time();
    const auto svg = std::string_view(data).substr(4 + mapBytes);
    result.artwork.reset(lv_svg_load_data(svg.data(), svg.size()));
    if (!result.artwork || result.artwork->type != LV_SVG_TAG_SVG)
        throw std::runtime_error("Invalid handset drawing");
    const auto finish = esp_timer_get_time();
    if (stats)
        *stats = {{"record_bytes", packed.size()},
                  {"inflate_us", inflated - start},
                  {"map_bytes", mapBytes},
                  {"map_us", decodedMap - inflated},
                  {"svg_bytes", svg.size()},
                  {"svg_us", finish - decodedMap},
                  {"svg_crc32", crc32(0, reinterpret_cast<const Bytef*>(svg.data()), svg.size())},
                  {"id", result.profile.id},
                  {"revision", result.profile.revision},
                  {"buttons", result.profile.buttons.size()}};
    return result;
}

// The firmware probe can check which vector elements the LVGL parser
// retained without sending the whole drawing back over the serial port.
size_t countNodes(const lv_svg_node_t* node, lv_svg_tag_t type) {
    size_t count = node->type == type ? 1 : 0;
    for (uint32_t i = 0; i < node->base.child_cnt; ++i)
        count += countNodes(LV_SVG_NODE_CHILD(node, i), type);
    return count;
}

struct HeapMonitor {
    HeapMonitor() {
        if (heap_caps_monitor_local_minimum_free_size_start() != ESP_OK)
            throw std::runtime_error("Heap monitor unavailable");
    }
    ~HeapMonitor() { heap_caps_monitor_local_minimum_free_size_stop(); }
};
} // namespace

Handset load(std::string_view role) {
    return decode(role, nullptr);
}

Json measure(std::string_view role) {
    Json stats;
    try {
        HeapMonitor monitor;
        const auto before = heap_caps_get_free_size(MALLOC_CAP_8BIT);
        const auto start = esp_timer_get_time();
        const auto handset = decode(role, &stats);
        const auto elapsed = esp_timer_get_time() - start;
        const auto minimum = heap_caps_get_minimum_free_size(MALLOC_CAP_8BIT);
        stats["polygons"] = countNodes(handset.artwork.get(), LV_SVG_TAG_POLYGON);
        stats["texts"] = countNodes(handset.artwork.get(), LV_SVG_TAG_TEXT);
        stats["load_us"] = elapsed;
        stats["peak_bytes"] = before > minimum ? before - minimum : 0;
    } catch (const std::exception&) {
        return {{"error", "Remote unavailable"}};
    }
    return stats;
}
} // namespace remote_store
