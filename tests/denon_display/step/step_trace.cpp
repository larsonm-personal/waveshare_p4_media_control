#include "step_dial.h"
#include <surface.h>
#include <cstdlib>
#include <fstream>
#include <iostream>
#include <string_view>

#define CHECK(test)                                                                                          \
    do {                                                                                                     \
        if (!(test)) {                                                                                       \
            std::cerr << "Step failed at " << __LINE__ << " " #test "\n";                                    \
            return 1;                                                                                        \
        }                                                                                                    \
    } while (false)

int main(int argc, char** argv) {
    static dial_test::Surface::Frame frame;
    trial::StepDial dial;
    auto& controller = dial.controller;
    denon::Zone zone{denon::Power::on, "BD", -45.0, false, "Stereo"};
    puck::Millis now = 0;
    dial_test::Surface screen(frame, [&](puck::Key key) { dial.press(key, now); });
    std::ofstream frames;
    if (argc > 1) {
        frames.open(argv[1], std::ios::binary);
        CHECK(frames.good());
    }

    // Reproduce the board's gestures and completed observations. The P4
    // obtains its observations from EspReceiver over the real HTTP stack.
    unsigned writes = 0;
    auto input = [&](const char* command) {
        const std::string_view line(command);
        ++now;
        if (line.substr(0, 2) == "t ")
            screen.touchCommand(command);
        else if (line.substr(0, 2) == "k ")
            dial.turn(std::atoi(command + 2), now);
        else if (line == "expire") {
            for (int i = 0; i < 10; ++i) {
                now += 1000;
                controller.record(zone, now, now);
            }
        } else if (line == "blocked" || line == "disconnect") {
            controller.finish({{}, denon::SendResult::skipped}, now, now);
            if (line == "blocked")
                zone.volumeDb = -47.0;
            controller.record(zone, now, now);
        } else if (line == "takeover") {
            zone.volumeDb = -47.0;
            controller.record(zone, now, now);
        } else if (line == "ack" || line == "lost" || line == "input") {
            if (line == "input")
                zone.input = "MPLAY";
            zone.volumeDb = -45.5;
            controller.finish(
                {zone, line == "lost" ? denon::SendResult::uncertain : denon::SendResult::acknowledged}, now,
                now);
        } else if (line == "delayed") {
            controller.finish({zone, denon::SendResult::acknowledged}, now, now);
        } else if (line == "read") {
            now += 250;
            controller.record(zone, now, now);
        } else if (line == "lower" || line == "late") {
            now += line == "late" ? 3000 : 250;
            zone.volumeDb = -45.5;
            controller.record(zone, now, now);
        } else {
            std::cerr << "Unknown trace command " << line << '\n';
            std::exit(1);
        }
        if (controller.dispatch(now))
            ++writes;
        dial.refresh(now);
        screen.show(dial.face);
        if (frames.is_open())
            frames.write(reinterpret_cast<const char*>(frame.pixels), sizeof frame.pixels);
    };
    input("read");
    if (argc > 1) {
        for (int i = 2; i < argc; ++i)
            input(argv[i]);
        frames.close();
        CHECK(frames.good());
        return 0;
    }
    // A source or mute change can arrive without a volume change.
    zone.input = "MPLAY";
    ++now;
    controller.record(zone, now, now);
    CHECK(dial.refresh(now) && dial.face.source == "MPLAY");
    zone.input = "BD";
    input("read");
    input("k -1");
    input("t 233 55");
    CHECK(dial.face.stepAction == puck::Key::cancelStep);
    input("t 233 55");
    input("k -1");
    input("t 233 55");
    input("expire");
    input("k -1");
    CHECK(!writes && dial.face.stepAction == puck::Key::armStep);
    input("t 233 55");
    input("k -6");
    input("lost");
    input("t 233 55");
    input("k -1");
    CHECK(writes == 1 && dial.face.audio == "Not confirmed" && dial.face.volume == "-45.5");
    return 0;
}
