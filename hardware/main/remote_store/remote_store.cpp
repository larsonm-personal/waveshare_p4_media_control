#include "remote_store.h"
#include "records.h"
#include <esp_heap_caps.h>
#include <esp_timer.h>
#include <nlohmann/json.hpp>
#include <zlib.h>
#include <sstream>
#include <stdexcept>

namespace remote_store {
namespace {
using Json = nlohmann::json;
int selectedBank = -1;

Handset decode(std::string_view role, Json* stats, bool artwork = true) {
    const auto packed = record(role, selectedBank);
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
    if (!artwork)
        return result;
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

void useBank(int bank) {
    selectedBank = bank;
}

image_remote::Profile loadProfile(std::string_view role) {
    return decode(role, nullptr, false).profile;
}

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
