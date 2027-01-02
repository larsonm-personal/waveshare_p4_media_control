// ESP-IDF owns the controller, keys and SDK objects. The room owns policy.
// Never hold the endpoint lock while crossing into Rust or calling the SDK.
#include "media_sdk.h"
#include <esp_bt_main.h>
#include <esp_gap_ble_api.h>
#include <freertos/FreeRTOS.h>
#include <freertos/task.h>
#include <mbedtls/platform_util.h>
#include <stdatomic.h>
#include <string.h>

typedef struct {
    uint16_t token, connection;
    esp_bd_addr_t address;
    uint8_t kind, subscribed;
    bool pairing, connected, compare, secure, congested;
} endpoint;

static portMUX_TYPE lock = portMUX_INITIALIZER_UNLOCKED;
static endpoint links[2];
static atomic_bool ready, failed;

static endpoint snapshot(bool output) {
    portENTER_CRITICAL(&lock);
    endpoint ep = links[output];
    portEXIT_CRITICAL(&lock);
    return ep;
}

static void lost(bool output, uint16_t token) {
    portENTER_CRITICAL(&lock);
    if (links[output].token == token) {
        links[output].secure = false;
        links[output].congested = true;
    }
    portEXIT_CRITICAL(&lock);
    media_ble_event(output, token, MEDIA_BLE_EVENT_LOST, 0, NULL, 0);
}

static void disconnected(bool output, uint16_t token) {
    portENTER_CRITICAL(&lock);
    if (links[output].token == token)
        links[output] = (endpoint){0};
    portEXIT_CRITICAL(&lock);
    media_ble_event(output, token, MEDIA_BLE_EVENT_LOST, 0, NULL, 0);
}

static bool same(const uint8_t* a, const uint8_t* b) {
    return memcmp(a, b, ESP_BD_ADDR_LEN) == 0;
}

// Never infer trust from advertising data or a GATT write. IDF returns
// either an identity address or its resolved bond record. Refuse ambiguous
// records and unresolved private addresses. Keys stay in this translation unit.
bool media_ble_bond(const uint8_t* address, uint8_t kind, bool remove, uint8_t* identity) {
    if (!ready || failed)
        return false;
    int n = esp_ble_get_bond_device_num();
    if (n < 0 || n > CONFIG_BT_SMP_MAX_BONDS)
        return false;
    if (!n)
        return remove;
    esp_ble_bond_dev_t* bonds = calloc(n, sizeof(*bonds));
    if (!bonds)
        return false;
    int count = n;
    bool ok = esp_ble_get_bond_device_list(&count, bonds) == ESP_OK && count == n;
    int found = -1;
    for (int i = 0; ok && i < count; i++) {
        const esp_ble_bond_dev_t* bond = &bonds[i];
        const esp_ble_pid_keys_t* pid = &bond->bond_key.pid_key;
        bool resolved = (bond->bond_key.key_mask & ESP_BLE_ID_KEY_MASK) != 0;
        const uint8_t* stable = resolved ? pid->static_addr : bond->bd_addr;
        uint8_t type = resolved ? pid->addr_type : bond->bd_addr_type;
        if (!same(stable, address) && !same(bond->bd_addr, address))
            continue;
        bool alias = !same(stable, address);
        uint8_t seen_type = alias ? bond->bd_addr_type : type;
        if (found != -1 || (alias && !identity) || seen_type > 3 || type > 3 ||
            (seen_type & 1) != (kind & 1) || ((type & 1) && (stable[0] & 0xc0) != 0xc0)) {
            ok = false;
            break;
        }
        if (identity) {
            identity[0] = type & 1;
            memcpy(identity + 1, stable, 6);
        }
        found = i;
    }
    if (ok && esp_ble_get_bond_device_num() != count)
        ok = false;
    if (ok && remove && found >= 0)
        esp_ble_remove_bond_device(bonds[found].bd_addr);
    mbedtls_platform_zeroize(bonds, sizeof(*bonds) * n);
    free(bonds);
    return ok && (remove ? found < 0 : found >= 0);
}

#ifdef PUCK_BLE_INPUT
#include "bluetooth/host.h"
#endif
#ifdef PUCK_BLE_OUTPUT
#include "bluetooth/server.h"
#endif

