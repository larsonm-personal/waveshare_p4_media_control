#pragma once
#include <freertos/FreeRTOS.h>
#include <atomic>
#include <freertos/semphr.h>

namespace live_room::wake {
// The semaphore is only a doorbell. Edges, contacts and worker replies
// stay with their producers. Coalescing notifications cannot consume them.
// A dedicated binary semaphore also keeps driver task notifications free.
// A local takeover must be visible even while the room owner is busy.
inline std::atomic<unsigned> browserEpoch{1};
static_assert(std::atomic<unsigned>::is_always_lock_free);
inline StaticSemaphore_t storage;
inline SemaphoreHandle_t ready{};
inline void init() {
    ready = xSemaphoreCreateBinaryStatic(&storage);
    configASSERT(ready);
}
inline void signal() {
    xSemaphoreGive(ready);
}
// A tick woken by network work need not wait for a frame just to
// inspect an empty input queue. Writers hold the display lock, including
// the controller when it acknowledges a batch. The flag never replaces
// the contact queue or the password expiry timer.
inline std::atomic_bool displayPending{};
inline void fromDisplay() {
    displayPending = true;
    signal();
}
inline void fromSwitch() {
    ++browserEpoch;
    BaseType_t higher = pdFALSE;
    xSemaphoreGiveFromISR(ready, &higher);
    if (higher)
        portYIELD_FROM_ISR();
}
inline void wait(unsigned ms) {
    // A deadline that became due during the last pass still yields a tick.
    xSemaphoreTake(ready, pdMS_TO_TICKS(ms) ? pdMS_TO_TICKS(ms) : 1);
}
} // namespace live_room::wake
