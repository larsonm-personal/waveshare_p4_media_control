// The HTTP server and reader share the emulated chip's loopback interface.
// There is no radio driver, address option, or command-writing client.
#include "monitor.h"
#include "receiver.h"
#include "esp_idf/console.h"
#include <esp_heap_caps.h>
#include <esp_memory_utils.h>
#include <freertos/FreeRTOS.h>
#include <freertos/task.h>
#include <cstdio>
#include <cstring>
#include <new>
#include <utility>

namespace {
void start(trial::Monitor& dial, trial::Reply reply) {
    dial.begin();
    trial::requestRead(reply);
}

void report(const trial::Monitor& dial) {
    const auto status = dial.state();
    constexpr unsigned bytes = sizeof(dial_test::Surface::Frame);
    std::printf("RAM free=%u low=%u largest=%u\n", unsigned(heap_caps_get_free_size(MALLOC_CAP_INTERNAL)),
                unsigned(heap_caps_get_minimum_free_size(MALLOC_CAP_INTERNAL)),
                unsigned(heap_caps_get_largest_free_block(MALLOC_CAP_INTERNAL)));
    std::printf("DIAL %p %u %s\n", dial.pixels(), bytes, status.c_str());
    std::fflush(stdout);
}
} // namespace

extern "C" void app_main() {
    // Allocate only the framebuffer externally. Keep the reader, stacks
    // and LVGL allocator in the same memory pools as the baseline.
    using Frame = dial_test::Surface::Frame;
    auto* storage = heap_caps_malloc(sizeof(Frame), MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT);
    if (!storage || !esp_ptr_external_ram(storage)) {
        std::puts("Dial needs a PSRAM framebuffer");
        abort();
    }
    auto* frame = new (storage) Frame{};
    std::printf("FRAME psram=%u bytes=%u\n", unsigned(heap_caps_get_total_size(MALLOC_CAP_SPIRAM)),
                unsigned(sizeof(Frame)));
    static trial::Monitor dial(*frame);
    dial_test::Console console;
    trial::startReceiver();
    start(dial, trial::Reply::disc);
    bool awaitingFrame = true;
    for (;;) {
        auto ready = trial::pollReceiver();
        if (ready.complete)
            dial.finish(std::move(ready.reading));
        // A held query may time out between commands. Emit exactly one
        // frame per input, even when its completion arrives late.
        if (awaitingFrame && (ready.held || ready.complete)) {
            report(dial);
            awaitingFrame = false;
        }
        if (const char* line = console.poll()) {
            if (const auto reply = trial::request(line); reply && !dial.pending()) {
                start(dial, *reply);
                awaitingFrame = true;
            } else if (dial.pending() && !std::strcmp(line, "release")) {
                trial::releaseReply();
                awaitingFrame = true;
            } else {
                dial.input(line);
                report(dial);
            }
        }
        vTaskDelay(1);
    }
}
