#include "dial_fixture.h"
#include <room_console.h>
#include <freertos/FreeRTOS.h>
#include <freertos/task.h>
#include "../console.h"
#include <cstdio>

namespace {
void report(const dial_test::Dial& dial) {
    const auto& f = dial.state();
    std::printf("DIAL %p %u %u %s %s %s %d %d %d %s %d\n", dial.pixels(), unsigned(dial.side * dial.side * 2),
                dial.revision(), dial.page(), dial.source(), f.volume.c_str(), int(f.playing), int(f.muted),
                f.list.first, dial.phase(), int(f.controls.navigation));
    std::fflush(stdout);
}
} // namespace

extern "C" void app_main() {
    static dial_test::Dial dial(puck::OutputLog::serial("SIM"));
    sim::reportSwitches(dial.switches(), dial.testSwitch());
    report(dial);
    dial_test::Console console;
    for (;;) {
        if (const char* line = console.poll()) {
            dial.command(line);
            report(dial);
        } else
            vTaskDelay(1);
    }
}
