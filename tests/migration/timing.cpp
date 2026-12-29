// ESP-EMU trial only. The diagnostic ring holds tags, intervals and counts.
// The authenticated test runner drains it after a trial, outside both locks.
#include "room/timing.h"
#include "room/web.h"
#include <esp_heap_caps.h>
#include <freertos/task.h>
#include <esp_timer.h>
#include <freertos/FreeRTOS.h>
#include <lvgl.h>
#include <cstdio>
#include <atomic>

#if !defined(PUCK_EMULATOR) || !defined(PUCK_TIMING) || defined(PUCK_BOARD_RELEASE)
#error "The timing probe is for isolated ESP-EMU tests only"
#endif

namespace live_room::timing {
namespace {
struct Sample {
    const char* name;
    uint32_t start, elapsed, detail;
};
constexpr unsigned limit = 1024;
Sample samples[limit];
unsigned count, dropped;
bool draining;
// One controller and at most six permanent equipment tasks in this image.
// Take expensive watermarks only while draining, never on the command path.
std::atomic<TaskHandle_t> tasks[7]{};
std::atomic<Art> requested{Art::Normal};
portMUX_TYPE guard = portMUX_INITIALIZER_UNLOCKED;
} // namespace

void nextArt(std::string_view mode) {
    if (!mode.empty())
        requested.store(mode == "ahead"      ? Art::Ahead
                        : mode == "extra"    ? Art::Extra
                        : mode == "wide"     ? Art::Wide
                        : mode == "pressure" ? Art::Pressure
                        : mode == "partial"  ? Art::Partial
                                             : Art::Normal);
}
Art art() {
    return requested.load();
}

uint32_t clockUs() {
    return esp_timer_get_time();
}

void record(const char* name, uint32_t start, uint32_t elapsed, uint32_t detail) {
    portENTER_CRITICAL(&guard);
    if (!draining) {
        if (count < limit)
            samples[count++] = {name, start, elapsed, detail};
        else
            ++dropped;
    }
    portEXIT_CRITICAL(&guard);
}

void watchTask() {
    for (auto& slot : tasks) {
        TaskHandle_t empty{};
        if (slot.compare_exchange_strong(empty, xTaskGetCurrentTaskHandle()))
            return;
    }
    std::puts("PK-STACK overflow");
}

void packet(const void* buffer, size_t size) {
    // The virtual link transports IPv4 packets (no Ethernet header).
    // Count only outbound TCP data. Never retain addresses or payload bytes.
    const auto* ip = static_cast<const uint8_t*>(buffer);
    if (size < 40 || (ip[0] >> 4) != 4 || ip[9] != 6)
        return;
    const auto word = [&](size_t at) { return uint32_t(ip[at]) * 256 + ip[at + 1]; };
    const size_t offset = (ip[0] & 15u) * 4;
    if (word(2) != size || (word(6) & 0x3fff) || offset < 20 || offset + 20 > size || word(offset) == webPort)
        return;
    const size_t header = (ip[offset + 12] >> 4) * 4;
    if (header < 20 || offset + header >= size)
        return;
    mark("tx", (word(offset + 2) << 16) | uint32_t(size - offset - header));
}

void drain() {
    portENTER_CRITICAL(&guard);
    draining = true;
    portEXIT_CRITICAL(&guard);
    std::printf("PK-TIME begin %u %u %lu\n", count, dropped, static_cast<unsigned long>(clockUs()));
    for (unsigned i = 0; i < count; ++i) {
        const auto& s = samples[i];
        std::printf("PK-T %s %lu %lu %lu\n", s.name, static_cast<unsigned long>(s.start),
                    static_cast<unsigned long>(s.elapsed), static_cast<unsigned long>(s.detail));
    }
    const auto memory = [](const char* tag, uint32_t caps) {
        multi_heap_info_t info{};
        heap_caps_get_info(&info, caps);
        std::printf("PK-MEM %s %u %u %u %u\n", tag, unsigned(info.total_free_bytes),
                    unsigned(info.largest_free_block), unsigned(info.minimum_free_bytes),
                    unsigned(info.allocated_blocks));
    };
    memory("byte", MALLOC_CAP_8BIT);
    memory("internal", MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT);
    const auto stack = [](TaskHandle_t task, const char* label) {
        std::printf("PK-STACK %s %u\n", label, unsigned(uxTaskGetStackHighWaterMark(task)));
    };
    stack(nullptr, "web");
    for (auto& slot : tasks)
        if (auto task = slot.load())
            stack(task, pcTaskGetName(task));
    std::puts("PK-TIME end");
    portENTER_CRITICAL(&guard);
    count = dropped = 0;
    draining = false;
    portEXIT_CRITICAL(&guard);
}

void watch(lv_display_t* screen) {
    watchTask();
    lv_display_add_event_cb(
        screen,
        [](lv_event_t* event) {
            const auto code = lv_event_get_code(event);
            if (code == LV_EVENT_INVALIDATE_AREA)
                mark("dirty", lv_area_get_size(lv_event_get_invalidated_area(event)));
            if (code == LV_EVENT_FLUSH_START) {
                const auto* bounds = static_cast<const lv_area_t*>(lv_event_get_param(event));
                mark("band", lv_area_get_size(bounds));
            }
            if (code == LV_EVENT_FLUSH_FINISH &&
                lv_display_flush_is_last(static_cast<lv_display_t*>(lv_event_get_target(event))))
                mark("last");
        },
        LV_EVENT_ALL, nullptr);
}
} // namespace live_room::timing
