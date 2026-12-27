#include "hid_panel.h"
#include <surface.h>
#include <cstdlib>
#include <fstream>
#include <iostream>

int main(int argc, char** argv) {
    trial::HidPanel dial;
    static dial_test::Surface::Frame frame;
    puck::Millis now = 0;
    dial_test::Surface screen(frame, [&](puck::Key key) { dial.press(key, now); });
    std::ofstream frames;
    if (argc > 1)
        frames.open(argv[1], std::ios::binary);
    auto draw = [&] {
        screen.show(dial.face);
        if (frames.is_open())
            frames.write(reinterpret_cast<const char*>(frame.pixels), sizeof frame.pixels);
    };
    auto step = [&](const char* command) {
        const std::string_view line(command);
        ++now;
        if (line.substr(0, 2) == "t ")
            screen.touchCommand(command);
        else if (line.substr(0, 2) == "k ")
            dial.turn(std::atoi(command + 2), now);
        else if (line == "w")
            dial.tick(now += 125);
        else if (!dial.event(line, now)) {
            std::cerr << "Unknown HID input " << line << '\n';
            std::exit(1);
        }
        draw();
    };
    draw();
    if (argc > 1) {
        for (int i = 2; i < argc; ++i)
            step(argv[i]);
        return frames.is_open() && frames.good() ? 0 : 1;
    }

    // The board only redraws on change. A static pairing prompt still needs
    // a countdown and must stop accepting replies at its deadline.
    step("t 233 143");
    if (!dial.state.requesting || dial.tick(now + 125) || !dial.tick(now + 1000) ||
        dial.face.menu.rows[3].note != "59 s left")
        return 1;
    if (!dial.tick(now += 60000) || dial.state.status != "Pairing timed out")
        return 1;
    step("match");
    if (!dial.state.comparison.empty() || dial.state.playerSaved)
        return 1;
    step("t 233 143");
    step("match");
    step("t 233 263");
    step("lan");
    step("t 233 323");
    step("t 233 233");
    step("t 233 233");
    if (dial.face.notice.empty() || dial.tick(now + 125) || !dial.tick(now + 1400) ||
        !dial.face.notice.empty())
        return 1;
    return 0;
}
