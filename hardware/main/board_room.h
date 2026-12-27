#pragma once
#include <room_console.h>
#include "esp_idf/console.h"
#include <tuple>
#include <utility>

namespace trial {
// UART is the equipment side of the simulation. Only touch and the
// direction pins operate the dial. All three run on the LVGL task.
class BoardRoom {
    puck::DisplayStore& storage;

public:
    BoardRoom(puck::Millis now, puck::DisplayStore& store, sim::DialDefaults settings,
              const sim::MockEquipment::Snapshot* existing = nullptr)
        : storage(store), dial(puck::OutputLog::serial("SIM"), now, sim::MockPlayer::Clock::elapsed, &store,
                               std::move(settings), sendDraft, existing) {
        sim::reportSwitches(dial.defaults.switches, dial.devices.testSwitch());
        report();
        reportReadings(now);
    }

    bool settingsOk() {
        puck::Settings settings{};
        return storage.load(settings);
    }

    bool tick(puck::Millis now) { return tick(now, console.poll()); }

    bool tick(puck::Millis now, const char* line) {
        if (line)
            sim::roomEvent(dial, line, now);
        const bool redraw = dial.tick(now);
        if (line || state() != reported)
            report();
        reportReadings(now);
        return redraw;
    }

    sim::DemoDial dial;

private:
    static bool sendDraft(const std::string& json) { return std::printf("DRAFT %s\n", json.c_str()) >= 0; }

    dial_test::Console console;
    using State = std::tuple<bool, bool, bool, bool>;
    State reported{};
    std::string lastReadings;

    void reportReadings(puck::Millis now) {
        auto readings = sim::roomReadings(dial, now);
        if (readings == lastReadings)
            return;
        lastReadings.swap(readings);
        std::printf("READINGS\t%s\n", lastReadings.c_str());
    }

    State state() const {
        return {dial.worker.connected(), dial.devices.receiver().zone.power == denon::Power::on,
                dial.devices.replyArmed(), sim::canChangeTvLink(dial)};
    }

    void report() {
        reported = state();
        const auto [linked, on, armed, canChangeLink] = reported;
        const auto& input = dial.devices.receiver().zone.input;
        const auto next = dial.worker.inputs().next(input);
        std::printf("ROOM %d %d %d %d %u %s %s %d\n", linked, on, on && !next.empty() && next != input, armed,
                    unsigned(dial.devices.testSwitch()), sim::testName(dial.devices.test()),
                    sim::tvLinkName(dial.devices.tvLink()), canChangeLink);
    }
};
} // namespace trial
