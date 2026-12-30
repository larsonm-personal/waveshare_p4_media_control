// ESP-IDF defines this address classifier as a static inline function.
#include "esp_memory_utils.h"

bool probe_in_drom(const void* p) {
    return esp_ptr_in_drom(p);
}