// GAP is shared by both roles. There must be exactly one owner.
static void gap(esp_gap_ble_cb_event_t event, esp_ble_gap_cb_param_t* p) {
    uint8_t* address;
    switch (event) {
#ifdef PUCK_BLE_INPUT
    case ESP_GAP_BLE_SCAN_RESULT_EVT:
        found(p);
        return;
    case ESP_GAP_BLE_SCAN_PARAM_SET_COMPLETE_EVT:
        scan_ready = p->scan_param_cmpl.status == ESP_BT_STATUS_SUCCESS;
        return;
#endif
#ifdef PUCK_BLE_OUTPUT
    case ESP_GAP_BLE_ADV_DATA_RAW_SET_COMPLETE_EVT:
        adv_ready = p->adv_data_raw_cmpl.status == ESP_BT_STATUS_SUCCESS;
        return;
    case ESP_GAP_BLE_ADV_START_COMPLETE_EVT:
        if (p->adv_start_cmpl.status != ESP_BT_STATUS_SUCCESS)
            lost(true, snapshot(true).token);
        return;
#endif
    case ESP_GAP_BLE_SEC_REQ_EVT:
        address = p->ble_security.ble_req.bd_addr;
        break;
    case ESP_GAP_BLE_NC_REQ_EVT:
    case ESP_GAP_BLE_PASSKEY_NOTIF_EVT:
        address = p->ble_security.key_notif.bd_addr;
        break;
    case ESP_GAP_BLE_AUTH_CMPL_EVT:
        address = p->ble_security.auth_cmpl.bd_addr;
        break;
    default:
        return;
    }
    endpoint a = snapshot(false), b = snapshot(true);
    bool central = a.token && a.connected && same(address, a.address);
    bool output = b.token && b.connected && same(address, b.address);
    if (central == output) {
        if (event == ESP_GAP_BLE_SEC_REQ_EVT)
            esp_ble_gap_security_rsp(address, false);
        if (central) {
            lost(false, a.token);
            lost(true, b.token);
        }
        return;
    }
    endpoint ep = output ? b : a;
    if (event == ESP_GAP_BLE_SEC_REQ_EVT) {
        if (esp_ble_gap_security_rsp(address, true) != ESP_OK)
            lost(output, ep.token);
        return;
    }
    bool auth = event == ESP_GAP_BLE_AUTH_CMPL_EVT;
    bool compare = event == ESP_GAP_BLE_NC_REQ_EVT;
    if ((auth && (!p->ble_security.auth_cmpl.success ||
                  (ep.pairing && !(p->ble_security.auth_cmpl.auth_mode & ESP_LE_AUTH_BOND)))) ||
        (!auth && !ep.pairing)) {
        if (compare)
            esp_ble_confirm_reply(address, false);
        lost(output, ep.token);
        return;
    }
    portENTER_CRITICAL(&lock);
    if (links[output].token == ep.token) {
        links[output].compare = compare;
        links[output].secure = auth;
    }
    portEXIT_CRITICAL(&lock);
    media_ble_event(output, ep.token,
                    auth      ? MEDIA_BLE_EVENT_AUTH
                    : compare ? MEDIA_BLE_EVENT_COMPARE
                              : MEDIA_BLE_EVENT_DISPLAY,
                    auth ? 0 : p->ble_security.key_notif.passkey, NULL, 0);
}

bool media_ble_confirm(bool output, uint16_t token) {
    endpoint ep = snapshot(output);
    return ep.token == token && ep.connected && ep.pairing &&
           (!ep.compare || esp_ble_confirm_reply(ep.address, true) == ESP_OK);
}

bool media_ble_scan(uint16_t token) {
#ifdef PUCK_BLE_INPUT
    if (ready && !failed && scan_ready) {
        scan_token = token;
        return esp_ble_gap_start_scanning(30) == ESP_OK;
    }
#endif
    return false;
}

bool media_ble_open(uint16_t token, const uint8_t* address, uint8_t kind, bool pairing) {
#ifdef PUCK_BLE_INPUT
    if (ready && !failed)
        return open_host(token, address, kind, pairing);
#endif
    return false;
}

