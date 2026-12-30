// The room uses a dedicated semaphore. Driver notifications must not
// consume an encoder or touch event before the room has drained it.
#include "media_sdk.h"
#include <driver/gpio.h>
#include <knob_board.h>
#include <freertos/semphr.h>

#ifndef CONFIG_ESP_BOARD_ESP32_P4_KNOB_TOUCH_AMOLED_1_75
#error "Select esp32_p4_knob_touch_amoled_1_75 with idf.py bmgr first"
#endif
_Static_assert(KNOB_BOARD_LCD_H_RES == 466 && KNOB_BOARD_LCD_V_RES == 466, "Check puck display dimensions");

static StaticSemaphore_t storage;
static SemaphoreHandle_t ready;
static void pressed(void* ctx) {
    media_dial_edge((int32_t)(intptr_t)ctx);
    BaseType_t higher = pdFALSE;
    xSemaphoreGiveFromISR(ready, &higher);
    if (higher)
        portYIELD_FROM_ISR();
}
static void connect_edge(const char* name, int step) {
    int number;
    ESP_ERROR_CHECK(knob_board_gpio_init(name, &number));
    ESP_ERROR_CHECK(gpio_set_intr_type((gpio_num_t)number, GPIO_INTR_NEGEDGE));
    ESP_ERROR_CHECK(gpio_isr_handler_add((gpio_num_t)number, pressed, (void*)(intptr_t)step));
}
void media_dial_start(bool power) {
    ready = xSemaphoreCreateBinaryStatic(&storage);
    configASSERT(ready);
    connect_edge(KNOB_BOARD_PERIPH_KNOB_CW, 1);
    connect_edge(KNOB_BOARD_PERIPH_KNOB_CCW, -1);
    if (power)
        connect_edge(KNOB_BOARD_PERIPH_POWER, 0);
}
void media_dial_signal(void) {
    xSemaphoreGive(ready);
}
void media_dial_wait(uint32_t ms) {
    TickType_t n = pdMS_TO_TICKS(ms);
    xSemaphoreTake(ready, n ? n : 1);
}
void* media_dial_timers(void* display, uint32_t period, uint32_t frame) {
    for (lv_indev_t* input = lv_indev_get_next(NULL); input; input = lv_indev_get_next(input)) {
        if (lv_indev_get_type(input) != LV_INDEV_TYPE_POINTER || lv_indev_get_display(input) != display)
            continue;
        lv_timer_t* timer = lv_indev_get_read_timer(input);
        if (timer)
            lv_timer_set_period(timer, period);
    }
    lv_timer_t* timer = lv_display_get_refr_timer(display);
    if (timer)
        lv_timer_set_period(timer, frame);
    return timer;
}
