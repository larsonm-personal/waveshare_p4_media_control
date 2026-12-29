#pragma once
#include "FreeRTOS.h"
#include <atomic>
#include <cassert>

// Worker barriers already wait for completion. Model only the independent
// single pending wake and check consumption without adding wall-clock waits.
using StaticSemaphore_t = std::atomic<bool>;
using SemaphoreHandle_t = StaticSemaphore_t*;
using BaseType_t = int;
constexpr BaseType_t pdFALSE = 0;
inline void configASSERT(bool valid) {
    assert(valid);
    (void)valid;
}
inline void portYIELD_FROM_ISR() {}
inline SemaphoreHandle_t xSemaphoreCreateBinaryStatic(StaticSemaphore_t* ready) {
    *ready = false;
    return ready;
}
inline bool xSemaphoreGive(SemaphoreHandle_t ready) {
    return !ready->exchange(true);
}
inline void xSemaphoreGiveFromISR(SemaphoreHandle_t ready, BaseType_t* woke) {
    *woke = xSemaphoreGive(ready);
}
inline bool xSemaphoreTake(SemaphoreHandle_t ready, unsigned) {
    return ready->exchange(false);
}
