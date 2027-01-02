// Exercise the exact board callbacks with SDK unions. No host or transport
// starts here. Substitute only the SDK calls reached by the scripted events.
#include <assert.h>
#include <stdio.h>
#include <esp_bt_main.h>
#include <esp_gatts_api.h>
#include <esp_gap_ble_api.h>
#include <esp_hidh.h>
#include "media_sdk.h"
static int cleaned, sent, captures, bonds;
static uint16_t last;
static uint32_t tag, argument;
static uint8_t first;
static esp_err_t fake_init(void) {
    return ESP_OK;
}
static esp_err_t fake_enable(void) {
    return ESP_FAIL;
}
static esp_err_t fake_deinit(void) {
    ++cleaned;
    return ESP_OK;
}
static esp_err_t fake_encrypt(esp_bd_addr_t addr, esp_ble_sec_act_t action) {
    return ESP_OK;
}
static int fake_count(void) {
    return bonds;
}
static esp_err_t fake_list(int* n, esp_ble_bond_dev_t* list) {
    for (int i = 0; i < *n; i++) {
        list[i].bd_addr[0] = 7;
        list[i].bond_key.key_mask = ESP_LE_KEY_PID;
        list[i].bond_key.pid_key.static_addr[0] = 9;
    }
    return ESP_OK;
}
static esp_err_t fake_send(esp_gatt_if_t interface, uint16_t connection, uint16_t handle, uint16_t length,
                           uint8_t* data, bool confirm) {
    assert(interface == 4 && connection == 0 && handle == 37 && length == 1 && *data == 3 && !confirm);
    sent++;
    return ESP_OK;
}

#define PUCK_BLE_INPUT 1
#define PUCK_BLE_OUTPUT 1
#define esp_bluedroid_init fake_init
#define esp_bluedroid_enable fake_enable
#define esp_bluedroid_deinit fake_deinit
#define esp_ble_set_encryption fake_encrypt
#define esp_ble_gatts_send_indicate fake_send
#define esp_ble_get_bond_device_num fake_count
#define esp_ble_get_bond_device_list fake_list
#include "../../../../../rust/bridge/bluetooth.c"

void media_ble_event(bool output, uint16_t token, uint32_t event, uint32_t value, const uint8_t* data,
                     size_t length) {
    captures++;
    last = token;
    tag = event;
    argument = value;
    first = length ? *data : 0;
}

void check_board_callbacks(void) {
    assert(!media_ble_start(NULL, 0) && !ready && cleaned == 1);
    shutdown_ble();
    assert(cleaned == 1);
    ready = true;
    uint8_t address[6] = {9};
    assert(media_ble_bond(address, 0, true, NULL));
    bonds = 1;
    assert(media_ble_bond(address, 0, false, NULL));
    assert(!media_ble_bond(address, 1, false, NULL));
    uint8_t alias[6] = {7}, resolved[7] = {0};
    assert(media_ble_bond(alias, 0, false, resolved) && resolved[1] == 9);
    assert(!media_ble_bond(alias, 0, false, NULL));
    bonds = 2;
    assert(!media_ble_bond(address, 0, false, NULL));
    links[0] = (endpoint){.token = 8, .connected = true, .secure = true};
    device = (void*)&links[0];
    uint8_t data[] = {4, 0};
    esp_hidh_event_data_t report = {
        .input = {.dev = (void*)&links[1], .report_id = 259, .data = data, .length = 1}};
    receive_input(NULL, ESP_HIDH_EVENTS, ESP_HIDH_INPUT_EVENT, &report);
    assert(captures == 0);
    report.input.dev = device;
    receive_input(NULL, ESP_HIDH_EVENTS, ESP_HIDH_INPUT_EVENT, &report);
    assert(captures == 1 && last == 8 && tag == MEDIA_BLE_EVENT_REPORT && first == 4 && argument == 259);
    links[1] = (endpoint){.token = 9, .pairing = true};
    server_if = 4;
    handles[MEDIA_VALUE] = 37;
    handles[MEDIA_CCC] = 38;
    esp_ble_gatts_cb_param_t link = {.connect = {.conn_id = 0, .link_role = 0, .remote_bda = {9}}};
    serve(ESP_GATTS_CONNECT_EVT, 4, &link);
    assert(captures == 1);
    link.connect.link_role = 1;
    serve(ESP_GATTS_CONNECT_EVT, 4, &link);
    assert(last == 9 && tag == MEDIA_BLE_EVENT_CONNECTED);
    assert(!media_ble_notify(9, 0, 21, 3));
    esp_ble_gap_cb_param_t auth = {
        .ble_security.auth_cmpl = {.bd_addr = {9}, .success = true, .auth_mode = ESP_LE_AUTH_BOND}};
    gap(ESP_GAP_BLE_AUTH_CMPL_EVT, &auth);
    assert(last == 9 && tag == MEDIA_BLE_EVENT_AUTH);
    esp_ble_gatts_cb_param_t write = {
        .write = {.conn_id = 0, .handle = 38, .value = data, .len = 2, .is_prep = true}};
    serve(ESP_GATTS_WRITE_EVT, 4, &write);
    assert(tag == MEDIA_BLE_EVENT_AUTH);
    write.write.is_prep = false;
    serve(ESP_GATTS_WRITE_EVT, 4, &write);
    assert(tag == MEDIA_BLE_EVENT_AUTH && !media_ble_notify(9, 0, 21, 3));
    data[0] = 1;
    serve(ESP_GATTS_WRITE_EVT, 4, &write);
    assert(tag == MEDIA_BLE_EVENT_WRITE && argument == 22 && first == 1);
    assert(!media_ble_notify(8, 0, 21, 3) && !media_ble_notify(9, 1, 21, 3));
    assert(media_ble_notify(9, 0, 21, 3) && sent == 1);
    data[0] = 0;
    serve(ESP_GATTS_WRITE_EVT, 4, &write);
    assert(!media_ble_notify(9, 0, 21, 3) && sent == 1);
    esp_ble_gatts_cb_param_t end = {.disconnect = {.conn_id = 0, .remote_bda = {9}}};
    serve(ESP_GATTS_DISCONNECT_EVT, 4, &end);
    assert(last == 9 && tag == MEDIA_BLE_EVENT_LOST && !media_ble_notify(9, 0, 21, 3));
    assert(snapshot(false).secure);
    puts("Board Bluetooth callbacks passed");
}
