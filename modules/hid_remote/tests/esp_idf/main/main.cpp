#include <clicker.h>
#include <examples/example_clicker.h>
#include <esp_hidh.h>
#include <esp_hidd.h>
#include <nimble/nimble_port.h>
#include <host/ble_hs.h>
#include <services/hid/ble_svc_hid.h>
#include <cstdio>
#include <cstring>

void watchDeviceListener();
bool checkLinks(esp_hidd_dev_t* device, uint16_t inputHandle);

namespace {
void event(void*, esp_event_base_t, int32_t, void*) {}

// Read the same Report Map characteristic a peer would discover, locally.
bool checkService(media_keys::Clicker& clicker, uint16_t& inputHandle) {
    using namespace media_keys;
    const ble_uuid16_t hid = BLE_UUID16_INIT(BLE_SVC_HID_UUID16);
    const ble_uuid16_t map = BLE_UUID16_INIT(BLE_SVC_HID_CHR_UUID16_REPORT_MAP);
    const ble_uuid16_t input = BLE_UUID16_INIT(BLE_SVC_HID_CHR_UUID16_RPT);
    uint16_t handle = 0;
    if (ble_gatts_start() || ble_gatts_find_chr(&hid.u, &input.u, nullptr, &inputHandle) ||
        ble_gatts_find_chr(&hid.u, &map.u, nullptr, &handle))
        return false;
    os_mbuf* value = nullptr;
    if (ble_att_svr_read_local(handle, &value))
        return false;
    uint8_t bytes[sizeof reportMap];
    const bool same = OS_MBUF_PKTLEN(value) == sizeof bytes &&
                      os_mbuf_copydata(value, 0, sizeof bytes, bytes) == 0 &&
                      std::memcmp(bytes, reportMap, sizeof bytes) == 0;
    os_mbuf_free_chain(value);
    return same && clicker.open(bytes, sizeof bytes);
}

// Never run the host task or attach a controller. This checks SDK setup
// and the descriptor before any advertisements or connections are possible.
bool check() {
    using namespace media_keys;
    auto* map = esp_hid_parse_report_map(reportMap, sizeof reportMap);
    if (!map)
        return false;
    bool media = false, navigation = false;
    for (unsigned i = 0; i < map->reports_len; ++i) {
        const auto& report = map->reports[i];
        if (report.usage != ESP_HID_USAGE_CCONTROL || report.value_len != 1 ||
            report.report_type != ESP_HID_REPORT_TYPE_INPUT)
            continue;
        media |= report.report_id == reportId;
        navigation |= report.report_id == navigationId;
    }
    const bool valid = map->reports_len == 2 && media && navigation;
    esp_hid_free_report_map(map);
    if (!valid)
        return false;
    std::puts("HID Consumer Control reports 1 and 2, one byte each");

    ESP_ERROR_CHECK(esp_nimble_init());
    esp_hidh_config_t host{};
    host.callback = event;
    host.event_stack_size = 4096;
    ESP_ERROR_CHECK(esp_hidh_init(&host));
    const auto hostSync = ble_hs_cfg.sync_cb;
    std::puts("HID host initialized");

    static esp_hid_raw_report_map_t raw{reportMap, sizeof reportMap};
    static esp_hid_device_config_t remote{};
    remote.device_name = "Media Puck";
    remote.manufacturer_name = "Offline check";
    remote.serial_number = "0";
    remote.report_maps = &raw;
    remote.report_maps_len = 1;
    esp_hidd_dev_t* device = nullptr;
    watchDeviceListener();
    ESP_ERROR_CHECK(esp_hidd_dev_init(&remote, ESP_HID_TRANSPORT_BLE, event, &device));
    if (!device || esp_hidd_dev_connected(device))
        return false;
    std::puts("HID device initialized, disconnected");
    if (hostSync && ble_hs_cfg.sync_cb != hostSync)
        std::puts("NimBLE device replaced the host sync callback");
    Clicker clicker;
    uint16_t inputHandle = 0;
    if (!checkService(clicker, inputHandle))
        return false;
    std::puts("HID local GATT report map matched");

    Router keys;
    keys.route(1);
    const uint8_t down = 1, up = 0;
    const auto key = clicker.input(reportId, &down, 1);
    if (key != Key::playPause || clicker.input(reportId, &down, 1))
        return false;
    const auto press = keys.keypad(*key);
    const auto release = keys.route(2);
    const auto lifted = clicker.input(reportId, &up, 1);
    if (lifted != Key::up || keys.keypad(*lifted) || keys.held())
        return false;
    std::puts("HID mapped GATT press, repeat and release across player switch");
    if (press.link != 1 || press.payload() != 1 || release.link != 1 || release.payload() != 0)
        return false;

    // The peer's Play/Pause is bit 2 of report 7, not bit 0 of report 1.
    namespace sample = example_clicker;
    if (!clicker.open(sample::descriptor, sizeof sample::descriptor) ||
        clicker.input(sample::id, &sample::volume, 1) ||
        clicker.input(sample::id, &sample::playPause, 1) != Key::playPause ||
        clicker.input(sample::id, &up, 1) != Key::up)
        return false;
    std::puts("HID alternate clicker layout matched, volume ignored");
    return checkLinks(device, inputHandle);
}
} // namespace

extern "C" void app_main() {
    std::puts(check() ? "HID offline check passed" : "HID offline check failed");
}
