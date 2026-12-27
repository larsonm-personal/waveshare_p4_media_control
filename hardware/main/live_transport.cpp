// ESP-EMU supplies the network and file adapters over UART. Only the public
// wheel, current observations and user input cross this link. No credentials.
#include "live_transport.h"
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
    std::unique_ptr<Dial> dial;
    image_remote::Profile active;
    std::string activeRole;
    {
        DisplayLock lock;
        auto* screen = lv_display_get_screen_active(display);
        lv_obj_set_style_bg_color(screen, lv_color_black(), 0);
        dial = std::make_unique<Dial>(screen);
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
                if (request.contains("handset")) {
                    const auto role = request.at("handset").get<std::string>();
                    if (role != activeRole) {
                        // The current pack is immutable until the next boot.
                        active = remote_store::load(role).profile;
                        activeRole = role;
                    }
                    response = dial->exchange(request, &active);
                } else {
                    response = dial->exchange(request);
                }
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
