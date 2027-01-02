// Link check. Keep both real HID paths and the board's external transport in the ELF.
#include "esp_extconn.h"
#include "esp_hidd.h"
#include "esp_hidh.h"
#include "esp_wifi.h"

#if !defined(CONFIG_ESP_EXT_CONN_BT_ENABLE) || !defined(CONFIG_ESP_EXT_CONN_WIFI_ENABLE)
#error "The test requires both services on esp-extconn"
#endif

#if CONFIG_BT_BLUEDROID_ENABLED
#include "media_sdk.h"
void check_board_callbacks(void);
void media_blue_link_check(void) {
    check_board_callbacks();
#else
void app_main(void) {
#endif
    // Volatile function pointers create references without initializing the radio or sending anything.
    __typeof__(&esp_extconn_init) volatile transport = &esp_extconn_init;
    __typeof__(&esp_wifi_init) volatile wifi = &esp_wifi_init;
    __typeof__(&esp_hidh_init) volatile input = &esp_hidh_init;
    __typeof__(&esp_hidd_dev_init) volatile output = &esp_hidd_dev_init;
    __typeof__(&esp_hidd_dev_input_set) volatile report = &esp_hidd_dev_input_set;
    (void)transport;
    (void)wifi;
    (void)input;
    (void)output;
    (void)report;
}
