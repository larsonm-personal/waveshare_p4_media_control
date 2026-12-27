// ESP-EMU supplies the network and file adapters over UART. Only the public
// wheel, current observations and user input cross this link. No credentials.
#include "live_transport.h"
#include "storage/wheel_record.h"
#include "remote_drawing.h"
#include <remote_store.h>
#include "dial.h"
#include "knob.h"
#include <knob_board.h>
#include <esp_app_desc.h>
#include <freertos/FreeRTOS.h>
#include <freertos/task.h>
#include <memory>
#include <unistd.h>
#include <cstdio>

namespace live_room {
namespace {
struct DisplayLock {
    DisplayLock() { ESP_ERROR_CHECK(knob_board_display_lock(-1) ? ESP_OK : ESP_ERR_TIMEOUT); }
    ~DisplayLock() { knob_board_display_unlock(); }
};

// Acknowledge each short line before the host fills the UART FIFO again.
// A '+' prefix continues the same JSON document, '=' finishes it.
std::string receive() {
    std::string packet;
    char prefix = 0;
    for (;;) {
        char c;
        if (read(STDIN_FILENO, &c, 1) != 1) {
            vTaskDelay(1);
            continue;
        }
        if (c == '\r')
            continue;
        if (c == '\n') {
            if (prefix == '=')
                return packet;
            std::puts("PUCK +");
            prefix = 0;
        } else if (!prefix)
            prefix = c;
        else if (packet.size() < 128 * 1024)
            packet.push_back(c);
    }
}
} // namespace

void serve(lv_display_t* display) {
    // The PC launcher normally supplies a standalone pack. If this flash
    // has a wheel from a USB install, follow its committed bank instead.
    try {
        std::string saved;
        if (wheel_record::readRecord(saved) && !saved.empty())
            remote_store::useBank(wheel_record::bank(nlohmann::json::parse(saved)));
    } catch (const std::exception&) {
        std::puts("Invalid saved remote selection");
    }
    std::unique_ptr<Dial> dial;
    {
        DisplayLock lock;
        auto* screen = lv_display_get_screen_active(display);
        lv_obj_set_style_bg_color(screen, lv_color_black(), 0);
        dial = std::make_unique<Dial>(screen, loadDrawing, remote_store::loadProfile);
    }
    std::printf("PUCK ready %s\n", esp_app_get_description()->project_name);
    for (;;) {
        const auto bytes = receive();
        try {
            const auto request = nlohmann::json::parse(bytes);
            nlohmann::json response;
            // Offline hardware checks use this UART request. Never enter the equipment loop.
            if (request.contains("measure_remote")) {
                DisplayLock lock;
                response = remote_store::measure(request.at("measure_remote").get<std::string>());
            } else {
                DisplayLock lock;
                if (const int steps = knob::takeSteps())
                    dial->turn(steps);
                response = dial->exchange(request);
                // Finish the LVGL draw before reporting the corresponding Webmin view.
                lv_refr_now(display);
            }
            std::printf("PUCK %s\n", response.dump(-1, ' ', true).c_str());
        } catch (const std::exception&) {
            std::puts("PUCK error");
        }
    }
}
} // namespace live_room