bool media_ble_advertise(uint16_t token, const uint8_t* expected, uint8_t kind) {
#ifdef PUCK_BLE_OUTPUT
    if (ready && !failed && adv_ready && serving) {
        endpoint ep = {.token = token, .kind = kind, .pairing = !expected};
        if (expected)
            memcpy(ep.address, expected, sizeof(ep.address));
        portENTER_CRITICAL(&lock);
        links[1] = ep;
        portEXIT_CRITICAL(&lock);
        return esp_ble_gap_start_advertising(&advertisement) == ESP_OK;
    }
#endif
    return false;
}

bool media_ble_notify(uint16_t token, uint16_t connection, uint16_t attribute, uint8_t value) {
#ifdef PUCK_BLE_OUTPUT
    endpoint ep = snapshot(true);
    if (ep.connected && ep.secure && !ep.congested && ep.token == token && ep.connection == connection) {
        uint16_t handle = attribute == 21 ? handles[MEDIA_VALUE] : attribute == 23 ? handles[NAV_VALUE] : 0;
        // A disable may have arrived since the room last drained the queue.
        if (handle && (ep.subscribed & (attribute == 21 ? 1 : 2)))
            return esp_ble_gatts_send_indicate(server_if, connection, handle, 1, &value, false) == ESP_OK;
    }
#endif
    return false;
}

void media_ble_stop(bool output) {
    portENTER_CRITICAL(&lock);
    endpoint ep = links[output];
    links[output] = (endpoint){0};
    portEXIT_CRITICAL(&lock);
#ifdef PUCK_BLE_INPUT
    if (!output && atomic_exchange(&scan_token, 0))
        esp_ble_gap_stop_scanning();
#endif
#ifdef PUCK_BLE_OUTPUT
    if (output && ep.token && !ep.connected)
        esp_ble_gap_stop_advertising();
#endif
    if (ep.token && ep.compare)
        esp_ble_confirm_reply(ep.address, false);
    if (ep.token && ep.connected)
        esp_ble_gap_disconnect(ep.address);
}

// Failure unwinds only the host. Wi-Fi continues using the shared extconn.
static bool init, enabled;
#ifdef PUCK_BLE_INPUT
static bool host;
#endif
static void shutdown_ble(void) {
    ready = false;
#ifdef PUCK_BLE_INPUT
    if (host)
        esp_hidh_deinit();
    host = false;
#endif
    if (enabled)
        esp_bluedroid_disable();
    if (init)
        esp_bluedroid_deinit();
    enabled = init = false;
}

bool media_ble_start(const uint8_t* map, uint16_t length) {
    if (ready)
        return !failed;
    uint8_t auth = ESP_LE_AUTH_REQ_SC_MITM_BOND, io = ESP_IO_CAP_IO, keys = ESP_LE_KEY_PENC | ESP_LE_KEY_PID;
    if (esp_bluedroid_init() != ESP_OK)
        return false;
    init = true;
    if (esp_bluedroid_enable() != ESP_OK)
        goto fail;
    enabled = true;
    if (esp_ble_gap_register_callback(gap) != ESP_OK || esp_ble_gap_set_device_name("Media Puck") != ESP_OK ||
        esp_ble_gap_set_security_param(ESP_BLE_SM_AUTHEN_REQ_MODE, &auth, 1) != ESP_OK ||
        esp_ble_gap_set_security_param(ESP_BLE_SM_IOCAP_MODE, &io, 1) != ESP_OK ||
        esp_ble_gap_set_security_param(ESP_BLE_SM_SET_INIT_KEY, &keys, 1) != ESP_OK ||
        esp_ble_gap_set_security_param(ESP_BLE_SM_SET_RSP_KEY, &keys, 1) != ESP_OK)
        goto fail;
#ifdef PUCK_BLE_INPUT
    esp_hidh_config_t config = {.callback = receive_input, .event_stack_size = 5120};
    if (esp_ble_gattc_register_callback(client) != ESP_OK || esp_hidh_init(&config) != ESP_OK)
        goto fail;
    host = true;
    if (esp_ble_gap_set_scan_params(&params) != ESP_OK)
        goto fail;
#endif
#ifdef PUCK_BLE_OUTPUT
    if (!start_server(map, length))
        goto fail;
#endif
    ready = true;
    return true;
fail:
    shutdown_ble();
    return false;
}
