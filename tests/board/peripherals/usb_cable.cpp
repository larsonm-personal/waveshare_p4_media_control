// Test-only bulk endpoint for a separate PC process. ESP-EMU accepts raw
// input through UART0. Replies are hex so they survive the text log.
// The board application has no console route into the installer.
#include "clients/host.h"
#include "updates/session.h"
#include <usb_upload.h>
#include <esp_timer.h>
#include <freertos/FreeRTOS.h>
#include <freertos/task.h>
#include <hal/uart_ll.h>
#include <cstdio>

namespace ota_trial {
void cableReply(firmware::Bytes bytes) {
    constexpr char hex[] = "0123456789abcdef";
    std::string line;
    line.reserve(bytes.size() * 2);
    for (auto b : bytes) {
        line += hex[b >> 4];
        line += hex[b & 15];
    }
    std::printf("OTA bulk %s\n", line.c_str());
}

bool uploadCable() {
    auto& t = maintenance::job;
    firmware::usb::Upload device(maintenance::image);
    auto* port = UART_LL_GET_HW(0);
    uint8_t packet[512];
    auto last = esp_timer_get_time();
    std::printf("OTA bulk ready\n");
    while (!t.cancel) {
        // Read directly so no newline conversion changes binary frames.
        const auto n = std::min<size_t>(uart_ll_get_rxfifo_len(port), sizeof(packet));
        if (!n) {
            if (esp_timer_get_time() - last > 5000000)
                return t.fail("USB link timed out");
            vTaskDelay(1);
            continue;
        }
        uart_ll_read_rxfifo(port, packet, n);
        last = esp_timer_get_time();
        const auto reply = device.receive({packet, n});
        if (reply.empty())
            continue;
        cableReply(reply);
        if (device.problem())
            return t.fail(device.problem());
        if (device.pending())
            return true;
        if (!t.progress(firmware::received(), device.length()))
            break;
    }
    return t.fail("Transfer cancelled");
}
} // namespace ota_trial
