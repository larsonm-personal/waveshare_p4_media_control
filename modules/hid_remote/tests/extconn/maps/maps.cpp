// Exercise the map used by both BLE roles against ESP-IDF and the puck's report decoder.
#include <clicker.h>
#include <esp_hid_common.h>
#include <examples/example_clicker.h>
#include <examples/example_keyboard.h>
#include <input_report.h>
#include <keyboard.h>
#include <navigation_keys.h>
#include <array>
#include <fstream>
#include <initializer_list>
#include <iostream>
#include <memory>
#include <stdexcept>

namespace {
using namespace media_keys;
using Map = std::unique_ptr<esp_hid_report_map_t, decltype(&esp_hid_free_report_map)>;

void check(bool ok, const char* message) {
    if (!ok)
        throw std::runtime_error(message);
}

Map parse(const uint8_t* data, size_t size) {
    Map map(esp_hid_parse_report_map(data, size), esp_hid_free_report_map);
    check(map && map->reports_len, "ESP-IDF found no reports");
    return map;
}

struct Input {
    unsigned id = 0;
    esp_hid_usage_t usage = ESP_HID_USAGE_GENERIC;
    unsigned bytes = 0;
};

void checkMap(const Map& map, std::initializer_list<Input> expected) {
    size_t count = 0;
    for (int i = 0; i < map->reports_len; ++i) {
        const auto& item = map->reports[i];
        if (item.protocol_mode != ESP_HID_PROTOCOL_MODE_REPORT)
            continue;
        check(count < expected.size(), "Unexpected report");
        const auto& want = expected.begin()[count++];
        check(item.report_type == ESP_HID_REPORT_TYPE_INPUT && item.report_id == want.id &&
                  item.usage == want.usage && item.value_len == want.bytes,
              "Wrong report ID, type, usage or length");
    }
    check(count == expected.size(), "Missing report");
}

void player() {
    checkMap(parse(reportMap, sizeof reportMap),
             {{1, ESP_HID_USAGE_CCONTROL, 1}, {2, ESP_HID_USAGE_CCONTROL, 1}});
    // Decode the outgoing bit positions independently by their Consumer page usages.
    uint8_t bits[2]{};
    auto target = hid::bitfield_ref(bits);
    hid::BoolFields fields;
    fields.target = &target;
    fields.mask = hid::FLAG_FIELD_CONST | hid::FLAG_FIELD_RELATIVE;
    for (int usage : {0xcd, 0xb5, 0xb6, 0x42, 0x43, 0x44, 0x45, 0x41, 0x224, 0x223})
        fields.usages.push_back({hid::PAGE_CONSUMER, static_cast<uint16_t>(usage), 0});
    hid::Collection control;
    control.type = hid::COLLECTION_TYPE_APPLICATION;
    control.usages = {{hid::PAGE_CONSUMER, hid::USAGE_CONSUMER_CONTROL, 0}};
    control.bools = {&fields};
    InputReport report;
    check(report.configure(&control, reportMap, sizeof reportMap), "Cannot decode puck map");
    auto receive = [&](uint8_t id, uint8_t value, unsigned expected) {
        check(report.parse(id, &value, 1), "Report rejected");
        check((bits[0] | (unsigned(bits[1]) << 8)) == expected, "Wrong advertised Consumer usage");
    };
    Router media;
    media.route(1);
    unsigned bit = 1;
    for (Key key : {Key::playPause, Key::next, Key::previous}) {
        const auto tap = media.tap(key);
        receive(reportId, tap[0].payload(), bit);
        receive(reportId, tap[1].payload(), 0);
        bit <<= 1;
    }
    NavigationKeys navigation;
    navigation.route(2);
    using K = NavigationKey;
    for (K key : {K::up, K::down, K::left, K::right, K::select, K::back, K::home}) {
        receive(navigationId, navigation.press(key, 0).payload(), bit);
        receive(navigationId, navigation.release().payload(), 0);
        bit <<= 1;
    }
}

void inputs() {
    namespace c = example_clicker;
    namespace k = example_keyboard;
    checkMap(parse(c::descriptor, sizeof c::descriptor),
             {{c::id, ESP_HID_USAGE_CCONTROL, 1}, {2, ESP_HID_USAGE_KEYBOARD, 1}});
    checkMap(parse(k::array, sizeof k::array), {{0, ESP_HID_USAGE_KEYBOARD, 8}});
    checkMap(parse(k::bitmap, sizeof k::bitmap),
             {{k::bitmapId, ESP_HID_USAGE_KEYBOARD, 14}, {7, ESP_HID_USAGE_CCONTROL, 1}});

    // Both input devices have a report 7. Only the trusted link's own map identifies the pressed button.
    Clicker selected, other;
    check(selected.open(c::descriptor, sizeof c::descriptor) && other.open(k::bitmap, sizeof k::bitmap),
          "Cannot decode Consumer reports");
    constexpr uint8_t shared = 1;
    check(!selected.input(7, &shared, 1), "Volume cannot toggle playback");
    check(other.input(7, &shared, 1) == Key::playPause, "Wrong map for composite keyboard");
    Keyboard keyboard;
    check(keyboard.open(k::bitmap, sizeof k::bitmap) && !keyboard.input(7, &shared, 1),
          "Consumer report reached keyboard shortcuts");
}

void inspect(const char* path) {
    std::ifstream file(path, std::ios::binary);
    std::array<uint8_t, 513> bytes{};
    file.read(reinterpret_cast<char*>(bytes.data()), bytes.size());
    check(file.eof() && file.gcount() > 0, "Expected a local Report Map of 1 to 512 bytes");
    const auto size = static_cast<size_t>(file.gcount());
    const auto map = parse(bytes.data(), size);
    for (int i = 0; i < map->reports_len; ++i) {
        const auto& item = map->reports[i];
        if (item.protocol_mode == ESP_HID_PROTOCOL_MODE_REPORT &&
            item.report_type == ESP_HID_REPORT_TYPE_INPUT)
            std::cout << "Input " << unsigned(item.report_id) << "  bytes " << item.value_len << "  "
                      << esp_hid_usage_str(item.usage) << '\n';
    }
    std::cout << "Keyboard map accepted " << Keyboard{}.open(bytes.data(), size) << "  Clicker map accepted "
              << Clicker{}.open(bytes.data(), size) << '\n';
}
} // namespace

int main(int argc, char** argv) {
    try {
        if (argc == 2)
            inspect(argv[1]);
        else if (argc == 1) {
            player();
            inputs();
            std::cout << "HID report maps passed\n";
        } else
            throw std::runtime_error("Usage: hid_maps [REPORT_MAP.bin]");
    } catch (const std::exception& error) {
        std::cerr << error.what() << '\n';
        return 1;
    }
}
