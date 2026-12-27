#pragma once
#include <stdlib.h>
// Host-only build. Keep the ESP-IDF parser independent of the device logging service.
#define ESP_LOGE(tag, ...) ((void)(tag))
