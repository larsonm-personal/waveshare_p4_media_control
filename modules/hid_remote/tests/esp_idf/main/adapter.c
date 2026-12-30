// Only ESP-IDF structures, GAP unions and mbufs cross this file. The host
// task never starts. The Rust probe drives the real SDK listener synchronously.
#include "media_sdk.h"
#include <esp_hidd.h>
#include <esp_hidh.h>
#include <host/ble_hs.h>
#include <nimble/nimble_port.h>
#include <services/hid/ble_svc_hid.h>
#include <string.h>

bool media_hid_parse(const uint8_t* data, size_t len, void* output) {
    esp_hid_report_map_t* map = esp_hid_parse_report_map(data, len);
    if (!map)
        return false;
    for (unsigned i = 0; i < map->reports_len; ++i) {
        const esp_hid_report_item_t* r = &map->reports[i];
        if (r->protocol_mode != ESP_HID_PROTOCOL_MODE_REPORT)
            continue;
        uint8_t page = r->usage == ESP_HID_USAGE_CCONTROL ? 12 : r->usage == ESP_HID_USAGE_KEYBOARD ? 7 : 0;
        media_hid_parsed(output, r->report_id, page, r->value_len,
                         r->report_type == ESP_HID_REPORT_TYPE_INPUT);
    }
    esp_hid_free_report_map(map);
    return true;
}

static bool watching;
static ble_gap_event_fn* listener;
static void* listener_arg;
static esp_hidd_dev_t* device;
static struct ble_gap_conn_desc links[3];
static bool active[3];

int __real_ble_gap_event_listener_register(struct ble_gap_event_listener*, ble_gap_event_fn*, void*);
int __wrap_ble_gap_event_listener_register(struct ble_gap_event_listener* entry, ble_gap_event_fn* fn,
                                           void* arg) {
    if (watching) {
        listener = fn;
        listener_arg = arg;
        watching = false;
    }
    return __real_ble_gap_event_listener_register(entry, fn, arg);
}

int __wrap_ble_gap_conn_find(uint16_t handle, struct ble_gap_conn_desc* out) {
    for (unsigned i = 0; i < 3; ++i) {
        if (active[i] && links[i].conn_handle == handle) {
            *out = links[i];
            return 0;
        }
    }
    return BLE_HS_ENOTCONN;
}

int __wrap_ble_gatts_notify_custom(uint16_t connection, uint16_t attribute, struct os_mbuf* om) {
    uint8_t payload;
    bool valid = OS_MBUF_PKTLEN(om) == 1 && os_mbuf_copydata(om, 0, 1, &payload) == 0;
    os_mbuf_free_chain(om);
    if (!valid)
        return BLE_HS_EINVAL;
    media_hid_capture(connection, attribute, payload);
    return 0;
}

// The HID event handler must match esp_event_handler_t.
// cppcheck-suppress constParameterCallback
static void event(void* ctx, esp_event_base_t base, int32_t id, void* data) {}

bool media_hid_start(const uint8_t* data, uint16_t len) {
    ESP_ERROR_CHECK(esp_nimble_init());
    esp_hidh_config_t host = {.callback = event, .event_stack_size = 4096};
    ESP_ERROR_CHECK(esp_hidh_init(&host));
    static esp_hid_raw_report_map_t raw;
    raw = (esp_hid_raw_report_map_t){.data = data, .len = len};
    static esp_hid_device_config_t remote = {.device_name = "Media Puck",
                                             .manufacturer_name = "Offline check",
                                             .serial_number = "0",
                                             .report_maps = &raw,
                                             .report_maps_len = 1};
    watching = true;
    ESP_ERROR_CHECK(esp_hidd_dev_init(&remote, ESP_HID_TRANSPORT_BLE, event, &device));
    return listener && device;
}

bool media_hid_connected(void) {
    return esp_hidd_dev_connected(device);
}

uint16_t media_hid_read_map(uint8_t* dst, uint16_t length) {
    const ble_uuid16_t hid = BLE_UUID16_INIT(BLE_SVC_HID_UUID16);
    const ble_uuid16_t map = BLE_UUID16_INIT(BLE_SVC_HID_CHR_UUID16_REPORT_MAP);
    const ble_uuid16_t input = BLE_UUID16_INIT(BLE_SVC_HID_CHR_UUID16_RPT);
    uint16_t handle = 0, first = 0;
    if (ble_gatts_start() || ble_gatts_find_chr(&hid.u, &input.u, NULL, &first) ||
        ble_gatts_find_chr(&hid.u, &map.u, NULL, &handle))
        return 0;
    struct os_mbuf* value = NULL;
    if (ble_att_svr_read_local(handle, &value))
        return 0;
    bool valid = OS_MBUF_PKTLEN(value) == length && os_mbuf_copydata(value, 0, length, dst) == 0;
    os_mbuf_free_chain(value);
    return valid ? first : 0;
}

bool media_hid_connect(uint16_t handle, uint8_t kind, const uint8_t* address, bool peripheral) {
    for (unsigned i = 0; i < 3; ++i) {
        if (active[i])
            continue;
        struct ble_gap_conn_desc* link = &links[i];
        memset(link, 0, sizeof(*link));
        link->conn_handle = handle;
        link->role = peripheral ? BLE_GAP_ROLE_SLAVE : BLE_GAP_ROLE_MASTER;
        link->peer_id_addr.type = kind;
        memcpy(link->peer_id_addr.val, address, 6);
        link->sec_state.bonded = 1;
        link->sec_state.encrypted = 1;
        active[i] = true;
        struct ble_gap_event e = {.type = BLE_GAP_EVENT_CONNECT};
        e.connect.conn_handle = handle;
        listener(&e, listener_arg);
        return true;
    }
    return false;
}

bool media_hid_disconnect(uint16_t handle) {
    for (unsigned i = 0; i < 3; ++i) {
        if (active[i] && links[i].conn_handle == handle) {
            struct ble_gap_event e = {.type = BLE_GAP_EVENT_DISCONNECT};
            e.disconnect.conn = links[i];
            listener(&e, listener_arg);
            active[i] = false;
            return true;
        }
    }
    return false;
}

void media_hid_encrypt(uint16_t handle, bool enabled) {
    for (unsigned i = 0; i < 3; ++i)
        if (active[i] && links[i].conn_handle == handle)
            links[i].sec_state.encrypted = enabled;
}

bool media_hid_trusted(uint16_t handle, uint8_t kind, const uint8_t* address) {
    struct ble_gap_conn_desc peer;
    return !ble_gap_conn_find(handle, &peer) && peer.role == BLE_GAP_ROLE_SLAVE && peer.sec_state.encrypted &&
           peer.sec_state.bonded && peer.peer_id_addr.type == kind &&
           !memcmp(peer.peer_id_addr.val, address, 6);
}

bool media_hid_sample(uint8_t id) {
    uint8_t neutral = 0;
    return esp_hidd_dev_input_set(device, 0, id, &neutral, 1) == ESP_OK;
}

bool media_hid_notify(uint16_t handle, uint16_t attribute, uint8_t value) {
    struct os_mbuf* data = ble_hs_mbuf_from_flat(&value, 1);
    return data && !ble_gatts_notify_custom(handle, attribute, data);
}
