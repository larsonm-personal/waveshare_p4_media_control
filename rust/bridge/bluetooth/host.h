// Included only in the central build. IDF owns device storage until the
// close callback returns. A cancelled open must finish before another starts.
#include <esp_gattc_api.h>
#include <esp_hidh.h>
#include <esp_hidh_bluedroid.h>
#include <esp_hidh_gattc.h>

static atomic_bool scan_ready, opening;
static atomic_uint scan_token;
static esp_hidh_dev_t* device;
static esp_ble_scan_params_t params = {
    .scan_type = BLE_SCAN_TYPE_ACTIVE,
    .own_addr_type = BLE_ADDR_TYPE_PUBLIC,
    .scan_interval = 0x50,
    .scan_window = 0x30,
    .scan_duplicate = BLE_SCAN_DUPLICATE_ENABLE,
};

static void found(esp_ble_gap_cb_param_t* p) {
    uint16_t token = scan_token;
    if (!token || p->scan_rst.search_evt != ESP_GAP_SEARCH_INQ_RES_EVT)
        return;
    uint8_t* data = p->scan_rst.ble_adv;
    unsigned n = p->scan_rst.adv_data_len + p->scan_rst.scan_rsp_len;
    if (n > sizeof(p->scan_rst.ble_adv))
        return;
    for (unsigned pos = 0; pos < n;) {
        unsigned len = data[pos++];
        if (!len || len > n - pos)
            return;
        if (data[pos] == 2 || data[pos] == 3) {
            for (unsigned j = 1; j + 1 < len; j += 2) {
                if (data[pos + j] == 0x12 && data[pos + j + 1] == 0x18) {
                    media_ble_event(false, token, MEDIA_BLE_EVENT_FOUND,
                                    p->scan_rst.ble_addr_type | ((p->scan_rst.rssi >= -65) << 8),
                                    p->scan_rst.bda, 6);
                    return;
                }
            }
        }
        pos += len;
    }
}

static void client(esp_gattc_cb_event_t event, esp_gatt_if_t interface, esp_ble_gattc_cb_param_t* p) {
    if (event == ESP_GATTC_CONNECT_EVT && !p->connect.link_role) {
        endpoint ep = snapshot(false);
        if (ep.token && same(ep.address, p->connect.remote_bda)) {
            portENTER_CRITICAL(&lock);
            if (links[0].token == ep.token)
                links[0].connected = true;
            portEXIT_CRITICAL(&lock);
            if (esp_ble_set_encryption(ep.address, ESP_BLE_SEC_ENCRYPT) != ESP_OK)
                lost(false, ep.token);
        } else
            esp_ble_gap_disconnect(p->connect.remote_bda);
    }
    if (event == ESP_GATTC_DISCONNECT_EVT) {
        endpoint ep = snapshot(false);
        if (ep.token && same(ep.address, p->disconnect.remote_bda))
            disconnected(false, ep.token);
    }
    esp_hidh_gattc_event_handler(event, interface, p);
}

static void receive_input(void* context, esp_event_base_t base, int32_t event, void* data) {
    if (base != ESP_HIDH_EVENTS)
        return;
    const esp_hidh_event_data_t* p = data;
    endpoint ep = snapshot(false);
    if (event == ESP_HIDH_OPEN_EVENT) {
        size_t count = 0;
        esp_hid_raw_report_map_t* maps = NULL;
        const uint8_t* address = esp_hidh_dev_bda_get(p->open.dev);
        device = p->open.dev;
        if (!ep.token || !ep.connected || !address || !same(address, ep.address)) {
            esp_hidh_dev_close(p->open.dev);
            return;
        }
        if (p->open.status != ESP_OK || esp_hidh_dev_report_maps_get(device, &count, &maps) != ESP_OK ||
            count != 1 || !maps || !maps->data || !maps->len || maps->len > 512) {
            lost(false, ep.token);
            return;
        }
        media_ble_event(false, ep.token, MEDIA_BLE_EVENT_MAP, 0, maps->data, maps->len);
    } else if (event == ESP_HIDH_INPUT_EVENT && device && p->input.dev == device && !p->input.map_index &&
               ep.secure) {
        media_ble_event(false, ep.token, MEDIA_BLE_EVENT_REPORT, p->input.report_id, p->input.data,
                        p->input.length);
    } else if (event == ESP_HIDH_CLOSE_EVENT && device && p->close.dev == device) {
        device = NULL;
        disconnected(false, ep.token);
        opening = false;
    }
}

static void open_worker(void* arg) {
    endpoint ep = snapshot(false);
    if (!ep.token || !esp_hidh_dev_open(ep.address, ESP_HID_TRANSPORT_BLE, ep.kind)) {
        if (ep.token)
            lost(false, ep.token);
        opening = false;
    }
    // On success only the SDK close callback may release this slot.
    vTaskDelete(NULL);
}

static bool open_host(uint16_t token, const uint8_t* address, uint8_t kind, bool pairing) {
    if (atomic_exchange(&opening, true))
        return false;
    endpoint ep = {.token = token, .kind = kind, .pairing = pairing};
    memcpy(ep.address, address, sizeof(ep.address));
    portENTER_CRITICAL(&lock);
    links[0] = ep;
    portEXIT_CRITICAL(&lock);
    if (xTaskCreate(open_worker, "hid-open", 6144, NULL, 4, NULL) == pdPASS)
        return true;
    opening = false;
    return false;
}
