#include "remote_store.h"
#include "records.h"
#include "handset_digest.h"
#include <atomic>
#include <esp_heap_caps.h>
#include <esp_timer.h>
#include <nlohmann/json.hpp>
#include <zlib.h>
#include <sstream>
#include <stdexcept>

namespace remote_store {
namespace {
using Json = nlohmann::json;
// Low two bits encode bank + 1. The single storage owner publishes
// the bank and revision together, including the unbanked factory image.
std::atomic<uint32_t> active{};

struct Pair {
    std::string data;
    size_t length;
    explicit Pair(std::string_view packed) : data(inflateRecord(packed)), length(word(data, 0)) {
        if (!length || length > maxMap || length >= data.size() - 4 || data.size() - 4 - length > maxSvg)
            throw std::runtime_error("Invalid handset documents");
    }
    std::string_view svg() const { return std::string_view(data).substr(4 + length); }
    image_remote::Profile profile(std::string_view role) const {
        std::istringstream input(data.substr(4, length));
        const auto doc = image_remote::readDocument(input);
        if (doc.at("device") != role)
            throw std::runtime_error("Wrong handset slot");
        auto result = image_remote::parse(doc);
        if (checksum(svg()) != result.image.sha256)
            throw std::runtime_error("Drawing mismatch");
        return result;
    }
    Artwork drawing() const {
        const auto bytes = svg();
        Artwork result(lv_svg_load_data(bytes.data(), bytes.size()), lv_svg_node_delete);
        if (!result || result->type != LV_SVG_TAG_SVG)
            throw std::runtime_error("Invalid handset drawing");
        return result;
    }
};

std::string readSlot(std::string_view role, uint32_t epoch) {
    return record(role, int(epoch & 3) - 1);
}
void check(const Identity& source) {
    if (!source.current())
        throw std::runtime_error("Handset selection changed");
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
    const auto next = (active.load() & ~uint32_t{3}) + 4;
    if (!next || bank < -1 || bank > 1)
        throw std::runtime_error("Invalid handset selection");
    active.store(next + uint32_t(bank + 1));
}
bool Identity::current() const {
    return active.load() == epoch && !digest.empty();
}
Selection loadProfile(std::string_view role) {
    const auto epoch = active.load();
    const auto packed = readSlot(role, epoch);
    Selection result{Pair(packed).profile(role), {std::string(role), epoch, checksum(packed)}};
    check(result.source);
    return result;
}
Artwork artwork(const Identity& source) {
    check(source);
    const auto packed = readSlot(source.role, source.epoch);
    if (checksum(packed) != source.digest)
        throw std::runtime_error("Handset art changed");
    auto result = Pair(packed).drawing();
    check(source);
    return result;
}

Json measure(std::string_view role) {
    Json stats;
    try {
        HeapMonitor monitor;
        const auto before = heap_caps_get_free_size(MALLOC_CAP_8BIT);
        const auto start = esp_timer_get_time();
        const auto packed = readSlot(role, active.load());
        const auto loaded = esp_timer_get_time();
        const Pair pair(packed);
        const auto inflated = esp_timer_get_time();
        const auto profile = pair.profile(role);
        const auto decodedMap = esp_timer_get_time();
        const auto drawing = pair.drawing();
        const auto finish = esp_timer_get_time();
        const auto svg = pair.svg();
        stats = {{"record_bytes", packed.size()},
                 {"inflate_us", inflated - loaded},
                 {"map_bytes", pair.length},
                 {"map_us", decodedMap - inflated},
                 {"svg_bytes", svg.size()},
                 {"svg_us", finish - decodedMap},
                 {"svg_crc32", crc32(0, reinterpret_cast<const Bytef*>(svg.data()), svg.size())},
                 {"id", profile.id},
                 {"revision", profile.revision},
                 {"buttons", profile.buttons.size()}};
        const auto elapsed = esp_timer_get_time() - start;
        const auto minimum = heap_caps_get_minimum_free_size(MALLOC_CAP_8BIT);
        stats["polygons"] = countNodes(drawing.get(), LV_SVG_TAG_POLYGON);
        stats["texts"] = countNodes(drawing.get(), LV_SVG_TAG_TEXT);
        stats["load_us"] = elapsed;
        stats["peak_bytes"] = before > minimum ? before - minimum : 0;
    } catch (const std::exception&) {
        return {{"error", "Remote unavailable"}};
    }
    return stats;
}
} // namespace remote_store
