// Heap capability masks and static inline address checks live in ESP-IDF.
#include "media_sdk.h"
#include <esp_heap_caps.h>

void media_heap(uint32_t kind, uint32_t* info) {
    multi_heap_info_t h = {0};
    heap_caps_get_info(&h,
                       kind == 2 ? MALLOC_CAP_SPIRAM : (MALLOC_CAP_8BIT | (kind ? MALLOC_CAP_INTERNAL : 0)));
    info[0] = h.total_free_bytes;
    info[1] = h.largest_free_block;
    info[2] = h.minimum_free_bytes;
    info[3] = h.allocated_blocks;
}

#ifdef PUCK_RAM_TEST
#include <esp_memory_utils.h>
uint32_t* media_test_frame(size_t words, size_t* total) {
    *total = heap_caps_get_total_size(MALLOC_CAP_SPIRAM);
    uint32_t* p = heap_caps_calloc(words, sizeof(*p), MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT);
    return p && esp_ptr_external_ram(p) ? p : NULL;
}
#endif
