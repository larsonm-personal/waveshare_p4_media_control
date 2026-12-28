#include "dial_fixture.h"
#include "memory_display.h"
#include <fstream>
#include <iostream>
#include <string_view>

using namespace puck;
#define CHECK(test)                                                                                          \
    do {                                                                                                     \
        if (!(test)) {                                                                                       \
            std::cerr << "Dial failed at line " << __LINE__ << " " #test "\n";                               \
            return 1;                                                                                        \
        }                                                                                                    \
    } while (false)

int main(int argc, char** argv) {
    std::vector<std::string> lines;
    const std::string_view mode = argc > 2 ? argv[2] : "";
    const bool useElapsed = mode == "--board" || mode == "--elapsed";
    dial_test::MemoryDisplay storage;
    sim::DemoDial::DraftOutput acceptDraft = [](const std::string& json) { return !json.empty(); };
    dial_test::Dial dial(OutputLog([&](const std::string& line) { lines.push_back(line); }),
                         useElapsed ? sim::MockPlayer::Clock::elapsed : sim::MockPlayer::Clock::fixed,
                         mode == "--board" ? &storage : nullptr, mode == "--board" ? acceptDraft : nullptr);
    // Match the station page and Settings scrollbar in the board build.
    if (mode == "--board")
        dial.enableNetworkInfo();
    const auto& f = dial.state();
    std::ofstream frames;
    if (argc >= 2) {
        frames.open(argv[1], std::ios::binary);
        CHECK(frames.good());
    }
    // The P4 runner replays these exact commands. Capture every frame,
    // including unchanged ones, so duplicate and missed input is visible.
    auto step = [&](const char* command) {
        if (*command)
            dial.command(command);
        std::cout << command << '|' << dial.revision() << ' ' << dial.page() << ' ' << dial.source() << ' '
                  << f.volume << ' ' << f.playing << ' ' << f.muted << ' ' << f.list.first << ' '
                  << dial.phase() << ' ' << f.controls.navigation;
        for (const auto& line : lines)
            std::cout << '|' << line;
        std::cout << '\n';
        lines.clear();
        if (frames.is_open())
            frames.write(reinterpret_cast<const char*>(dial.pixels()), dial.side * dial.side * 2);
    };

    auto settle = [&] {
        for (unsigned i = 0; i < 120 && dial.pending(); ++i)
            step("w");
        return !dial.pending() && dial.decision().phase == av::Phase::ready;
    };
    step("");
    // The board check supplies a short input trace and compares its panel
    // output with these native frames. No arguments runs the full suite.
    if (argc > 2) {
        for (int i = useElapsed ? 3 : 2; i < argc; ++i)
            step(argv[i]);
        CHECK(frames.good());
        return 0;
    }
    CHECK(f.playing && f.volume == "-32.0");
    step("t 0 0");
    CHECK(dial.revision() == 1);
    step("t 233 54");
    CHECK(!f.muted && dial.pending());
    CHECK(settle() && f.muted);
    step("t 233 54");
    CHECK(settle() && !f.muted);
    step("d 233 233");
    step("d 233 233");
    step("u 233 233");
    CHECK(!f.muted && !f.playing);
    step("k 2");
    step("k -2");
    CHECK(!dial.pending() && f.volume == "-32.0");
    step("k -3");
    CHECK(f.volume == "-32.0" && dial.pending());
    step("w");
    CHECK(f.volume == "-32.0" && dial.pending());
    CHECK(settle() && f.volume == "-33.5");
    step("k 150");
    CHECK(settle() && f.volume == "-30.5");
    step("k -220");
    CHECK(settle() && f.volume == "-33.5");
    step("k 3");
    CHECK(settle() && f.volume == "-32.0");
    step("b");
    CHECK(f.screen == Screen::dark);
    step("t 233 233");
    CHECK(f.screen == Screen::awake && !f.playing);
    step("b");
    step("h"); // The handheld changed the receiver during screen off.
    CHECK(f.volume == "-32.0" && f.screen == Screen::dark);
    step("k 1");
    CHECK(f.screen == Screen::awake && f.volume == "--" && dial.pending());
    step("w");
    CHECK(f.volume == "-34.0" && dial.pending());
    CHECK(settle() && f.volume == "-33.5");
    step("l"); // Lose one reply. Do not replay the queued turn.
    step("k -1");
    step("w");
    step("k 3");
    CHECK(settle() && f.volume == "-34.0");
    step("d 233 411");
    step("d 233 411");
    step("u 233 411");
    CHECK(f.view == View::scenes);
    step("t 233 411");
    CHECK(f.view == View::settings);
    step("d 233 320");
    step("c");
    CHECK(f.list.first == 0 && f.settings.volumeRing && f.settings.showAudio);
    step("d 233 320");
    step("d 233 220");
    CHECK(f.list.position() == 100);
    step("u 233 220");
    CHECK(f.list.position() == 100 && f.settings.volumeRing && f.settings.showAudio);
    step("t 233 263");
    CHECK(!f.settings.showAudio);
    step("k 1");
    CHECK(f.list.position() == 80 && f.volume == "-34.0" && !dial.pending());
    step("t 233 411");
    step("t 336 336");
    CHECK(dial.pending() && !f.controls.playback);
    CHECK(settle());
    CHECK(f.active == Scene::phone && f.view == View::home && f.video.empty());
    CHECK(f.audio == "Stereo" && f.detail == "Night Train");
    step("t 411 233");
    CHECK(f.progress == 48 && f.detail == "Blue Hour");
    step("t 55 233");
    CHECK(f.progress == 38 && f.detail == "Night Train");
    step("t 233 411");
    step("t 233 233");
    CHECK(f.active == Scene::off && !f.canTurnOff && f.detail != "Night Train");
    CHECK(settle());
    CHECK(f.source == "Room" && f.audio == "Room off" && f.detail.empty());
    step("t 130 130");
    CHECK(settle());
    CHECK(f.active == Scene::disc && f.controls.playback && !f.video.empty());
    step("t 233 411");
    step("t 336 130");
    CHECK(settle());
    CHECK(f.active == Scene::shield);
    step("r");
    CHECK(f.view == View::keypad && f.controls.navigation);
    step("t 345 233");
    CHECK(f.highlight == Key::navRight);
    step("t 233 233");
    CHECK(f.highlight == Key::select && f.playing);
    step("d 233 411");
    step("d 233 411");
    step("u 233 411");
    CHECK(!f.playing && f.highlight == Key::play);
    step("t 121 139");
    CHECK(f.highlight == Key::navBack && f.view == View::keypad);
    step("t 345 139");
    CHECK(f.highlight == Key::navHome && f.view == View::keypad);
    step("t 233 55");
    CHECK(f.view == View::home && f.controls.navigation && f.highlight == Key::none);
    step("t 233 411");
    step("t 233 411");
    step("k -15");
    CHECK(f.list.first == 4);
    step("t 233 263");
    CHECK(f.view == View::switches && f.menu.title == "Switches");
    step("t 233 203");
    CHECK(f.menu.title == "Plug B" && f.menu.rows[2].title == "All off");
    step("t 233 143");
    step("k -1");
    step("t 233 263");
    CHECK(f.menu.title == "Link outlet?" && f.menu.rows[1].title == "#4  Side table");
    step("t 233 263");
    CHECK(f.menu.title == "Link outlet?");
    step("t 233 323");
    CHECK(f.menu.title == "Plug B" && f.menu.rows[0].title == "#4  Side table");
    step("t 233 143");
    step("t 233 143");
    step("t 233 263");
    CHECK(f.menu.rows[0].title == "Link outlet");
    step("k -2");
    step("t 233 263");
    CHECK(f.menu.title == "Shield" && f.menu.rows[1].title == "Audio on");
    step("t 233 411");
    CHECK(f.menu.title == "Plug B" && f.list.first == 2);
    step("t 233 411");
    step("t 233 411");
    CHECK(f.view == View::settings && f.list.first == 4 && f.volume == "-34.0");
    step("t 233 323");
    CHECK(f.restore == Restore::confirm);
    step("t 233 411"); // Cancel keeps the current preferences.
    CHECK(f.restore == Restore::ready && !f.settings.showAudio);
    step("t 233 323");
    step("t 233 263");
    CHECK(f.view == View::home && f.active == Scene::shield && f.settings.showAudio);
    CHECK(f.list.first == 0 && !f.playing && f.volume == "-34.0" && !f.sceneTiles[1].selected);
    step("t 233 233");
    const auto beforeTrial = dial.revision();
    for (const auto* command : {"f", "f 0 normal", "f 1 slow", "f 0 lost", "f 1 stale", "f 0 stuck",
                                "f 99 lost", "f 1 invalid", "f x stuck"}) {
        step(command);
        // step can redraw through LVGL callbacks. These commands must leave the frame unchanged.
        // cppcheck-suppress knownConditionTrueFalse
        CHECK(dial.revision() == beforeTrial && !dial.pending() && f.active == Scene::shield);
    }
    CHECK(f.view == View::home && f.playing && f.volume == "-34.0");

    // Replace shutdown while the second plug request is outstanding.
    step("t 233 411");
    step("t 233 233");
    step("f 1 lost"); // Do not borrow a pending scene's write.
    step("w");
    CHECK(dial.decision().command.device == av::Device::outlet && dial.decision().command.slot == 1);
    step("t 130 336");
    CHECK(dial.decision().phase == av::Phase::finishing && !f.controls.playback);
    CHECK(f.audio == "Switching to Roku" && f.video.empty());
    CHECK(settle() && f.active == Scene::roku);

    // Replace another shutdown during the off lead. Keep the receiver on.
    step("t 233 411");
    step("t 233 233");
    step("w");
    step("w");
    CHECK(dial.decision().phase == av::Phase::lead && f.notice == "Denon off");
    const auto countdownFrame = dial.revision();
    const auto delay = dial.decision().remaining;
    for (Millis elapsed = 125; elapsed < delay; elapsed += 125)
        step("w");
    CHECK(dial.decision().phase == av::Phase::lead && f.detail == "in 1 s");
    CHECK(dial.revision() == countdownFrame + 2);
    step("t 336 130");
    CHECK(settle() && f.active == Scene::shield && f.controls.playback);
    CHECK(f.sceneTiles[1].selected && f.preset == "Shield");
    step("r");
    step("n");
    CHECK(f.preset.empty());
    CHECK(f.view == View::home && f.source == "Unknown" && f.audio == "Disconnected");
    CHECK(f.time.empty() && f.video.empty() && f.progress == -1 && !f.controls.volume);
    step("i");
    step("i");
    step("i"); // Shield -> Roku -> Phone -> Blu-ray on the remote.
    CHECK(f.active == Scene::off && !f.controls.playback && !dial.pending());
    step("n");
    CHECK(f.source == "Blu-ray" && f.time.empty() && !f.controls.playback);
    CHECK(settle() && f.active == Scene::disc && !f.sceneTiles[0].selected);
    const auto discTime = f.time;
    step("n");
    step("i"); // Disc -> Shield while disconnected.
    step("n");
    CHECK(f.source == "Media Player" && f.time.empty() && f.video.empty());
    CHECK(settle() && f.active == Scene::shield && !f.sceneTiles[1].selected);
    CHECK(!f.time.empty() && f.time != discTime);
    step("t 233 411");
    step("t 233 411");
    step("k -12");
    step("t 233 263");
    step("t 233 263"); // New scene
    step("t 233 203"); // Shield
    CHECK(f.menu.title == "Scene draft" && f.menu.rows[2].note == "Audio on");
    step("t 233 263");
    step("t 233 203");
    step("t 233 411");
    step("t 233 203");
    step("t 233 143");
    step("t 233 411");
    step("t 233 411");
    step("t 233 263");
    CHECK(f.menu.rows[1].note == "Audio off" && f.menu.rows[2].note == "None");
    step("t 233 323");
    step("t 233 143");
    CHECK(settle() && f.active == Scene::shield && !f.sceneTiles[1].selected);
    CHECK(f.source == "Shield" && f.preset == "Shield draft" && f.notice.empty());

    // Re-enable both plugs before rehearsing TV standby. Changing the
    // mock wiring must not start a scene or erase a confirmed choice.
    step("t 233 411");
    step("t 336 130");
    CHECK(settle() && f.sceneTiles[1].selected);
    step("cec standby");
    CHECK(!dial.pending() && f.sceneTiles[1].selected);
    step("s 1 stuck");
    step("t 233 411");
    step("t 336 336");
    step("w");
    step("w 4100");
    step("w 4100");
    step("w 4100");
    CHECK(dial.decision().phase == av::Phase::failed && f.notice == "Plug B timed out");
    step("cec independent");
    CHECK(dial.decision().phase == av::Phase::failed);
    step("s 1 normal");
    step("t 233 411");
    step("t 336 336");
    step("w");
    CHECK(f.notice == "TV off in 3 s");
    step("w 3000");
    CHECK(dial.decision().command.device == av::Device::tv && !f.controls.volume);
    step("cec independent"); // Cannot detach while TV standby is in flight.
    step("w");
    CHECK(dial.decision().command.device == av::Device::receiver);
    CHECK(dial.decision().command.power == av::Power::on);
    CHECK(settle() && f.active == Scene::phone && f.sceneTiles[3].selected);
    step("cec independent");
    CHECK(f.sceneTiles[3].selected);
    if (frames.is_open()) {
        frames.close();
        CHECK(frames.good());
    }
}
