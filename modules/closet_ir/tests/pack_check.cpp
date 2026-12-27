#include "fixture.local.h"
#include <numeric>
#include <algorithm>
#include <cstdio>
#include <iterator>
#ifdef ESP_PLATFORM
#include <esp_heap_caps.h>
#include <esp_memory_utils.h>
#endif

using namespace std::literals;

static bool checkPack() {
    using namespace ir_pack;
    static_assert(std::size(buttons) == 3);
    if (find("other.unused") || find("unknown"))
        return false;
    const auto* info = find("disc.info");
    if (!info || info->trial != 1 || info->carrierHz != 38000 || info->count != 67 ||
        info->source != "Example"sv || info->revision != "abc123"sv ||
        info->profile != "Player/\"D\303\251monstration\""sv || info->key != "INFO"sv ||
        info->warning != "Check aliases"sv || info->aliases != "DISPLAY / Info\\Menu"sv)
        return false;
    const auto* back = find("disc.back");
    if (!back || back->source != "local"sv || back->count != 99 ||
        std::string_view(back->revision).size() != 64)
        return false;

    const auto* top = findHome(0);
    const auto* left = findHome(3);
    if (!top || top->label != "Menu"sv || top->button != find("disc.menu"))
        return false;
    if (!left || left->label != "Back"sv || left->button != back)
        return false;
    if (findHome(1) || findHome(2) || findHome(4))
        return false;
#ifdef ESP_PLATFORM
    if (!esp_ptr_in_drom(top) || !esp_ptr_in_drom(left->label))
        return false;
#endif

    return std::all_of(std::begin(buttons), std::end(buttons), [](const auto& button) {
        if (find(button.name) != &button || button.timingsUs[1] != -70000 ||
            button.timingsUs[button.count - 1] != 510)
            return false;
#ifdef ESP_PLATFORM
        if (!esp_ptr_in_drom(&button) || !esp_ptr_in_drom(button.timingsUs) || !esp_ptr_in_drom(button.name))
            return false;
#endif
        return true;
    });
}

#ifdef ESP_PLATFORM
extern "C" void app_main() {
    const auto before = heap_caps_get_free_size(MALLOC_CAP_8BIT);
    const bool ok = checkPack();
    const auto after = heap_caps_get_free_size(MALLOC_CAP_8BIT);
    const unsigned timings = std::accumulate(
        std::begin(ir_pack::buttons), std::end(ir_pack::buttons), 0u,
        [](unsigned total, const auto& button) { return total + button.count * sizeof(*button.timingsUs); });
    std::printf("IR pack: %u timing bytes, %u table bytes, %u Home bytes, free heap %u -> %u\n", timings,
                unsigned(sizeof ir_pack::buttons), unsigned(sizeof ir_pack::home), unsigned(before),
                unsigned(after));
    std::puts(ok ? "IR pack checks passed" : "IR pack checks failed");
}
#else
int main() {
    return checkPack() ? 0 : 1;
}
#endif
