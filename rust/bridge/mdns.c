// Borrow each result only until mdns_query_results_free.
#include "media_sdk.h"
#include <esp_netif.h>
#include <mdns.h>
#include <string.h>

static const uint8_t* property(const mdns_result_t* row, const char* key, size_t* size) {
    for (size_t i = 0; i < row->txt_count; ++i) {
        const mdns_txt_item_t* item = &row->txt[i];
        if (item->key && item->value && !strcmp(item->key, key)) {
            *size = row->txt_value_len[i];
            return (const uint8_t*)item->value;
        }
    }
    *size = 0;
    return NULL;
}
bool media_mdns(void* context, const char* service) {
    esp_netif_t* station = esp_netif_get_handle_from_ifkey("WIFI_STA_DEF");
    if (!station || !esp_netif_is_netif_up(station) || mdns_init() != ESP_OK)
        return false;
    mdns_result_t* all = NULL;
    esp_err_t rc = mdns_query_ptr(service, "_tcp", 1500, 8, &all);
    for (mdns_result_t* row = all; rc == ESP_OK && row; row = row->next) {
        if (row->esp_netif != station || !row->port)
            continue;
        size_t location_len, url_len;
        const uint8_t* location = property(row, "location_name", &location_len);
        const uint8_t* url = property(row, "internal_url", &url_len);
        if (!url_len)
            url = property(row, "base_url", &url_len);
        for (mdns_ip_addr_t* address = row->addr; address; address = address->next) {
            if (address->addr.type == ESP_IPADDR_TYPE_V4)
                media_mdns_found(context, (const uint8_t*)&address->addr.u_addr.ip4.addr, row->port,
                                 row->instance_name, location, location_len, url, url_len);
        }
    }
    if (all)
        mdns_query_results_free(all);
    return rc == ESP_OK;
}
