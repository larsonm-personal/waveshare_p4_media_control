#pragma once
#include "FreeRTOS.h"

unsigned xTaskCreate(void (*entry)(void*), const char*, unsigned, void*, unsigned, TaskHandle_t*);
void xTaskNotifyGive(TaskHandle_t);
unsigned ulTaskNotifyTake(unsigned, unsigned);
