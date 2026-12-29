#pragma once
#include <cstdint>
// Minimal scheduler boundary used only by the host test of equipment.cpp.
struct TestTask;
using TaskHandle_t = TestTask*;
constexpr unsigned pdPASS = 1, pdTRUE = 1, portMAX_DELAY = UINT32_MAX;
constexpr unsigned pdMS_TO_TICKS(unsigned ms) {
    return ms;
}
