#include "receiver.h"
#include "large_reply.h"
#include "esp_idf/loopback.h"
#include <denon/esp_idf.h>
#include <freertos/FreeRTOS.h>
#include <freertos/event_groups.h>
#include <freertos/task.h>
#include <atomic>
#include <cstdio>
#include <cstring>
#include <utility>

namespace trial {
namespace {
std::atomic<Reply> scenario{Reply::disc};
constexpr EventBits_t held = BIT0, resume = BIT1, complete = BIT2;
EventGroupHandle_t events;
TaskHandle_t worker;
bool combined;
std::optional<denon::Zone> detailsFrom;
std::optional<denon::Reading> result;

esp_err_t serve(httpd_req_t* req) {
    if (sample::matches(req, denon::identity))
        return httpd_resp_sendstr(req, sample::model);
    if (sample::matches(req, denon::diagnostics)) {
        if (scenario == Reply::slowSignal) {
            xEventGroupSetBits(events, held);
            vTaskDelay(pdMS_TO_TICKS(1500));
            scenario = Reply::disc;
        }
        if (scenario == Reply::change) {
            // Answer for BD, but the confirming zone read will see MPLAY.
            scenario = Reply::player;
            return httpd_resp_sendstr(req, sample::info);
        }
        if (scenario == Reply::disc)
            return httpd_resp_sendstr(req, sample::info);
        if (scenario == Reply::large) {
            const auto xml = trial::largeReply();
            std::printf("Diagnostics bytes=%u\n", unsigned(xml.size()));
            return httpd_resp_send(req, xml.data(), xml.size());
        }
        httpd_resp_set_status(req, "404 Not Found");
        return httpd_resp_sendstr(req, "No diagnostics");
    }
    if (!sample::matches(req, denon::mainZone))
        return ESP_FAIL;
    if (scenario == Reply::timeout) {
        // Send a valid reply after the reader's two-second socket timeout.
        scenario = Reply::lost;
        vTaskDelay(pdMS_TO_TICKS(2400));
        return httpd_resp_sendstr(req, sample::disc);
    }
    if (scenario == Reply::slow) {
        xEventGroupSetBits(events, held);
        vTaskDelay(pdMS_TO_TICKS(1500));
        scenario = Reply::player;
    }
    if (scenario == Reply::hold) {
        // Acknowledge the pause only after the real HTTP query reaches us.
        xEventGroupSetBits(events, held);
        const auto bits = xEventGroupWaitBits(events, resume, pdTRUE, pdFALSE, pdMS_TO_TICKS(1800));
        scenario = (bits & resume) ? Reply::player : Reply::lost;
    }
    if (scenario == Reply::lost) {
        httpd_resp_set_status(req, "503 Service Unavailable");
        return httpd_resp_sendstr(req, "Main zone unavailable");
    }
    return httpd_resp_sendstr(req, scenario == Reply::standby  ? sample::standby
                                   : scenario == Reply::player ? sample::player
                                                               : sample::disc);
}

void readReceiver(void*) {
    denon::EspReader reader("127.0.0.1", "AVR-X3900H", sample::port);
    for (;;) {
        ulTaskNotifyTake(pdTRUE, portMAX_DELAY);
        if (combined) {
            result = reader.read();
        } else if (detailsFrom) {
            result = reader.readDetails(*detailsFrom);
        } else {
            auto zone = reader.readZone();
            if (zone)
                result = denon::Reading{std::move(*zone), {}};
            else
                result.reset();
        }
        xEventGroupSetBits(events, complete);
    }
}

} // namespace

std::optional<Reply> request(const char* line) {
    if (!std::strcmp(line, "disc"))
        return Reply::disc;
    if (!std::strcmp(line, "large"))
        return Reply::large;
    if (!std::strcmp(line, "player"))
        return Reply::player;
    if (!std::strcmp(line, "standby"))
        return Reply::standby;
    if (!std::strcmp(line, "slow"))
        return Reply::slow;
    if (!std::strcmp(line, "signal"))
        return Reply::slowSignal;
    if (!std::strcmp(line, "change"))
        return Reply::change;
    if (!std::strcmp(line, "hold"))
        return Reply::hold;
    if (!std::strcmp(line, "lost"))
        return Reply::lost;
    if (!std::strcmp(line, "timeout"))
        return Reply::timeout;
    return {};
}

void startReceiver() {
    events = xEventGroupCreate();
    sample::startServer(serve);
    if (xTaskCreate(readReceiver, "denon", 8192, nullptr, 2, &worker) != pdPASS)
        abort();
}

void requestRead(Reply reply) {
    combined = true;
    scenario = reply;
    xEventGroupClearBits(events, resume);
    xTaskNotifyGive(worker);
}

void requestPoll(std::optional<Reply> reply, std::optional<denon::Zone> details) {
    if (reply)
        scenario = *reply;
    combined = false;
    detailsFrom = std::move(details);
    xTaskNotifyGive(worker);
}

void releaseReply() {
    xEventGroupSetBits(events, resume);
}

Response pollReceiver() {
    // One outstanding request. Only the completion bit hands the result
    // back to the display owner, until it requests the next read.
    const auto bits = xEventGroupClearBits(events, held | complete);
    Response response;
    response.held = bits & held;
    response.complete = bits & complete;
    if (response.complete)
        response.reading = std::move(result);
    return response;
}
} // namespace trial
