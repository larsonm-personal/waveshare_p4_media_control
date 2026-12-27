#include "board_step.h"
#include <dial_defaults.h>
#include "esp_idf/step_fixture.h"
#include <denon/esp_idf.h>
#include <freertos/FreeRTOS.h>
#include <freertos/task.h>
#include <atomic>
#include <chrono>
#include <cstdio>
#include <string_view>

namespace trial {
namespace {
using Trial = puck::DenonStep;
using Clock = std::chrono::steady_clock;

// The simulated receiver has one main zone and accepts exactly one URL.
// Freeze the selected fault when the dial dispatches its final check.
enum class Scenario { normal, remote, delayed, late, lost, disconnect, input, takeover };
constexpr const char* names[] = {"normal", "remote",     "delayed", "late",
                                 "lost",   "disconnect", "input",   "takeover"};
Scenario selected = Scenario::normal;
std::atomic<Scenario> scenario{Scenario::normal};

esp_err_t serve(httpd_req_t* request) {
    static unsigned writes = 0;
    if (sample::matches(request, denon::identity))
        return httpd_resp_sendstr(request, sample::model);
    if (sample::matches(request, denon::mainZone)) {
        static bool disconnected = false;
        if (scenario == Scenario::disconnect && !disconnected) {
            // Lose the final guard read. The next observer poll can reconnect.
            disconnected = true;
            std::puts("Denon simulator dropped main-zone connection");
            return ESP_FAIL;
        }
        const auto* level = &sample::initial;
        if (scenario == Scenario::remote)
            level = &sample::remote;
        else if (writes) {
            static unsigned readsAfterWrite = 0;
            ++readsAfterWrite;
            const unsigned stale = scenario == Scenario::late ? 2 : scenario == Scenario::delayed ? 1 : 0;
            if (scenario == Scenario::input) {
                // Same target level on a different source cannot confirm our step.
                static const auto other = sample::level("-45.5", "MPLAY");
                level = &other;
            } else if (scenario == Scenario::takeover && readsAfterWrite > 1)
                level = &sample::remote;
            else if (readsAfterWrite > stale)
                level = &sample::lower;
            // Delay only the first fresh sample. Later observer polls run normally.
            if (scenario == Scenario::late && readsAfterWrite == 3)
                vTaskDelay(pdMS_TO_TICKS(1000));
        }
        return httpd_resp_sendstr(request, level->c_str());
    }
    if (!sample::matches(request, sample::stepDown)) {
        std::puts("Unexpected Denon request");
        return ESP_FAIL;
    }
    std::printf("Denon simulator received GET %s (write %u)\n", request->uri, ++writes);
    if (scenario == Scenario::lost)
        return ESP_FAIL; // Apply it, then close before replying.
    return httpd_resp_sendstr(request, "");
}

// One outstanding job. Task notification hands it to the HTTP worker and
// completion hands the result back to the display owner. Never block LVGL.
TaskHandle_t worker;
std::optional<Trial::Step> job;
Clock::time_point deadline;
Trial::Reply result;
std::atomic<bool> complete{false};

void runReceiver(void*) {
    denon::EspReceiver receiver("127.0.0.1", "AVR-X3900H", sample::port);
    for (;;) {
        ulTaskNotifyTake(pdTRUE, portMAX_DELAY);
        result = {};
        if (job)
            result.write = receiver.sendIfUnchanged(job->target, job->before, deadline);
        if (result.write != denon::SendResult::skipped)
            result.zone = receiver.readZone();
        complete = true;
    }
}
} // namespace

BoardStep::BoardStep(puck::Millis now) : dial(puck::OutputLog::serial("LOOPBACK")) {
    dial.layout = sim::factoryDial().pages.step;
    sample::registerStep(sample::startServer(serve), serve);
    if (xTaskCreate(runReceiver, "denon-step", 8192, nullptr, 2, &worker) != pdPASS)
        abort();
    tick(now);
}

bool BoardStep::tick(puck::Millis now) {
    auto& controller = dial.controller;
    if (const auto* line = console.poll()) {
        // The host may choose a receiver behavior, never a level or an action.
        if (dial.face.stepAction != puck::Key::none)
            for (unsigned i = 0; i < std::size(names); ++i)
                if (std::string_view(line) == names[i])
                    selected = static_cast<Scenario>(i);
    }
    if (started && complete) {
        controller.finish(result, *started, now);
        started.reset();
        complete = false;
    }
    const bool redraw = dial.refresh(now);
    if (!started && controller.due(now)) {
        job = controller.dispatch(now);
        if (job) {
            scenario = selected;
            deadline = Clock::now() + std::chrono::milliseconds(job->remainingMs);
        }
        started = now;
        xTaskNotifyGive(worker);
    }
    const auto& f = dial.face;
    const auto state = std::string("STEP ") + names[unsigned(selected)] + "|" +
                       (f.stepAction != puck::Key::none ? "open" : "locked") + "|" + f.audio + "|" +
                       f.volume + "|" + controller.elapsed();
    if (state != previous) {
        std::puts(state.c_str());
        previous = state;
    }
    return redraw;
}
} // namespace trial
