#include "knob.h"
#include <driver/gpio.h>
#include <knob_board.h>
#include <atomic>

namespace knob {
namespace {
// The board has two active-low direction switches. Release edges do not count.
std::atomic<int> pending{0};
void (*notify)(){};
void changed() {
    if (notify)
        notify();
}
#if defined(PUCK_OTA_DEMO) || defined(PUCK_BOARD_RELEASE)
std::atomic<bool> pressed{false};
#endif
static_assert(std::atomic<int>::is_always_lock_free);

void connect(const char* name, gpio_isr_t edge) {
    int number;
    ESP_ERROR_CHECK(knob_board_gpio_init(name, &number));
    const auto pin = static_cast<gpio_num_t>(number);
    ESP_ERROR_CHECK(gpio_set_intr_type(pin, GPIO_INTR_NEGEDGE));
    ESP_ERROR_CHECK(gpio_isr_handler_add(pin, edge, nullptr));
}
} // namespace

void start(void (*onSwitch)()) {
    notify = onSwitch;
    connect(KNOB_BOARD_PERIPH_KNOB_CW, [](void*) {
        ++pending;
        changed();
    });
    connect(KNOB_BOARD_PERIPH_KNOB_CCW, [](void*) {
        --pending;
        changed();
    });
#if defined(PUCK_OTA_DEMO) || defined(PUCK_BOARD_RELEASE)
    connect(KNOB_BOARD_PERIPH_POWER, [](void*) {
        pressed = true;
        changed();
    });
#endif
}

bool hasSteps() {
    return pending.load() != 0;
}
int takeSteps() {
    return pending.exchange(0);
}
#if defined(PUCK_OTA_DEMO) || defined(PUCK_BOARD_RELEASE)
bool takePowerPress() {
    return pressed.exchange(false);
}
#endif
} // namespace knob
