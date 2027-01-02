// A single HID service. Keep the SDK-assigned value and CCC handles
// separate from the two stable channel IDs used by the Rust policy.
#include <esp_gatts_api.h>
static atomic_bool adv_ready, serving;
static esp_gatt_if_t server_if;
static esp_ble_adv_params_t advertisement = {.adv_int_min = 0x40,
                                             .adv_int_max = 0x80,
                                             .adv_type = ADV_TYPE_IND,
                                             .own_addr_type = BLE_ADDR_TYPE_PUBLIC,
                                             .channel_map = ADV_CHNL_ALL,
                                             .adv_filter_policy = ADV_FILTER_ALLOW_SCAN_ANY_CON_ANY};
static uint8_t advertising[] = {2, 1,   6,   3,   3,   0x12, 0x18, 3,   0x19, 0xc0, 3,  11,
                                9, 'M', 'e', 'd', 'i', 'a',  ' ',  'P', 'u',  'c',  'k'};

enum {
    SERVICE,
    INFO,
    INFO_VALUE,
    CONTROL,
    CONTROL_VALUE,
    MAP,
    MAP_VALUE,
    MEDIA,
    MEDIA_VALUE,
    MEDIA_CCC,
    MEDIA_REF,
    NAV,
    NAV_VALUE,
    NAV_CCC,
    NAV_REF,
    COUNT
};
static uint16_t handles[COUNT];
static uint16_t hid = 0x1812;
static uint8_t info[] = {0x11, 1, 0, 2}, control, neutral, ccc[2], media_ref[] = {1, 1}, nav_ref[] = {2, 1};
static uint8_t read_prop = ESP_GATT_CHAR_PROP_BIT_READ, write_prop = ESP_GATT_CHAR_PROP_BIT_WRITE_NR,
               notify_prop = ESP_GATT_CHAR_PROP_BIT_READ | ESP_GATT_CHAR_PROP_BIT_NOTIFY;
#define ENTRY(uuid, perm, ptr, len)                                                                          \
    {                                                                                                        \
        {ESP_GATT_AUTO_RSP}, {                                                                               \
            ESP_UUID_LEN_16, (uint8_t*)&(uint16_t){uuid}, perm, len, len, (uint8_t*)(ptr)                    \
        }                                                                                                    \
    }
#define DECL(prop) ENTRY(0x2803, ESP_GATT_PERM_READ, &prop, 1)
#define REPORT(ref)                                                                                          \
    DECL(notify_prop), ENTRY(0x2a4d, ESP_GATT_PERM_READ_ENCRYPTED, &neutral, 1),                             \
        ENTRY(0x2902, ESP_GATT_PERM_READ_ENCRYPTED | ESP_GATT_PERM_WRITE_ENCRYPTED, ccc, 2),                 \
        ENTRY(0x2908, ESP_GATT_PERM_READ, ref, 2)
static esp_gatts_attr_db_t attributes[COUNT] = {ENTRY(0x2800, ESP_GATT_PERM_READ, &hid, 2),
                                                DECL(read_prop),
                                                ENTRY(0x2a4a, ESP_GATT_PERM_READ, info, 4),
                                                DECL(write_prop),
                                                ENTRY(0x2a4c, ESP_GATT_PERM_WRITE_ENCRYPTED, &control, 1),
                                                DECL(read_prop),
                                                ENTRY(0x2a4b, ESP_GATT_PERM_READ_ENCRYPTED, NULL, 0),
                                                REPORT(media_ref),
                                                REPORT(nav_ref)};
#undef REPORT
#undef DECL
#undef ENTRY

