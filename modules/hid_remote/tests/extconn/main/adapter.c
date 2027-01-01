// Isolated ESP-IDF test. No Bluetooth host, controller or radio startup.
#include "esp_gatts_api.h"
#include "esp_hidh.h"
#include "media_sdk.h"

static void receive(void* owner, esp_event_base_t base, int32_t event, void* data) {
    const esp_hidh_event_data_t* report = data;
    // The fixture uses the owner address as an opaque selected device
    // token. Never dereference it or treat the pointer as a saved bond.
    if (base == ESP_HIDH_EVENTS && event == ESP_HIDH_INPUT_EVENT && report->input.dev == owner) {
        media_blue_receive(owner, report->input.map_index, report->input.report_id, report->input.data,
                           report->input.length);
    }
}

// The caller runs and deletes the loop before releasing the borrowed data.
void media_blue_report(void* owner, uint8_t map, uint16_t id, uint8_t* value, uint16_t length) {
    const esp_event_loop_args_t args = {.queue_size = 2};
    esp_event_loop_handle_t loop;
    ESP_ERROR_CHECK(esp_event_loop_create(&args, &loop));
    ESP_ERROR_CHECK(
        esp_event_handler_register_with(loop, ESP_HIDH_EVENTS, ESP_HIDH_INPUT_EVENT, receive, owner));
    // Queue the same report from an unrelated device first. Only the
    // matching callback can deliver a report to the Rust owner.
    esp_hidh_event_data_t report = {
        .input = {.dev = (void*)&loop, .map_index = map, .report_id = id, .length = length, .data = value},
    };
    ESP_ERROR_CHECK(
        esp_event_post_to(loop, ESP_HIDH_EVENTS, ESP_HIDH_INPUT_EVENT, &report, sizeof(report), 0));
    report.input.dev = owner;
    ESP_ERROR_CHECK(
        esp_event_post_to(loop, ESP_HIDH_EVENTS, ESP_HIDH_INPUT_EVENT, &report, sizeof(report), 0));
    ESP_ERROR_CHECK(esp_event_loop_run(loop, 1));
    ESP_ERROR_CHECK(esp_event_loop_delete(loop));
}

// Project only the SDK fields consumed by the player. Authentication
// and the saved identity come from the security owner, never a CCC write.
static void serve(void* owner, esp_gatts_cb_event_t event, const esp_ble_gatts_cb_param_t* p) {
    switch (event) {
    case ESP_GATTS_CONNECT_EVT:
        media_blue_connected(owner, p->connect.conn_id, p->connect.link_role == 1);
        break;
    case ESP_GATTS_WRITE_EVT:
        if (!p->write.is_prep && !p->write.offset && p->write.len == 2 && p->write.value)
            media_blue_written(owner, p->write.conn_id, p->write.handle, p->write.value[0],
                               p->write.value[1]);
        break;
    case ESP_GATTS_CONGEST_EVT:
        media_blue_congested(owner, p->congest.conn_id, p->congest.congested);
        break;
    case ESP_GATTS_DISCONNECT_EVT:
        media_blue_disconnected(owner, p->disconnect.conn_id);
        break;
    default:
        break;
    }
}

void media_blue_events(void* owner) {
    // The central link appears first and disconnects while the player is
    // subscribed. Malformed writes must not affect the other input report.
    esp_ble_gatts_cb_param_t event = {.connect = {.conn_id = 9, .link_role = 0}};
    serve(owner, ESP_GATTS_CONNECT_EVT, &event);
    event.connect.conn_id = 0;
    event.connect.link_role = 1;
    serve(owner, ESP_GATTS_CONNECT_EVT, &event);
    uint8_t enable[2] = {1, 0};
    esp_ble_gatts_cb_param_t write = {
        .write = {.conn_id = 0, .handle = 51, .value = enable, .len = 2, .is_prep = true},
    };
    serve(owner, ESP_GATTS_WRITE_EVT, &write);
    write.write.is_prep = false;
    write.write.offset = 1;
    serve(owner, ESP_GATTS_WRITE_EVT, &write);
    write.write.offset = 0;
    write.write.len = 1;
    serve(owner, ESP_GATTS_WRITE_EVT, &write);
    write.write.len = 2;
    write.write.handle = 47;
    serve(owner, ESP_GATTS_WRITE_EVT, &write);
    event.disconnect.conn_id = 9;
    serve(owner, ESP_GATTS_DISCONNECT_EVT, &event);
    event.congest.conn_id = 0;
    event.congest.congested = true;
    serve(owner, ESP_GATTS_CONGEST_EVT, &event);
    event.congest.congested = false;
    serve(owner, ESP_GATTS_CONGEST_EVT, &event);
    enable[0] = 0;
    serve(owner, ESP_GATTS_WRITE_EVT, &write);
    enable[0] = 1;
    serve(owner, ESP_GATTS_WRITE_EVT, &write);
    event.disconnect.conn_id = 0;
    serve(owner, ESP_GATTS_DISCONNECT_EVT, &event);
}

bool media_blue_send(uint8_t interface_id, uint16_t connection, uint16_t attribute, uint8_t value) {
    return esp_ble_gatts_send_indicate(interface_id, connection, attribute, 1, &value, false) == ESP_OK;
}

// Capture the actual SDK call site before the Bluedroid task or HCI transport.
__typeof__(esp_ble_gatts_send_indicate) __wrap_esp_ble_gatts_send_indicate;
esp_err_t __wrap_esp_ble_gatts_send_indicate(esp_gatt_if_t interface_id, uint16_t connection,
                                             uint16_t attribute, uint16_t length, uint8_t* data,
                                             bool confirm) {
    if (confirm || length != 1 || !data)
        return ESP_ERR_INVALID_ARG;
    media_blue_sent(interface_id, connection, attribute, data[0]);
    return ESP_OK;
}
