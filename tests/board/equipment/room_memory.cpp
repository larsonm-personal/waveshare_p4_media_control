#include "room_memory.h"
#include "ha_fixture.h"
#include <esp_timer.h>
#include <freertos/FreeRTOS.h>
#include <freertos/task.h>
#include <nlohmann/json.hpp>
#include <cstdio>
#include <unistd.h>

namespace av {
NLOHMANN_DEFINE_TYPE_NON_INTRUSIVE(TvSource, input, app)
} // namespace av

namespace sim {
// The test adapter owns the wire format. The room model has no JSON dependency.
NLOHMANN_DEFINE_TYPE_NON_INTRUSIVE(MockEquipment::Snapshot, on, tvOn, input, db, muted, sound, compression,
                                   dynamicVolume, dynamicEq, loudness, link, outlets, testId, test, tvSource)
} // namespace sim

namespace ota_trial {
namespace {
// Only on boot, before either the dial console or setup owns UART. Pull a
// chunk at a time so a large switch list fits through the UART receive FIFO.
std::string readRoom() {
    std::puts("SIMROOM?");
    std::string data;
    const auto deadline = esp_timer_get_time() + 500000;
    while (esp_timer_get_time() < deadline && data.size() < 16384) {
        char c;
        if (read(STDIN_FILENO, &c, 1) != 1) {
            vTaskDelay(1);
            continue;
        }
        if (c == '\n' || c == '\r')
            return data;
        data += c;
        if (data.size() % 64 == 0)
            std::puts("SIMROOM+");
    }
    return {};
}
} // namespace

std::optional<sim::MockEquipment::Snapshot> recallRoom(const sim::SceneSet& room) {
    const auto text = readRoom();
    if (text.empty())
        return {};
    try {
        const auto record = nlohmann::json::parse(text);
        if (record.contains("observed")) {
            // Start with this wheel's ordinary equipment defaults. Only known
            // observations replace them. A missing report never implies Off.
            const auto& seen = record.at("observed");
            auto state = sim::MockEquipment(room).snapshot(room);
            state.on = seen.value("on", state.on);
            state.tvOn = seen.value("tvOn", state.tvOn);
            state.tvSource = seen.value("tvSource", av::TvSource{});
            state.input = seen.value("input", state.input);
            state.db = seen.value("db", state.db);
            state.sound = seen.value("sound", state.sound);
            state.muted = seen.value("muted", state.muted);
            if (state.on && seen.contains("audio")) {
                const auto& audio = seen.at("audio");
                // Use the same Denon option names as scenes and the receiver recorder.
                if (auto c = denon::parseSetting("compression", audio.value("compression", "")))
                    state.compression = std::get<denon::Compression>(*c);
                if (auto v = denon::parseSetting("dynamic-volume", audio.value("dynamic_volume", "")))
                    state.dynamicVolume = std::get<denon::DynamicVolume>(*v);
                state.dynamicEq = audio.value("dynamic_eq", state.dynamicEq);
                state.loudness = audio.value("loudness", state.loudness);
            }
            if (seen.contains("outlets"))
                for (auto& [id, on] : state.outlets)
                    on = seen.at("outlets").value(id, on);
            std::puts("OTA equipment imported");
            return state;
        }
        auto state = record.get<sim::MockEquipment::Snapshot>();
        lan::ha_fixture::restore(record.value("ha", 1u));
        std::puts("OTA equipment restored");
        return state;
    } catch (const std::exception&) {
        std::puts("OTA equipment unavailable");
        return {};
    }
}

void rememberRoom(const sim::DemoDial& dial) {
    static std::string last;
    nlohmann::json state = dial.devices.snapshot(dial.defaults);
    state["ha"] = lan::ha_fixture::states();
    auto next = state.dump(-1, ' ', true);
    if (next == last)
        return;
    last.swap(next);
    std::printf("SIMROOM %s\n", last.c_str());
}
} // namespace ota_trial
