// Synthetic receiver on lwIP loopback. No Wi-Fi, device address or credentials.
#include <denon/esp_idf.h>
#include "../step_fixture.h"
#include <freertos/FreeRTOS.h>
#include <freertos/task.h>
#include <cstdio>
#include <iterator>

namespace {
using namespace denon;
using namespace std::chrono_literals;
using Clock = std::chrono::steady_clock;

using sample::initial;
using sample::lower;
using sample::remote;
using sample::stepDown;

struct Exchange {
    constexpr Exchange(const Query& request, const char* body, unsigned delay = 0)
        : query(request), reply(body), delayMs(delay) {}
    const Query& query;
    const char* reply;
    unsigned delayMs;
};
const Exchange script[] = {
    {identity, sample::model}, // Reject an unexpected model before asking for zone data.
    {identity, sample::model},
    {mainZone, sample::disc},
    {diagnostics, sample::info},
    {mainZone, sample::disc},
    {mainZone, sample::disc},
    {diagnostics, sample::info},
    {mainZone, sample::player},
    {mainZone, sample::player},
    {diagnostics, nullptr},
    {mainZone, sample::player},
    {mainZone, "<rx>"},
    {identity, sample::model},
    {mainZone, sample::standby},
    {identity, sample::sources},
    {inputSettings, sample::labels},
    {sourceNames, sample::names},
    {inputAssign, sample::assignments},

    {identity, sample::model},
    {mainZone, initial.c_str()},
    {identity, "<Device_Info><ModelName>OTHER</ModelName></Device_Info>"},
    {identity, sample::model},
    {mainZone, remote.c_str()},
    {identity, sample::model},
    {mainZone, initial.c_str(), 600}, // Deadline during final check.
    {identity, sample::model},
    {mainZone, initial.c_str()},
    {stepDown, ""},
    {mainZone, lower.c_str()},

    // A separate trial applies the same step but drops the reply.
    {identity, sample::model},
    {mainZone, initial.c_str()},
    {identity, sample::model},
    {mainZone, initial.c_str()},
    {stepDown, nullptr},
    {identity, sample::model},
    {mainZone, lower.c_str()}};
size_t next = 0;
bool unexpected = false;

esp_err_t serve(httpd_req_t* request) {
    if (next >= std::size(script) || !sample::matches(request, script[next].query)) {
        unexpected = true;
        std::printf("Unexpected request %u %s (%u bytes)\n", unsigned(next + 1), request->uri,
                    unsigned(request->content_len));
        return ESP_FAIL;
    }
    const auto& step = script[next++];
    if (step.delayMs)
        vTaskDelay(pdMS_TO_TICKS(step.delayMs));
    if (&step.query == &stepDown) {
        std::printf("Receiver got GET %s (%u bytes)\n", request->uri, unsigned(request->content_len));
        if (!step.reply)
            return ESP_FAIL; // Close without replying after accepting the GET.
    }
    if (!step.reply) {
        httpd_resp_set_status(request, "404 Not Found");
        return httpd_resp_sendstr(request, "Diagnostics unavailable");
    }
    if (&step.query != &diagnostics)
        return httpd_resp_sendstr(request, step.reply);
    // Split a successful diagnostic response across HTTP chunks.
    if (httpd_resp_send_chunk(request, step.reply, 10) != ESP_OK ||
        httpd_resp_sendstr_chunk(request, step.reply + 10) != ESP_OK)
        return ESP_FAIL;
    return httpd_resp_send_chunk(request, nullptr, 0);
}

bool exerciseReader(uint16_t port) {
    if (EspReader("127.0.0.1", "OTHER", port).read())
        return false;
    std::puts("Model mismatch rejected");
    EspReader receiver("127.0.0.1", "AVR-X3900H", port);
    const auto disc = receiver.read();
    if (!disc || !sample::isDisc(*disc))
        return false;
    std::printf("%s / %.1f dB / %s %s / HDMI %s to %s\n", disc->zone.input.c_str(), *disc->zone.volumeDb,
                disc->signal->codec.c_str(), disc->signal->sampleRate.c_str(), disc->signal->hdmiIn.c_str(),
                disc->signal->hdmiOut.c_str());
    const auto changed = receiver.read();
    if (!changed || changed->zone.input != "MPLAY" || changed->signal)
        return false;
    std::puts("Input switched to MPLAY during diagnostics. Old signal discarded.");
    const auto missing = receiver.read();
    if (!missing || missing->zone.muted != true || missing->signal)
        return false;
    std::puts("Diagnostics unavailable. Main zone still readable.");
    if (receiver.readZone())
        return false;
    const auto off = receiver.read();
    if (!off || off->zone.power != Power::standby || off->signal)
        return false;
    std::puts("Invalid reply cleared. Receiver identified again in standby.");
    const auto inputs = receiver.readInputs();
    if (!sample::correctInputs(inputs) || inputs[0].hdmiPort != 2 || inputs[1].hdmiPort != 4 ||
        inputs[2].hdmiPort != 0)
        return false;
    std::puts("Read main-zone labels, visibility and assigned HDMI ports in standby.");
    return true;
}

bool exerciseStep(uint16_t port) {
    EspReceiver receiver("127.0.0.1", "AVR-X3900H", port);
    const auto before = receiver.readZone();
    if (!before || before->volumeDb != -45.0 || before->muted != false || !canReadSignal(*before))
        return false;
    const SetVolume target{*before->volumeDb - 0.5};
    auto send = [&](Clock::duration budget) {
        return receiver.sendIfUnchanged(target, *before, Clock::now() + budget);
    };
    if (send(0ms) != SendResult::skipped)
        return false; // Expired before polling.
    if (send(3s) != SendResult::skipped)
        return false; // Different model.
    if (send(3s) != SendResult::skipped)
        return false; // Volume changed on the remote.
    if (send(300ms) != SendResult::skipped)
        return false; // Expired during the zone read.
    std::puts("Wrong model, changed level and both expired deadlines blocked.");

    if (send(3s) != SendResult::acknowledged)
        return false;
    const auto after = receiver.readZone();
    if (!after || !sameSignalSource(*before, *after) || after->muted != false || after->volumeDb != -45.5)
        return false;
    std::puts("One step confirmed from -45.0 to -45.5 dB.");

    receiver.reset();
    const auto restart = receiver.readZone();
    if (!restart || !sameControlState(*before, *restart))
        return false;
    if (receiver.sendIfUnchanged(target, *restart, Clock::now() + 3s) != SendResult::uncertain)
        return false;
    const auto recovered = receiver.readZone();
    if (!recovered || !sameControlState(*after, *recovered))
        return false;
    std::puts("Lost reply. Fresh read found -45.5 dB without a second write.");
    return true;
}
} // namespace

extern "C" void app_main() {
    auto server = sample::startServer(serve);
    sample::registerStep(server, serve);
    // Web Control listens separately from the ordinary main-zone HTTP server.
    httpd_config_t config = HTTPD_DEFAULT_CONFIG();
    config.server_port = denon::webControlPort;
    ++config.ctrl_port;
    httpd_handle_t menu = nullptr;
    ESP_ERROR_CHECK(httpd_start(&menu, &config));
    httpd_uri_t inputs{};
    inputs.uri = "/ajax/inputs/get_config";
    inputs.method = HTTP_GET;
    inputs.handler = serve;
    ESP_ERROR_CHECK(httpd_register_uri_handler(menu, &inputs));
    const bool passed = exerciseReader(sample::port) && exerciseStep(sample::port);
    ESP_ERROR_CHECK(httpd_stop(menu));
    ESP_ERROR_CHECK(httpd_stop(server));
    std::printf("Denon loopback %s (%u/%u requests)\n",
                passed && !unexpected && next == std::size(script) ? "passed" : "failed", unsigned(next),
                unsigned(std::size(script)));
}
