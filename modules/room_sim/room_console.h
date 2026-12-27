#pragma once
#include "demo_dial.h"
#include <charconv>
#include <cstdio>
#include <string_view>

namespace sim {
// The two simulated displays use the same numbered outlets. Only public
// labels go over the console. There is no equipment address or live client.
inline void reportSwitches(const Switches& switches, std::size_t selected) {
    for (std::size_t i = 0; i < switches.size(); ++i)
        std::printf("SWITCH %u %d %s\n", unsigned(i), int(i == selected), switches[i].label.c_str());
}

// One snapshot after a room poll. The fixed fields contain only public
// names. Switch readings follow the slots announced by SWITCH at boot.
inline std::string roomReadings(const DemoDial& dial, puck::Millis now) {
    auto line = dial.home.publicInput();
    line += '\t';
    line += dial.home.tv;
    line += '\t';
    line += dial.home.playback;
    line += '\t';
    line += dial.home.audioSummary;
    for (std::size_t slot = 0; slot < dial.defaults.switches.size(); ++slot) {
        line += '\t';
        line += switchReading(dial.worker, slot, now);
    }
    return line;
}

struct SwitchTest {
    std::size_t slot;
    MockEquipment::PlugTest mode;
};

inline std::optional<SwitchTest> switchTest(std::string_view args, std::size_t count) {
    std::size_t slot;
    const auto end = args.data() + args.size();
    const auto parsed = std::from_chars(args.data(), end, slot);
    if (parsed.ec != std::errc{} || slot >= count || parsed.ptr == end || *parsed.ptr != ' ')
        return {};
    if (auto mode = parseTest(args.substr(parsed.ptr + 1 - args.data())))
        return SwitchTest{slot, *mode};
    return {};
}

inline bool canChangeTvLink(const DemoDial& dial) {
    // A disconnect can leave a previously accepted write on the equipment.
    return dial.worker.canReconfigure() && dial.devices.inFlight().device == av::Device::none;
}

// Equipment events never count as dial input. The caller polls the room
// afterwards, so a handheld change is invisible to a disconnected dial.
inline bool roomEvent(DemoDial& dial, std::string_view line, puck::Millis now) {
    auto& worker = dial.worker;
    auto& devices = dial.devices;
    if (line == "n")
        worker.setConnected(!worker.connected(), now);
    else if (line == "i")
        devices.remoteInput(now, worker.output);
    else if (line == "h")
        devices.remoteQuieter(now, worker.output);
    else if (line == "l")
        devices.dropLevelReply(now, worker.output);
    else if (line.substr(0, 4) == "cec ") {
        const auto link = tvLinkFromName(line.substr(4));
        if (!link || *link == devices.tvLink())
            return true;
        const bool guard = dial.defaults.timing.linkedTv || *link != TvLink::independent;
        if (canChangeTvLink(dial) && worker.changeTvGuard(guard)) {
            devices.setTvLink(*link);
            worker.output.line(now, std::string("HDMI-CEC. ") + tvLinkDescription(*link));
        } else {
            worker.output.line(now, "HDMI-CEC unchanged. Wait for the room to be ready.");
        }
    } else if (line.substr(0, 2) == "s ") {
        auto test = switchTest(line.substr(2), dial.defaults.switches.size());
        if (!test)
            return false;
        devices.setPlugTest(test->mode, test->slot);
        worker.output.line(now, devices.testLabel(dial.defaults));
    } else
        return false;
    return true;
}
} // namespace sim
