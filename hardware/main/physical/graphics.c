// Explicit board trials only. The pinned helper does not expose the profile
// fields. Intercept its public registration call once, before the LVGL task
// starts. No changes to the vendor checkout or the application event stream.
#include <driver/ppa.h>
#include <esp_async_color_convert.h>
#include <esp_heap_caps.h>
#include <esp_lv_adapter_display.h>
#include <esp_timer.h>
#include <freertos/FreeRTOS.h>
#include <freertos/task.h>
#include <lvgl.h>
#include <stdatomic.h>
#include <stdio.h>

#if !defined(PUCK_BOARD_RELEASE) || defined(PUCK_EMULATOR)
#error "Graphics measurements are for the physical panel only"
#endif

#define CHECK_SIGNATURE(name) extern __typeof__(name) __real_##name, __wrap_##name
CHECK_SIGNATURE(esp_lv_adapter_register_display);
CHECK_SIGNATURE(ppa_do_fill);
CHECK_SIGNATURE(ppa_do_blend);
CHECK_SIGNATURE(esp_async_color_convert);

typedef struct {
    atomic_uint calls, pixels;
} Traffic;
static Traffic fills, blends, copies;
static atomic_uint errors;
static void submitted(Traffic* lane, esp_err_t rc, unsigned pixels) {
    if (rc != ESP_OK) {
        atomic_fetch_add_explicit(&errors, 1, memory_order_relaxed);
        return;
    }
    atomic_fetch_add_explicit(&lane->calls, 1, memory_order_relaxed);
    atomic_fetch_add_explicit(&lane->pixels, pixels, memory_order_relaxed);
}
esp_err_t __wrap_ppa_do_fill(ppa_client_handle_t client, const ppa_fill_oper_config_t* request) {
    const unsigned n = request ? request->fill_block_w * request->fill_block_h : 0;
    const esp_err_t rc = __real_ppa_do_fill(client, request);
    submitted(&fills, rc, n);
    return rc;
}
esp_err_t __wrap_ppa_do_blend(ppa_client_handle_t client, const ppa_blend_oper_config_t* request) {
    const unsigned n = request ? request->in_bg.block_w * request->in_bg.block_h : 0;
    const esp_err_t rc = __real_ppa_do_blend(client, request);
    submitted(&blends, rc, n);
    return rc;
}
esp_err_t __wrap_esp_async_color_convert(async_color_convert_handle_t handle,
                                         const async_color_convert_request_t* request,
                                         async_color_convert_isr_cb_t done, void* user) {
    const unsigned n = request ? request->copy_width * request->copy_height : 0;
    const esp_err_t rc = __real_esp_async_color_convert(handle, request, done, user);
    submitted(&copies, rc, n);
    return rc;
}

typedef struct {
    unsigned frames, bands, pixels, elapsed, worst, flush, wait;
} Report;
static portMUX_TYPE lock = portMUX_INITIALIZER_UNLOCKED;
static Report pending;
static unsigned us(void) {
    return (unsigned)esp_timer_get_time();
}
static void watch(lv_event_t* event) {
    // One display task. Accumulate a complete non-empty refresh before
    // publication so a timer boundary cannot split its individual bands.
    static unsigned start, flush, wait;
    static Report frame;
    switch (lv_event_get_code(event)) {
    case LV_EVENT_REFR_START:
        start = us();
        frame = (Report){0};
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
        if (!frame.bands)
            break;
        frame.elapsed = us() - start;
        portENTER_CRITICAL(&lock);
        ++pending.frames;
        pending.bands += frame.bands;
        pending.pixels += frame.pixels;
        pending.elapsed += frame.elapsed;
        pending.flush += frame.flush;
        pending.wait += frame.wait;
        if (frame.elapsed > pending.worst)
            pending.worst = frame.elapsed;
        portEXIT_CRITICAL(&lock);
        break;
    default:
        break;
    }
}

static unsigned take(atomic_uint* counter) {
    return atomic_exchange_explicit(counter, 0, memory_order_relaxed);
}
static void report(void* arg) {
    (void)arg;
    unsigned then = us();
    for (;;) {
        vTaskDelay(pdMS_TO_TICKS(5000));
        portENTER_CRITICAL(&lock);
        const Report r = pending;
        pending = (Report){0};
        portEXIT_CRITICAL(&lock);
        const unsigned now = us();
        // Separate submission counters can straddle the frame snapshot.
        // The totals over a sustained run are more useful than one interval.
        const unsigned f = take(&fills.calls), fp = take(&fills.pixels);
        const unsigned b = take(&blends.calls), bp = take(&blends.pixels);
        const unsigned d = take(&copies.calls), dp = take(&copies.pixels), err = take(&errors);
        if (r.frames || f || b || d || err)
            printf("PUCK-GFX us=%u frames=%u bands=%u px=%u refresh=%u max=%u flush=%u wait=%u "
                   "dma=%u/%u fill=%u/%u blend=%u/%u errors=%u internal=%u psram=%u\n",
                   now - then, r.frames, r.bands, r.pixels, r.elapsed, r.worst, r.flush, r.wait, d, dp, f, fp,
                   b, bp, err,
                   (unsigned)heap_caps_get_largest_free_block(MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT),
                   (unsigned)heap_caps_get_largest_free_block(MALLOC_CAP_SPIRAM));
        then = now;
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
    const BaseType_t ok = xTaskCreate(report, "DrawStats", 3072, NULL, 1, NULL);
    printf("PUCK-GFX mode=%u rows=%u ppa=%u reporting=%u\n", (unsigned)trial.tear_avoid_mode,
           trial.tear_avoid_mode == ESP_LV_ADAPTER_TEAR_AVOID_MODE_TRIPLE_PARTIAL ? TEST_ROWS : 466, TEST_PPA,
           ok == pdPASS);
    return display;
}
