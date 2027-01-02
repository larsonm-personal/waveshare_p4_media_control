// Explicit board trials only. The pinned helper does not expose the profile
// fields. Intercept its public registration call once, before the LVGL task
// starts. No changes to the vendor checkout or the application event stream.
#include "media_sdk.h"
#include <driver/ppa.h>
#include <esp_async_color_convert.h>
#include <esp_cpu.h>
#include <esp_ipc.h>
#include <esp_lv_adapter_display.h>
#include <esp_timer.h>
#include <freertos/FreeRTOS.h>
#include <freertos/task.h>
#include <lvgl.h>
#include <stdio.h>
#include <string.h>

#if !defined(PUCK_BOARD_RELEASE) || defined(PUCK_EMULATOR)
#error "Graphics measurements are for the physical panel only"
#endif

#if !CONFIG_FREERTOS_RUN_TIME_STATS_USING_ESP_TIMER || !CONFIG_FREERTOS_RUN_TIME_COUNTER_TYPE_U64 ||         \
    CONFIG_FREERTOS_NUMBER_OF_CORES != 2
#error "Panel CPU sampling requires dual-core microsecond runtime accounting with 64-bit counters"
#endif

// FreeRTOS accounts idle time on switch-out. Run this tiny callback on
// the measured core so even an uninterrupted idle stretch is included.
static void sample_idle(void* context) {
    uint64_t* sample = context;
    sample[0] = esp_timer_get_time();
    sample[1] = ulTaskGetIdleRunTimeCounter();
}

bool media_gfx_idle(uint32_t core, uint64_t* sample) {
    return esp_ipc_call_blocking(core, sample_idle, sample) == ESP_OK;
}

#define CHECK_SIGNATURE(name) extern __typeof__(name) __real_##name, __wrap_##name
CHECK_SIGNATURE(esp_lv_adapter_register_display);
CHECK_SIGNATURE(lv_draw_dispatch_request);
CHECK_SIGNATURE(ppa_do_fill);
CHECK_SIGNATURE(ppa_do_blend);
CHECK_SIGNATURE(esp_async_color_convert);

esp_err_t __wrap_ppa_do_fill(ppa_client_handle_t client, const ppa_fill_oper_config_t* request) {
    const unsigned n = request ? request->fill_block_w * request->fill_block_h : 0;
    const esp_err_t rc = __real_ppa_do_fill(client, request);
    media_gfx_fill(rc, n);
    return rc;
}
esp_err_t __wrap_ppa_do_blend(ppa_client_handle_t client, const ppa_blend_oper_config_t* request) {
    const unsigned n = request ? request->in_bg.block_w * request->in_bg.block_h : 0;
    const esp_err_t rc = __real_ppa_do_blend(client, request);
    media_gfx_blend(rc, n);
    return rc;
}
esp_err_t __wrap_esp_async_color_convert(async_color_convert_handle_t handle,
                                         const async_color_convert_request_t* request,
                                         async_color_convert_isr_cb_t done, void* user) {
    const unsigned n = request ? request->copy_width * request->copy_height : 0;
    const esp_err_t rc = __real_esp_async_color_convert(handle, request, done, user);
    media_gfx_copy(rc, n);
    return rc;
}

// The pinned LVGL software thread requests dispatch after finishing each
// task. Canvas code also requests dispatch, so count only the worker.
void __wrap_lv_draw_dispatch_request(void) {
    if (strcmp(pcTaskGetName(NULL), "swdraw") == 0)
        media_gfx_draw(esp_cpu_get_core_id());
    __real_lv_draw_dispatch_request();
}

typedef struct {
    unsigned bands, pixels, flush, wait;
} Refresh;
static unsigned us(void) {
    return (unsigned)esp_timer_get_time();
}
static void watch(lv_event_t* event) {
    // One display task. Accumulate a complete non-empty refresh before
    // publication so a timer boundary cannot split its individual bands.
    static unsigned start, flush, wait;
    static Refresh frame;
    switch (lv_event_get_code(event)) {
    case LV_EVENT_REFR_START:
        start = us();
        frame = (Refresh){0};
        break;
    case LV_EVENT_FLUSH_START: {
        const lv_area_t* area = lv_event_get_param(event);
        ++frame.bands;
        frame.pixels += lv_area_get_size(area);
        flush = us();
        break;
    }
    case LV_EVENT_FLUSH_FINISH:
        frame.flush += us() - flush;
        break;
    case LV_EVENT_FLUSH_WAIT_START:
        wait = us();
        break;
    case LV_EVENT_FLUSH_WAIT_FINISH:
        frame.wait += us() - wait;
        break;
    case LV_EVENT_REFR_READY:
        if (frame.bands) {
            const unsigned elapsed = us() - start;
            const unsigned core =
                strcmp(pcTaskGetName(NULL), "lvgl") == 0 ? esp_cpu_get_core_id() : UINT32_MAX;
            media_gfx_frame(frame.bands, frame.pixels, elapsed, frame.flush, frame.wait, core);
        }
        break;
    default:
        break;
    }
}

lv_display_t* __wrap_esp_lv_adapter_register_display(const esp_lv_adapter_display_config_t* config) {
    if (!config || config->profile.interface != ESP_LV_ADAPTER_PANEL_IF_MIPI_DSI ||
        config->profile.hor_res != 466 || config->profile.ver_res != 466)
        return NULL;
    esp_lv_adapter_display_config_t trial = *config;
    trial.profile.enable_ppa_accel = TEST_PPA;
    trial.profile.buffer_height = TEST_ROWS;
    trial.tear_avoid_mode = TEST_MODE;
    lv_display_t* display = __real_esp_lv_adapter_register_display(&trial);
    if (!display)
        return NULL;
    lv_display_add_event_cb(display, watch, LV_EVENT_ALL, NULL);
    const bool ok = media_gfx_start();
    printf("PUCK-GFX mode=%u rows=%u ppa=%u reporting=%u\n", (unsigned)trial.tear_avoid_mode,
           trial.tear_avoid_mode == ESP_LV_ADAPTER_TEAR_AVOID_MODE_TRIPLE_PARTIAL ? TEST_ROWS : 466, TEST_PPA,
           (unsigned)ok);
    return display;
}
