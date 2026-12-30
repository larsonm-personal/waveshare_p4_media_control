// Task notification and deletion are configuration-dependent IDF macros.
#include "media_sdk.h"
#include <freertos/FreeRTOS.h>
#include <freertos/task.h>

static void entry(void* ctx) {
    media_task_entry(ctx);
    vTaskDelete(NULL);
}
bool media_task_start(void* context, const char* task, uint32_t stack, uint32_t priority) {
    return xTaskCreate(entry, task, stack, context, priority, NULL) == pdPASS;
}
uint32_t media_task_wait(uint32_t ms) {
    return ulTaskNotifyTake(pdTRUE, ms == UINT32_MAX ? portMAX_DELAY : pdMS_TO_TICKS(ms));
}
void media_task_pause(uint32_t ms) {
    TickType_t ticks = pdMS_TO_TICKS(ms);
    vTaskDelay(ticks ? ticks : 1);
}
void media_task_notify(void* task) {
    if (task)
        xTaskNotifyGive(task);
}
