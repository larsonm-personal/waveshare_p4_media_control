#include "config/config_store.h"
#include "simulator/room.h"
#include "dial_fixture.h"
#include "memory_display.h"
#include <room_console.h>
#include <algorithm>
#include <iostream>
#include <stdexcept>

using namespace sim;
#define CHECK(test)                                                                                          \
    do {                                                                                                     \
        if (!(test))                                                                                         \
            throw std::runtime_error(#test);                                                                 \
    } while (false)

// Callbacks append to the log during ticks and gestures. Check that quiet UI actions send nothing.
static bool noOutputSince(const std::vector<std::string>& log, std::size_t count) {
    return log.size() == count;
}

static void compressionButtons() {
    using denon::Compression;
    auto wheel = factoryDial();
    wheel.setHomeButton(0, equipment_button::Button{equipment_button::ChooseCompression{}, ""});
    wheel.setHomeButton(1, equipment_button::Button{Compression::medium, ""});
    wheel.setHomeButton(3, equipment_button::Button{Compression::off, "Movie"});
    std::vector<std::string> lines;
    DemoDial dial(puck::OutputLog([&](const auto& line) { lines.push_back(line); }), 0,
                  MockPlayer::Clock::fixed, nullptr, wheel);
    const auto& avr = dial.devices.receiver();
    const auto before = dial.devices.snapshot(wheel);
    dial.devices.setSwitchServiceOnline(false);
    const auto settingsRows = dial.face.list.count;
    const auto start = lines.size();
    dial.press(Key::equipmentTop, 1);
    CHECK(dial.face.view == View::choices && dial.face.choices.title == "Compression");
    CHECK(dial.face.choices.rows.at(dial.face.choices.current).title ==
          denon::name(*avr.signal->compression));
    dial.turn(-3, 2);
    CHECK(dial.face.list.position() == 60 && !dial.level.pending());
    dial.press(Key::back, 3);
    CHECK(dial.face.view == View::home && dial.face.list.count == settingsRows);
    CHECK(noOutputSince(lines, start) && !dial.worker.goals.receiver.pending());

    dial.press(Key::equipmentTop, 4);
    dial.press(Key::row3, 5); // Medium via the picker, then the same fixed button.
    CHECK(dial.face.view == View::home && dial.worker.goals.receiver.pending());
    dial.press(Key::equipmentRight, 6);
    dial.tick(130);
    CHECK(denon::matches(avr, Compression::medium).value_or(false));
    CHECK(!dial.face.warning && dial.face.notice.find("confirmed") != std::string::npos);
    CHECK(dial.home.audioSummary.find("Compression Medium") != std::string::npos);
    const auto after = dial.devices.snapshot(wheel);
    CHECK(before.on == after.on && before.input == after.input && before.sound == after.sound);
    CHECK(before.db == after.db && before.muted == after.muted && before.loudness == after.loudness);
    CHECK(before.dynamicVolume == after.dynamicVolume && before.dynamicEq == after.dynamicEq);
    CHECK(before.tvOn == after.tvOn && before.outlets == after.outlets);
    CHECK(!dial.worker.goals.receiver.pending());
    dial.press(Key::equipmentRight, 130);
    CHECK(std::count_if(lines.begin(), lines.end(), [](const auto& line) {
              return line.find("Sent Denon compression Medium") != std::string::npos;
          }) == 1);
    CHECK(lines.back().find("already set") != std::string::npos);

    // A new goal waits for the already accepted change and rechecks its result.
    dial.press(Key::equipmentLeft, 130);
    dial.press(Key::equipmentRight, 131);
    dial.tick(255);
    CHECK(avr.signal->compression == Compression::off);
    dial.tick(380);
    CHECK(avr.signal->compression == Compression::medium);
    dial.devices.setSwitchServiceOnline(true);
    dial.press(Key::scenes, 401);
    dial.press(Key::scene2, 402);
    for (Millis now = 527; now < 6000 && dial.worker.pending(); now += 125)
        dial.tick(now);
    CHECK(!dial.worker.pending() && dial.worker.status().phase == av::Phase::ready);
    CHECK(avr.signal->compression == Compression::off);
    CHECK(dial.worker.target().id == "shield");
    dial.tick(5999);
    dial.press(Key::equipmentRight, 6000);
    CHECK(dial.worker.goals.receiver.pending());
    dial.devices.remoteInput(6010, dial.worker.output);
    dial.tick(6250);
    CHECK(!dial.worker.goals.receiver.pending() && avr.signal->compression == Compression::off);
    CHECK(std::any_of(lines.begin(), lines.end(), [](const auto& line) {
        return line.find("Denon compression Medium cancelled") != std::string::npos;
    }));
}

static void runningClock() {
    std::vector<std::string> windows, firmware;
    constexpr Millis start = 72000; // The dial can mount well after boot.
    Room room(parseConfig(factorySettings()), {}, TvLink::independent, {},
              puck::OutputLog([&](const auto& line) { windows.push_back(line); }), start);
    DemoDial dial(puck::OutputLog([&](const auto& line) { firmware.push_back(line); }), start);
    const auto& f = dial.face;
    auto tick = [&](Millis elapsed) {
        const auto now = start + elapsed;
        room.update(now);
        const bool redraw = dial.tick(now);
        const auto face = room.snapshot(now).face;
        CHECK(face.screen == f.screen && face.playing == f.playing && face.time == f.time);
        CHECK(face.progress == f.progress && face.volume == f.volume && face.notice == f.notice);
        CHECK(windows == firmware);
        return redraw;
    };
    auto tap = [&](Key key, Millis elapsed) {
        room.press(key, start + elapsed);
        dial.press(key, start + elapsed);
    };

    CHECK(f.screen == Screen::awake && f.time == "-56:53");
    CHECK(!tick(125) && tick(500) && f.time == "-56:52");
    CHECK(tick(7500) && f.time == "-56:45" && firmware.empty());
    tap(Key::play, 7500);
    CHECK(!tick(17500) && !f.playing && f.time == "-56:45");
    CHECK(firmware.size() == 1 && firmware.front().find("[79500 ms]") == 0);
    tap(Key::play, 17500);
    CHECK(tick(20000) && f.playing && f.time == "-56:43");
    tick(77499);
    CHECK(f.screen == Screen::awake && firmware.size() == 2);
    CHECK(tick(77500) && f.screen == Screen::dark);
    CHECK(!tick(78500)); // The clock can change behind a blank screen.
    tap(Key::play, 78500);
    CHECK(!tick(78501) && f.screen == Screen::awake && f.playing && firmware.size() == 2);

    CHECK(tick(138500) && f.screen == Screen::dark);
    room.remoteQuieter(start + 138501);
    dial.devices.remoteQuieter(start + 138501, dial.worker.output);
    CHECK(!tick(138501) && f.volume == "-32.0");
    room.turn(-1, start + 138502);
    CHECK(dial.turn(-1, start + 138502) && f.volume == "--");
    CHECK(firmware.back().find("Checking Denon volume after wake") != std::string::npos);
    CHECK(tick(138627) && f.volume == "-34.0");
    CHECK(firmware.back().find("Sent Denon volume -0.5 dB to -34.5") != std::string::npos);
    CHECK(tick(138752) && f.volume == "-34.5");
    const auto after = firmware.size();
    tick(148752);
    CHECK(noOutputSince(firmware, after) && f.volume == "-34.5");
    tap(Key::scenes, 148753);
    CHECK(!tick(150753) && f.view == View::scenes); // Hidden clock needs no redraw.
}

static void savingDisplay() {
    dial_test::MemoryDisplay flash;
    const auto defaults = [] { return parseConfig(factorySettings()); };
    std::vector<std::string> windows, firmware;
    Room room(
        defaults(),
        [&](const Settings&) {
            if (!flash.writable)
                throw std::runtime_error("Disk full");
        },
        TvLink::independent, defaults, puck::OutputLog([&](const auto& line) { windows.push_back(line); }));
    DemoDial dial(puck::OutputLog([&](const auto& line) { firmware.push_back(line); }), 0,
                  MockPlayer::Clock::elapsed, &flash);
    Millis now = 0;
    auto press = [&](Key key) {
        now += 100;
        room.press(key, now);
        dial.press(key, now);
        const auto face = room.snapshot(now).face;
        CHECK(face.displaySave == dial.face.displaySave &&
              face.settings.elapsed == dial.face.settings.elapsed);
        CHECK(windows == firmware);
    };
    press(Key::settings);
    press(Key::timeDisplay);
    CHECK(!flash.record && firmware.empty());
    flash.writable = false;
    press(Key::saveDisplay);
    CHECK(!flash.record && dial.face.displaySave == puck::DisplaySave::failed);
    flash.writable = true;
    press(Key::saveDisplay);
    press(Key::saveDisplay); // A repeated tap cannot write twice.
    CHECK(flash.record && flash.record->elapsed && firmware.size() == 2);
    CHECK(dial.face.displaySave == puck::DisplaySave::saved);
    press(Key::timeDisplay);
    CHECK(dial.face.displaySave == puck::DisplaySave::ready && flash.record->elapsed);

    DemoDial reboot({}, 0, MockPlayer::Clock::elapsed, &flash);
    CHECK(reboot.face.settings.elapsed);
    reboot.press(Key::settings, 100);
    reboot.press(Key::restoreDefaults, 200);
    reboot.press(Key::cancelDefaults, 300);
    CHECK(flash.record);
    flash.writable = false;
    reboot.press(Key::restoreDefaults, 400);
    reboot.press(Key::confirmDefaults, 500);
    CHECK(reboot.face.restore == puck::Restore::failed && reboot.face.settings.elapsed && flash.record);
    flash.writable = true;
    reboot.press(Key::restoreDefaults, 600);
    reboot.press(Key::confirmDefaults, 700);
    CHECK(!flash.record && !reboot.face.settings.elapsed && !reboot.worker.pending());
}

static void sceneHome() {
    auto config = factoryDial();
    config.byScene["shield"].center = Key::pauseOnly;
    config.byScene["roku"].ring[1] = Key::none;
    DemoDial dial({}, 0, MockPlayer::Clock::fixed, nullptr, std::move(config));
    const auto& face = dial.face;
    CHECK(face.homeScene == "shield" && face.pages.home.center == Key::pauseOnly);
    CHECK(roomEvent(dial, "n", 1));
    dial.tick(1);
    CHECK(face.homeScene == "" && face.pages.home.center == Key::play);
    CHECK(roomEvent(dial, "i", 2));
    CHECK(roomEvent(dial, "n", 3));
    dial.tick(128);
    CHECK(face.homeScene == "roku" && face.pages.home.ring[1] == Key::none);
    dial.press(Key::scenes, 140);
    dial.press(Key::scene2, 141);
    dial.tick(142);
    CHECK(face.homeScene == "" && face.pages.home.ring[1] == Key::next);
}

static void roomFeedback() {
    DemoDial dial;
    Room windows(parseConfig(factorySettings()));
    const auto initial = windows.snapshot(0);
    CHECK(initial.rows[1].value == "On" && initial.rows[3].value == "On  /  On");
    CHECK(initial.audioSummary == dial.home.audioSummary);
    CHECK(roomReadings(dial, 0) ==
          "Media Player\tOn\tShield\tAuto  /  Compression Off  /  Dynamic Vol Off\tOn\tOn");
    auto event = [&](const char* line, Millis now) {
        CHECK(roomEvent(dial, line, now));
        dial.tick(now);
        return roomReadings(dial, now);
    };
    CHECK(event("n", 1) == "Unknown\tUnknown\tUnknown\t\tUnknown\tUnknown");
    CHECK(event("i", 2) == "Unknown\tUnknown\tUnknown\t\tUnknown\tUnknown");
    CHECK(event("n", 3).find("CBL/SAT\tOn\tWaiting\t") == 0);
    dial.tick(128);
    CHECK(roomReadings(dial, 128).find("CBL/SAT\tOn\tRoku\t") == 0);
    CHECK(event("s 1 lost", 129).find("\tOn\tUnknown") != std::string::npos);
    event("s 1 normal", 130);
    event("s 1 stale", 131);
    dial.tick(130 + av::maxAge);
    CHECK(roomReadings(dial, 130 + av::maxAge).find("\tOn\tStale") != std::string::npos);

    // An Off sample can still be within its lifetime but too old for shutdown.
    DemoDial guard;
    guard.press(Key::off, 1);
    guard.tick(126);
    guard.tick(251);
    CHECK(guard.worker.status().phase == av::Phase::lead);
    const auto recheck = 251 + guard.worker.status().remaining;
    CHECK(roomEvent(guard, "s 1 stale", 252));
    guard.tick(recheck);
    CHECK(guard.worker.seen().outlet(1).at(recheck) == av::Power::off);
    CHECK(roomReadings(guard, recheck).find("\tOff\tStale") != std::string::npos);

    auto config = factoryDial();
    config.targets[config.initial].equipment.input = "Private route";
    DemoDial custom({}, 0, MockPlayer::Clock::fixed, nullptr, std::move(config));
    CHECK(custom.home.input == "Private route");
    CHECK(roomReadings(custom, 0).find("custom input\tOn\tShield\t") == 0);
}

static void tvLinkDuringReconnect() {
    DemoDial dial;
    CHECK(roomEvent(dial, "cec standby", 0));
    dial.press(Key::scene4, 1);
    for (Millis now = 126; now <= 3251; now += 125)
        dial.tick(now);
    CHECK(dial.devices.inFlight().device == av::Device::tv);

    // Disconnect forgets the goal, but the TV already accepted standby.
    CHECK(roomEvent(dial, "n", 3252));
    CHECK(roomEvent(dial, "n", 3253));
    CHECK(!dial.worker.pending() && !canChangeTvLink(dial));
    CHECK(roomEvent(dial, "cec independent", 3254));
    CHECK(dial.devices.tvLink() == TvLink::standby);
    dial.tick(3376);
    CHECK(dial.worker.roomOff(3376) && canChangeTvLink(dial));

    CHECK(roomEvent(dial, "cec independent", 3377));
    CHECK(dial.devices.tvLink() == TvLink::independent);
    dial.press(Key::scene2, 3378);
    CHECK(dial.devices.inFlight().device == av::Device::receiver); // Independent startup is receiver first.
}

// Exercise the two input paths with the same clock. The P4 verifier also
// replays both interruptions on the emulated CPU using dial_trace.
int main() try {
    compressionButtons();
    runningClock();
    savingDisplay();
    sceneHome();
    roomFeedback();
    tvLinkDuringReconnect();
    std::vector<std::string> windows, firmware;
    const auto defaults = [] { return parseConfig(factorySettings()); };
    Room room(defaults(), {}, TvLink::independent, defaults,
              puck::OutputLog([&](const std::string& line) { windows.push_back(line); }), 0,
              MockPlayer::Clock::fixed);
    dial_test::Dial dial(puck::OutputLog([&](const std::string& line) { firmware.push_back(line); }));
    Millis now = 0;
    auto compare = [&] {
        const auto& a = room.decision();
        const auto& b = dial.decision();
        CHECK(a.phase == b.phase && a.attempt == b.attempt && a.remaining == b.remaining);
        CHECK(a.command.device == b.command.device && a.command.power == b.command.power);
        CHECK(a.command.slot == b.command.slot && a.command.required == b.command.required);
        CHECK(a.command.group == b.command.group);
        CHECK(a.command.input == b.command.input && a.command.setting == b.command.setting);
        CHECK(windows == firmware);

        const auto face = room.snapshot(now).face;
        const auto& f = dial.state();
        CHECK(face.view == f.view && face.active == f.active);
        CHECK(face.controls.navigation == f.controls.navigation && face.highlight == f.highlight);
        CHECK(face.source == f.source && face.preset == f.preset && face.detail == f.detail);
        CHECK(face.audio == f.audio && face.video == f.video);
        CHECK(face.time == f.time && face.progress == f.progress);
        CHECK(face.warning == f.warning);
        CHECK(face.restore == f.restore && face.list.position() == f.list.position() &&
              face.list.count == f.list.count);
        CHECK(face.menu.title == f.menu.title);
        for (size_t i = 0; i < f.menu.rows.size(); ++i) {
            const auto& row = face.menu.rows[i];
            CHECK(row.title == f.menu.rows[i].title && row.note == f.menu.rows[i].note);
            CHECK(row.opens == f.menu.rows[i].opens);
        }
        CHECK(face.settings.elapsed == f.settings.elapsed && face.settings.showAudio == f.settings.showAudio);
        CHECK(face.playing == f.playing);
        CHECK(face.screen == f.screen && face.volume == f.volume && face.muted == f.muted);
        CHECK(face.level == f.level && face.units == f.units);
        CHECK(face.canTurnOff == f.canTurnOff && face.notice == f.notice);
        CHECK(face.canRetryOff == f.canRetryOff);
        CHECK(face.controls.volume == f.controls.volume && face.controls.playback == f.controls.playback);
        for (size_t i = 0; i < face.sceneTiles.size(); ++i)
            CHECK(face.sceneTiles[i].selected == f.sceneTiles[i].selected);
    };
    auto tap = [&](Key key, const char* command) {
        room.press(key, ++now);
        dial.command(command);
        compare();
    };
    auto tick = [&] {
        now += 125;
        room.update(now);
        dial.command("w");
        compare();
    };
    auto settle = [&] {
        for (int i = 0; i < 120 && dial.pending(); ++i)
            tick();
        CHECK(!dial.pending() && room.decision().phase == av::Phase::ready);
    };
    auto turn = [&](int steps) {
        room.turn(steps, ++now);
        dial.command(("k " + std::to_string(steps)).c_str());
        compare();
    };
    auto count = [&](const char* text) {
        return std::count_if(windows.begin(), windows.end(),
                             [&](const auto& line) { return line.find(text) != std::string::npos; });
    };
    auto shutdown = [&] {
        tap(Key::scenes, "t 233 411");
        tap(Key::off, "t 233 233");
        tick();
        CHECK(room.decision().command.device == av::Device::outlet && room.decision().command.slot == 1);
    };

    compare();
    CHECK(windows.empty() && dial.state().playing && !dial.state().sceneTiles[1].selected);
    auto network = [&] {
        room.toggleConnection(++now);
        dial.command("n");
        compare();
    };
    auto remoteInput = [&] {
        room.remoteInput(++now);
        dial.command("i");
        compare();
    };
    tap(Key::playerKeypad, "r");
    CHECK(dial.state().view == View::keypad);
    turn(1); // Lose the connection before the volume batch can go out.
    network();
    CHECK(dial.state().view == View::home && !dial.state().controls.navigation);
    CHECK(!dial.pending() && dial.state().time.empty() && !dial.state().controls.volume);
    tap(Key::play, "t 233 233");
    remoteInput();
    CHECK(room.seen().receiver.at(now) == av::Power::unknown && dial.state().source == "Unknown");
    network();
    CHECK(dial.state().source == "CBL/SAT" && dial.state().time.empty());
    CHECK(!room.snapshot(now).face.controls.playback && dial.state().controls.volume);
    settle();
    CHECK(room.confirmedPlayer(now) == Scene::roku);
    remoteInput();
    settle();
    CHECK(room.confirmedPlayer(now) == Scene::phone);
    CHECK(dial.state().audio == "Stereo" && dial.state().detail == "Night Train");
    remoteInput();
    CHECK(dial.state().detail.empty() && dial.state().video.empty());
    settle();
    CHECK(room.confirmedPlayer(now) == Scene::disc);
    const auto discTime = room.snapshot(now).face.time;
    network();
    remoteInput();
    network();
    CHECK(room.snapshot(now).face.time.empty() && !dial.state().controls.playback);
    settle();
    CHECK(room.confirmedPlayer(now) == Scene::shield && room.snapshot(now).face.time != discTime);
    CHECK(!count("Sent ") && !count("Selected ") && !count("retry"));
    tap(Key::playerKeypad, "r");
    tap(Key::navRight, "t 345 233");
    CHECK(dial.state().highlight == Key::navRight &&
          count("Sent Right to Shield via Android TV Remote model") == 1);
    tap(Key::navBack, "t 121 139");
    tap(Key::navHome, "t 345 139");
    CHECK(dial.state().view == View::keypad && count("Sent Back to Shield") == 1 &&
          count("Sent Home to Shield") == 1);
    tap(Key::home, "t 233 55");
    CHECK(dial.state().view == View::home && count("Sent Home to Shield") == 1);
    tap(Key::play, "t 233 233");
    CHECK(!dial.state().playing);
    tap(Key::play, "t 233 233");
    CHECK(dial.state().playing && count("Sent Play/Pause to Shield") == 2);
    CHECK(dial.state().volume == "-32.0");
    turn(3);
    turn(-3);
    CHECK(!dial.pending() && !count("Sent Denon volume"));
    turn(2);
    turn(1);
    tick();
    CHECK(dial.state().volume == "-32.0" && room.receiver().zone.volumeDb == -32);
    CHECK(count("Sent Denon volume +1.5 dB to -30.5") == 1);
    tick();
    CHECK(dial.state().volume == "-30.5" && room.receiver().zone.volumeDb == -30.5);
    tap(Key::mute, "t 233 54");
    CHECK(!dial.state().muted);
    tick();
    CHECK(dial.state().muted && count("Sent Denon mute on") == 1);
    tap(Key::mute, "t 233 54");
    tick();
    CHECK(!dial.state().muted && count("Sent Denon mute off") == 1);

    room.blank();
    room.update(++now);
    dial.command("b");
    compare();
    room.remoteQuieter(++now);
    dial.command("h");
    compare();
    CHECK(dial.state().volume == "-30.5");
    turn(-1);
    CHECK(dial.state().volume == "--" && count("Sent Denon volume") == 1);
    tick();
    CHECK(dial.state().volume == "-32.5" && count("Sent Denon volume -0.5 dB to -33.0") == 1);
    settle();
    CHECK(dial.state().volume == "-33.0");

    room.dropLevelReply(++now);
    dial.command("l");
    turn(1);
    tick();
    turn(2);
    settle();
    CHECK(count("Refreshing without retry") == 1 && count("Sent Denon volume") == 3);
    CHECK(windows.back().find("Denon reported -32.5 dB, mute off") != std::string::npos);
    CHECK(dial.state().volume == "-32.5" && room.receiver().zone.volumeDb == -32.5);

    // The picker returns to Home to show a volume change. The Settings list
    // consumes turns even at its limit or inside the confirmation dialog.
    tap(Key::scenes, "t 233 411");
    turn(-1);
    CHECK(dial.state().view == View::home);
    settle();
    CHECK(dial.state().volume == "-33.0");
    tap(Key::scenes, "t 233 411");
    tap(Key::settings, "t 233 411");
    const auto beforeScroll = windows.size();
    tap(Key::timeDisplay, "t 233 263");
    turn(-6);
    CHECK(dial.state().list.first == 2 && !dial.pending() && noOutputSince(windows, beforeScroll));
    tap(Key::audioInfo, "t 233 263");
    turn(-12);
    tap(Key::switches, "t 233 263");
    tap(Key::row1, "t 233 143");
    CHECK(dial.state().menu.title == "Plug A");
    CHECK(dial.state().menu.rows[1].note == "Off first  /  3 s before standby");
    tap(Key::row1, "t 233 143"); // Link outlet
    CHECK(dial.state().menu.title == "Link outlet" && dial.state().list.count == 5);
    turn(-1);
    tap(Key::row3, "t 233 263"); // #4
    CHECK(dial.state().menu.rows[1].title == "#4  Side table");
    tap(Key::none, "t 233 263"); // Double tap cannot confirm.
    tap(Key::back, "t 233 411");
    CHECK(dial.state().menu.title == "Link outlet" && dial.state().list.first == 1);
    tap(Key::row1, "t 233 143"); // #2, same label as #1
    tap(Key::row3, "t 233 263");
    CHECK(dial.state().menu.rows[0].title == "#2  Media rack");
    tap(Key::back, "t 233 411");
    CHECK(dial.state().menu.rows[0].note == "sub_a  /  Demo #2");
    tap(Key::row2, "t 233 203"); // Plug B cannot take A's choice.
    tap(Key::row1, "t 233 143");
    CHECK(dial.state().list.count == 4 && dial.state().menu.rows[1].title == "#3  Reading lamp");
    tap(Key::back, "t 233 411");
    tap(Key::back, "t 233 411");
    tap(Key::row1, "t 233 143");
    tap(Key::row1, "t 233 143");
    tap(Key::row2, "t 233 203"); // Replace #2 with #1
    CHECK(dial.state().menu.title == "Replace outlet?");
    tap(Key::row3, "t 233 263");
    CHECK(dial.state().menu.rows[0].title == "#1  Media rack");
    tap(Key::row1, "t 233 143");
    tap(Key::row1, "t 233 143");
    CHECK(dial.state().menu.title == "Unlink outlet?");
    tap(Key::row3, "t 233 263");
    CHECK(dial.state().menu.rows[0].title == "Link outlet");
    turn(-2);
    tap(Key::row3, "t 233 263");
    CHECK(dial.state().menu.title == "Shield" && dial.state().menu.rows[1].title == "Audio on");
    CHECK(dial.state().menu.rows[2].note == "At least 3 s before switch on");
    tap(Key::back, "t 233 411");
    CHECK(dial.state().list.first == 2);
    turn(-10);
    tap(Key::row4, "t 233 323");
    CHECK(dial.state().menu.title == "Scene template");
    tap(Key::back, "t 233 411");
    tap(Key::back, "t 233 411");
    tap(Key::back, "t 233 411");
    CHECK(dial.state().view == View::settings && dial.state().volume == "-33.0");
    CHECK(noOutputSince(windows, beforeScroll));
    tap(Key::restoreDefaults, "t 233 323");
    turn(2);
    CHECK(dial.state().restore == puck::Restore::confirm && dial.state().list.first == 4);
    tap(Key::cancelDefaults, "t 233 411");
    CHECK(!dial.state().settings.showAudio && dial.state().settings.elapsed &&
          noOutputSince(windows, beforeScroll));
    tap(Key::restoreDefaults, "t 233 323");
    tap(Key::confirmDefaults, "t 233 263");
    CHECK(dial.state().view == View::home && dial.state().settings.showAudio &&
          !dial.state().settings.elapsed);
    CHECK(dial.state().volume == "-33.0" && count("Restored factory defaults") == 1);

    shutdown();
    tap(Key::scene3, "t 130 336");
    CHECK(room.decision().phase == av::Phase::finishing);
    CHECK(dial.state().source == "Media Player" && dial.state().audio == "Switching to Roku");
    CHECK(!dial.state().controls.playback);
    settle();
    CHECK(room.confirmedPlayer(now) == puck::Scene::roku);

    shutdown();
    tick();
    CHECK(room.decision().phase == av::Phase::lead);
    // Change course on the last tick before the receiver would turn off.
    const auto delay = room.decision().remaining;
    for (Millis elapsed = 125; elapsed < delay; elapsed += 125)
        tick();
    CHECK(room.decision().phase == av::Phase::lead && room.decision().remaining <= 125);
    tap(Key::scene2, "t 336 130");
    settle();
    CHECK(room.confirmedPlayer(now) == puck::Scene::shield);
    CHECK(dial.state().preset == "Shield");
    remoteInput();
    CHECK(dial.state().preset.empty());
    settle();
    remoteInput();
    settle();
    tap(Key::play, "t 233 233");
    tap(Key::next, "t 411 233");
    CHECK(!dial.state().playing && dial.state().detail == "Blue Hour");
    CHECK(room.snapshot(now).note == "Up next   Old Town");
    network();
    CHECK(dial.state().audio == "Disconnected" && dial.state().detail.empty());
    network();
    CHECK(!dial.state().playing && dial.state().detail == "Blue Hour");
    CHECK(!count("Sent Denon off"));

    shutdown();
    settle();
    CHECK(count("Sent Denon off") == 1);
    CHECK(room.seen().receiver.at(now) == av::Power::off);
    CHECK(dial.state().source == "Room" && dial.state().audio == "Room off");
    CHECK(dial.state().detail.empty() && dial.state().time.empty() && !dial.state().warning);
    const auto afterShutdown = windows.size();
    turn(1);
    CHECK(dial.state().view == View::scenes && !dial.pending() && noOutputSince(windows, afterShutdown));
    network();
    tap(Key::home, "t 233 54");
    CHECK(dial.state().view == View::home && dial.state().source == "Unknown");
    network();
    CHECK(dial.state().view == View::scenes && !dial.state().canTurnOff);

    // A quiet Shield preset can be tried even with all four tiles occupied.
    // Neither scrolling, changing source nor returning to the draft runs it.
    const auto beforeDraft = windows.size();
    tap(Key::settings, "t 233 411");
    turn(-12);
    tap(Key::switches, "t 233 263");
    tap(Key::row3, "t 233 263");
    CHECK(dial.state().menu.title == "Choose source");
    tap(Key::row2, "t 233 203");
    const auto& menu = dial.state().menu;
    CHECK(menu.rows[0].note == "Shield" && menu.rows[2].note == "Audio on");
    tap(Key::row3, "t 233 263");
    CHECK(!menu.rows[0].opens && menu.rows[1].opens);
    tap(Key::row2, "t 233 203"); // Remove Audio on.
    tap(Key::back, "t 233 411");
    tap(Key::row2, "t 233 203");
    tap(Key::none, "t 233 203"); // Audio on is never valid in Before.
    tap(Key::row1, "t 233 143");
    tap(Key::back, "t 233 411");
    tap(Key::row1, "t 233 143");
    tap(Key::row1, "t 233 143");
    CHECK(menu.rows[0].note == "Blu-ray" && menu.rows[1].note == "Audio off" && menu.rows[2].note == "None");
    tap(Key::row1, "t 233 143");
    tap(Key::row2, "t 233 203");
    tap(Key::back, "t 233 411");
    CHECK(menu.rows[2].title == "Resume draft");
    tap(Key::row3, "t 233 263");
    CHECK(menu.rows[1].note == "Audio off" && menu.rows[2].note == "None");
    tap(Key::row4, "t 233 323");
    CHECK(menu.rows[1].title == "Plug A  /  Unlinked" && menu.rows[2].note == "Before  /  Off  /  Required");
    CHECK(noOutputSince(windows, beforeDraft));
    tap(Key::row1, "t 233 143");
    settle();
    CHECK(count("Selected Shield draft") == 1 && count("Shield draft ready") == 1);
    CHECK(room.confirmedPlayer(now) == puck::Scene::shield && !dial.state().sceneTiles[1].selected);
    CHECK(dial.state().source == "Shield" && dial.state().preset == "Shield draft");
    for (const auto& outlet : room.seen().switches)
        CHECK(outlet.at(now) == av::Power::off);
    tap(Key::scenes, "t 233 411");
    tap(Key::scene2, "t 336 130"); // Original Shield still requests both plugs on.
    CHECK(dial.state().preset.empty());
    settle();
    CHECK(dial.state().sceneTiles[1].selected && dial.state().preset == "Shield");
    for (const auto& outlet : room.seen().switches)
        CHECK(outlet.at(now) == av::Power::on);

    // A fault on the running room follows the real worker clock. No
    // fast-forward or extra scene selection comes from the monitor.
    const auto stopped = count("Stopped. Plug B timed out");
    const auto standby = count("Sent Denon off");
    const auto plugB = count("Sent Plug B off");
    room.applyTest(MockEquipment::PlugTest::stuck, ++now);
    dial.command("s 1 stuck");
    compare();
    shutdown();
    for (int i = 0; i < 110 && dial.pending(); ++i)
        tick();
    CHECK(!dial.pending() && room.decision().phase == av::Phase::failed);
    CHECK(count("Sent Plug B off") == plugB + 3 && count("Stopped. Plug B timed out") == stopped + 1);
    room.applyTest(MockEquipment::PlugTest::normal, ++now);
    dial.command("s 1 normal");
    compare();
    tick();
    CHECK(count("Sent Denon off") == standby && count("Sent Plug B off") == plugB + 3);
    CHECK(dial.state().canRetryOff);
    tap(Key::retryOff, "t 233 233");
    CHECK(!dial.state().canRetryOff);
    settle();
    CHECK(count("Sent Denon off") == standby + 1 && count("Sent Plug B off") == plugB + 4);
    return 0;
} catch (const std::exception& error) {
    std::cerr << "Scene hosts failed at " << error.what() << '\n';
    return 1;
}