static void serve(esp_gatts_cb_event_t event, esp_gatt_if_t interface, esp_ble_gatts_cb_param_t* p) {
    endpoint ep = snapshot(true);
    if (event != ESP_GATTS_REG_EVT && interface != server_if && interface != ESP_GATT_IF_NONE)
        return;
    switch (event) {
    case ESP_GATTS_REG_EVT:
        server_if = interface;
        if (p->reg.status != ESP_GATT_OK ||
            esp_ble_gatts_create_attr_tab(attributes, interface, COUNT, 0) != ESP_OK)
            failed = true;
        return;
    case ESP_GATTS_CREAT_ATTR_TAB_EVT:
        if (p->add_attr_tab.status != ESP_GATT_OK || p->add_attr_tab.num_handle != COUNT) {
            failed = true;
            return;
        }
        memcpy(handles, p->add_attr_tab.handles, sizeof(handles));
        if (esp_ble_gatts_start_service(handles[SERVICE]) != ESP_OK)
            failed = true;
        return;
    case ESP_GATTS_START_EVT:
        if (p->start.status == ESP_GATT_OK)
            serving = true;
        else
            failed = true;
        return;
    case ESP_GATTS_CONNECT_EVT:
        if (p->connect.link_role != 1)
            return;
        if (!ep.token || ep.connected ||
            (!ep.pairing &&
             (!same(ep.address, p->connect.remote_bda) || (ep.kind & 1) != (p->connect.ble_addr_type & 1)))) {
            esp_ble_gatts_close(interface, p->connect.conn_id);
            if (ep.token && !ep.connected)
                lost(true, ep.token);
            return;
        }
        ep.connection = p->connect.conn_id;
        ep.kind = p->connect.ble_addr_type;
        memcpy(ep.address, p->connect.remote_bda, 6);
        ep.connected = true;
        portENTER_CRITICAL(&lock);
        bool accepted = links[1].token == ep.token;
        if (accepted)
            links[1] = ep;
        portEXIT_CRITICAL(&lock);
        if (!accepted) {
            esp_ble_gatts_close(interface, ep.connection);
            return;
        }
        media_ble_event(true, ep.token, MEDIA_BLE_EVENT_CONNECTED, (ep.connection << 8) | ep.kind, ep.address,
                        6);
        if (esp_ble_set_encryption(ep.address, ESP_BLE_SEC_ENCRYPT) != ESP_OK)
            lost(true, ep.token);
        return;
    case ESP_GATTS_WRITE_EVT:
        if (!ep.connected || !ep.secure || p->write.conn_id != ep.connection || p->write.is_prep ||
            p->write.offset || p->write.len != 2 || !p->write.value)
            return;
        uint16_t channel = p->write.handle == handles[MEDIA_CCC] ? 22
                           : p->write.handle == handles[NAV_CCC] ? 24
                                                                 : 0;
        if (channel && !p->write.value[1] && p->write.value[0] <= 1) {
            uint8_t bit = channel == 22 ? 1 : 2;
            portENTER_CRITICAL(&lock);
            if (links[1].token == ep.token) {
                if (p->write.value[0])
                    links[1].subscribed |= bit;
                else
                    links[1].subscribed &= ~bit;
            }
            portEXIT_CRITICAL(&lock);
            media_ble_event(true, ep.token, MEDIA_BLE_EVENT_WRITE, channel, p->write.value, 2);
        }
        return;
    case ESP_GATTS_CONGEST_EVT:
        if (!ep.connected || p->congest.conn_id != ep.connection)
            return;
        portENTER_CRITICAL(&lock);
        if (links[1].token == ep.token)
            links[1].congested = p->congest.congested;
        portEXIT_CRITICAL(&lock);
        media_ble_event(true, ep.token, MEDIA_BLE_EVENT_BLOCKED, p->congest.congested, NULL, 0);
        return;
    case ESP_GATTS_DISCONNECT_EVT:
        if (ep.connected && ep.connection == p->disconnect.conn_id &&
            same(ep.address, p->disconnect.remote_bda))
            disconnected(true, ep.token);
        return;
    default:
        return;
    }
}

static bool start_server(const uint8_t* map, uint16_t length) {
    attributes[MAP_VALUE].att_desc.value = (uint8_t*)map;
    attributes[MAP_VALUE].att_desc.max_length = length;
    attributes[MAP_VALUE].att_desc.length = length;
    return esp_ble_gap_config_adv_data_raw(advertising, sizeof(advertising)) == ESP_OK &&
           esp_ble_gatts_register_callback(serve) == ESP_OK && esp_ble_gatts_app_register(1) == ESP_OK;
}
