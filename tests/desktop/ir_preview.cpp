#include "config/config_store.h"
#include "simulator/room.h"
#include "dial_fixture.h"
#include <iostream>
#include <string_view>

using namespace sim;
#define CHECK(test)                                                                                          \
    do {                                                                                                     \
        if (!(test)) {                                                                                       \
            std::cerr << "IR preview failed " #test "\n";                                                    \
            return 1;                                                                                        \
        }                                                                                                    \
    } while (false)

// Load the wheel on Windows and exercise the compiled copy through raw panel taps.
int main(int argc, char** argv) {
    CHECK(argc == 2);
    std::vector<std::string> windows, firmware;
    Room room(parseConfig(readSettings(argv[1])), {}, TvLink::independent, {},
              puck::OutputLog([&](const auto& line) { windows.push_back(line); }), 0,
              MockPlayer::Clock::fixed);
    dial_test::Dial dial(puck::OutputLog([&](const auto& line) { firmware.push_back(line); }));
    const auto& f = dial.state();
    Millis now = 0;
    auto same = [&] {
        const auto win = room.snapshot(now).face;
        return win.pages.home.ring == f.pages.home.ring && win.pages.home.labels == f.pages.home.labels &&
               win.notice == f.notice && win.time == f.time && win.playing == f.playing &&
               win.view == f.view && windows == firmware;
    };
    auto tap = [&](Key key, const char* command) {
        room.press(key, ++now);
        dial.command(command);
    };

    CHECK(same() && f.pages.home.labels[0] == "AVR info");
    tap(Key::irTop, "t 233 55");
    CHECK(same() && f.notice == "IR preview  /  AVR info" && std::string_view(dial.phase()) == "preview");
    CHECK(windows.size() == 1 && windows.back().find("Denon/DNK-04-01  /  INFO / OSD") != std::string::npos);
    const auto revision = dial.revision();
    for (int i = 0; i < 28; ++i) {
        room.update(now += 125);
        dial.command("w");
        CHECK(same());
    }
    CHECK(f.notice.empty() && std::string_view(dial.phase()) == "ready" && dial.revision() == revision + 1);
    tap(Key::irLeft, "t 55 233");
    CHECK(same() && f.notice == "IR preview  /  Menu" && windows.size() == 2);
    CHECK(windows.back().find("Panasonic") != std::string::npos);
    tap(Key::irRight, "t 411 233");
    CHECK(same() && f.notice == "IR preview  /  Sample" && windows.size() == 3);
    CHECK(windows.back().find("(right)  Private frame  /  No signal sent") != std::string::npos);
    CHECK(windows.back().find("Sample") == std::string::npos);
    tap(Key::scenes, "t 233 411");
    CHECK(same() && f.view == View::scenes);
    tap(Key::home, "t 233 411");
    CHECK(same() && f.view == View::home && f.notice.empty());
}
