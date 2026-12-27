#include "config/config_store.h"
#include "simulator_checks.h"
#include "paint.h"
#include "simulator/room.h"
#include <fstream>

namespace desktop_tests {
using namespace sim;
using namespace puck;
namespace {
void pageChanges(Display& display, const Config& cfg) {
    Room room(cfg);
    display.render(room.snapshot(0));
    CHECK(display.tap(cx, cy - 178).key == Key::mute && display.tap(cx, cy + 177).key == Key::scenes);
    CHECK(display.tap(cx - 178, cy).key == Key::previous && display.tap(cx + 178, cy).key == Key::next);
    CHECK(display.tap(cx - ui::radius, cy - ui::radius).key == Key::none);
    CHECK(display.hover(710, 480) && !display.hover(711, 480));
    CHECK(display.tap(710, 480).tool == Tool::motion && display.tap(710, 580).tool == Tool::plugTest);
    CHECK(display.tap(830, 580).tool == Tool::none); // Disabled retry.
    CHECK(display.tap(783, 480).tool == Tool::none); // Between buttons.
    room.openPicker();
    capture(display, room.snapshot(0), "switch-picker");
    CHECK(display.tap(710, 425).tool == Tool::prevSwitch && display.tap(860, 425).tool == Tool::nextSwitch);
    CHECK(display.tap(710, 479).tool == Tool::normal && display.tap(860, 479).tool == Tool::slow);
    CHECK(display.tap(710, 533).tool == Tool::lost && display.tap(860, 533).tool == Tool::stale);
    CHECK(display.tap(710, 587).tool == Tool::stuck && display.tap(860, 587).tool == Tool::closePicker);
    room.closePicker();

    room.blank();
    display.render(room.snapshot(1));
    const auto wake = display.tap(cx, cy);
    CHECK(wake.key == Key::wake);
    room.press(wake.key, 2);
    CHECK(room.snapshot(2).face.screen == Screen::awake && room.snapshot(2).face.view == View::home);
    display.render(room.snapshot(2));
    CHECK(display.tap(cx, cy).key == Key::play);
    room.press(display.tap(cx, cy + 177).key, 3);
    display.render(room.snapshot(3));
    CHECK(display.tap(cx, cy).key == Key::off);
    CHECK(display.tap(cx - 103, cy - 103).key == Key::scene1 &&
          display.tap(cx + 103, cy - 103).key == Key::scene2);
    CHECK(display.tap(cx - 103, cy + 103).key == Key::scene3 &&
          display.tap(cx + 103, cy + 103).key == Key::scene4);

    auto asleep = room.snapshot(3);
    asleep.face.screen = Screen::asleep;
    display.render(asleep);
    CHECK(display.tap(cx, cy).key == Key::none && display.tap(830, 480).tool == Tool::power);
}

void modeControls(Display& display, const Json& example) {
    auto pages = example.at("pages");
    pages["scenes"]["retry"] = "none";
    std::swap(pages["receiver"]["left"], pages["receiver"]["bottom"]);
    pages["step"]["arm"] = "none";
    pages["step"]["regions"]["bottom"]["angle"] = {145, 200};
    std::swap(pages["remote"]["left"], pages["remote"]["right"]);
    pages["remote"]["active"] = "none";
    pages["observer"]["bottom"] = "none";
    Dashboard screen;
    auto& face = screen.face;
    face.pages = page_config::read(pages).bindings;
    auto tap = [&](int x, int y) {
        display.render(screen);
        return display.tap(cx + x, cy + y).key;
    };
    face.view = View::scenes;
    face.canRetryOff = true;
    CHECK(tap(0, 0) == Key::none);
    face.canTurnOff = true;
    face.canRetryOff = false;
    CHECK(tap(0, 0) == Key::off);

    face.view = View::home;
    face.volumeOnly = true;
    CHECK(tap(-178, 0) == Key::screenOff && tap(0, 178) == Key::none);
    face.controls.volume = true;
    CHECK(tap(0, 178) == Key::quieter);
    face.volumeOnly = false;

    face.view = View::step;
    face.controls.volume = false;
    face.stepAction = Key::armStep;
    CHECK(tap(0, -178) == Key::none && tap(0, 178) == Key::none);
    face.controls.volume = true;
    face.stepAction = Key::cancelStep;
    CHECK(tap(0, -178) == Key::cancelStep && tap(0, 178) == Key::quieter);
    CHECK(tap(-110, 125) == Key::none);

    face.view = View::remote;
    face.remote = RemoteState::active;
    CHECK(tap(-178, 0) == Key::none && tap(0, 178) == Key::back);
    face.controls.playback = true;
    CHECK(tap(-178, 0) == Key::next && tap(178, 0) == Key::previous && tap(0, 0) == Key::none);
    face.view = View::home;
    face.observer = "Read only";
    face.observerSettings = true;
    CHECK(tap(0, 178) == Key::none && tap(0, 0) == Key::none);
    face.pages.observer.bottom = Key::settings;
    face.observerSettings = false;
    CHECK(tap(0, 178) == Key::none);
    face.view = View::playback;
    CHECK(tap(0, 178) == Key::none && tap(0, 0) == Key::none);
}

void switchPreview(Display& display) {
    Json doc;
    std::ifstream("docs/examples/switch-scenes.proposal.json") >> doc;
    auto& ha = doc["home_assistant"];
    ha["switches"]["sub_a"]["entity_id"] = "switch.private_outlet";
    ha["subwoofers"] = {"switch.observer_only"};
    const auto config = parseConfig(doc);
    CHECK(config.switches[0].id == "lamp" && config.switches[1].id == "sub_a");
    CHECK(config.switchLinks[0] == SwitchLink::unlinked && config.switchLinks[1] == SwitchLink::linked);
    CHECK(config.switchLinks[2] == SwitchLink::unlinked);
    CHECK(sceneSettings(doc).dump().find("private_outlet") == std::string::npos);

    Room room(config);
    Millis now = 0;
    auto snapshot = [&] { return room.snapshot(now); };
    auto tap = [&](int y, Key expected) {
        display.render(snapshot());
        const auto key = display.tap(cx, cy + y).key;
        CHECK(key == expected);
        room.press(key, ++now);
    };
    room.press(Key::settings, ++now);
    room.turn(-10, ++now);
    tap(90, Key::switches);
    const auto roles = snapshot().face.menu;
    CHECK(roles.rows[0].note == "lamp  /  Unlinked" && roles.rows[1].note == "sub_a  /  Link saved");
    CHECK(roles.rows[2].note == "sub_b  /  Unlinked");
    capture(display, snapshot(), "switch-roles");
    tap(-90, Key::row1);
    const auto lamp = snapshot().face;
    CHECK(lamp.menu.title == "Reading lamp" && lamp.list.count == 2);
    CHECK(lamp.menu.rows[1].title == "Blu-ray" && lamp.menu.rows[1].note == "Off before setup");
    tap(-30, Key::row2);
    CHECK(snapshot().face.menu.rows[1].title == "Lamp off");
    CHECK(snapshot().face.menu.rows[1].note == "Off before setup  /  Optional");
    capture(display, snapshot(), "switch-optional");
    tap(178, Key::back);
    tap(178, Key::back);
    tap(-30, Key::row2);
    CHECK(snapshot().face.menu.rows[0].note == "Switch state  /  Link saved");
    tap(-90, Key::none);
    capture(display, snapshot(), "switch-uses");
    room.turn(-1, ++now);
    tap(90, Key::row4);
    CHECK(snapshot().face.menu.title == "Shield");
    CHECK(snapshot().face.menu.rows[1].note == "On after routing  /  Required");
    capture(display, snapshot(), "switch-route");
    tap(178, Key::back);
    CHECK(snapshot().face.list.first == 1);
    tap(178, Key::back);
    tap(178, Key::back);
    CHECK(snapshot().face.view == View::settings && snapshot().face.list.first == 3);

    // A duplicate assignment makes the map invalid, but the simulator still starts.
    ha["switches"]["sub_b"]["entity_id"] = "switch.private_outlet";
    Room invalid(parseConfig(doc));
    invalid.press(Key::settings, 1);
    invalid.press(Key::switches, 2);
    CHECK(invalid.snapshot(3).face.menu.rows[1].note == "sub_a  /  Check links");
}

void displayPreferences(Display& display, Json example) {
    int writes = 0;
    Room room(parseConfig(example), [&](const Settings& settings) {
        if (++writes == 1)
            throw std::runtime_error("Folder unavailable");
        example.at("display").update(displaySettings(settings));
    });
    Millis now = 0;
    auto snapshot = [&] { return room.snapshot(now); };
    auto tap = [&](int y, Key expected) {
        display.render(snapshot());
        const auto key = display.tap(cx, cy + y).key;
        CHECK(key == expected);
        room.press(key, ++now);
    };
    room.press(Key::settings, ++now);
    capture(display, snapshot(), "settings-start");
    tap(-90, Key::screenTimeout);
    tap(30, Key::timeDisplay);
    room.turn(-9, ++now);
    tap(-90, Key::volumeTicks);
    tap(30, Key::videoInfo);
    room.turn(-3, ++now);
    capture(display, snapshot(), "settings-save");
    // A swipe starting on Save must scroll without writing.
    CHECK(display.touch(cx, cy + 90, true).key == Key::none);
    CHECK(display.touch(cx, cy + 30, true).key == Key::scrollDown);
    CHECK(display.touch(cx, cy + 30, false).key == Key::none);
    CHECK(writes == 0 && snapshot().face.displaySave == DisplaySave::ready);
    tap(90, Key::saveDisplay);
    CHECK(snapshot().face.displaySave == DisplaySave::failed && !snapshot().face.settings.showVideo);
    capture(display, snapshot(), "settings-retry");
    tap(90, Key::saveDisplay);
    CHECK(snapshot().face.displaySave == DisplaySave::saved);
    capture(display, snapshot(), "settings-saved");
    CHECK(display.tap(cx, cy + 90).key == Key::none);
    tap(-90, Key::audioInfo);
    CHECK(writes == 2 && snapshot().face.displaySave == DisplaySave::ready);

    Room preview(parseConfig(example));
    const auto home = preview.snapshot(0).face;
    CHECK(home.time == "34:07" && home.settings.darkAfter == 120000);
    CHECK(!home.settings.volumeRing && home.settings.showAudio && !home.settings.showVideo);
    CHECK(home.displaySave == DisplaySave::hidden && home.list.count == baseSettings + 1);
}

void dialNavigation(Display& display, const Config& cfg) {
    Room room(cfg);
    Millis now = 1;
    auto tap = [&](int x, int y, Key expected) {
        display.render(room.snapshot(now));
        const auto key = display.tap(cx + x, cy + y).key;
        CHECK(key == expected);
        room.press(key, ++now);
    };
    const auto start = room.snapshot(now).face;
    CHECK(start.view == View::home && start.active == Scene::shield && start.progress == 37);
    CHECK(start.audio == "TrueHD  /  Atmos" && start.video == "HEVC  2160p  Dolby Vision");
    tap(0, 0, Key::play);
    CHECK(!room.snapshot(now).face.playing);
    tap(0, ui::navY, Key::scenes);
    tap(0, ui::navY, Key::settings);
    capture(display, room.snapshot(now), "settings");
    CHECK(display.tap(710, 420).tool == Tool::none && display.tap(830, 420).tool == Tool::scrollDown);
    tap(0, -90, Key::screenTimeout);
    tap(0, -30, Key::sleepTimeout);
    tap(0, 30, Key::timeDisplay);
    const auto changed = room.snapshot(now).face;
    CHECK(changed.settings.darkAfter == 120000 && changed.settings.sleepAfter == 28800000);
    CHECK(changed.time == "34:07" && changed.progress == start.progress);

    // Drag starts on a switch. Neither that switch nor the row under the release should change.
    display.render(room.snapshot(now));
    CHECK(display.touch(cx, cy + 90, true).key == Key::none);
    const auto move = display.touch(cx, cy + 35, true);
    CHECK(move.key == Key::scrollDown);
    room.press(move.key, ++now);
    display.render(room.snapshot(now));
    CHECK(display.touch(cx, cy + 35, false).key == Key::none);
    CHECK(room.snapshot(now).face.list.first == 1 && room.snapshot(now).face.settings.volumeRing);
    // One coalesced move must scroll as far as several smaller ones. Holding
    // or releasing at the same point must not add another step or a tap.
    CHECK(display.touch(cx, cy + 90, true).key == Key::none);
    const auto fast = display.touch(cx, cy - 80, true);
    CHECK(fast.key == Key::scrollDown && fast.count == 4);
    CHECK(display.touch(cx, cy - 80, true).key == Key::none);
    CHECK(display.touch(cx, cy - 80, false).key == Key::none);
    room.turn(-20, ++now);
    CHECK(room.snapshot(now).face.list.first == room.snapshot(now).face.list.last());
    tap(0, -30, Key::audioInfo);
    tap(0, 30, Key::videoInfo);
    tap(0, -30, Key::audioInfo);
    const auto formats = room.snapshot(now).face;
    CHECK(formats.settings.showAudio && !formats.settings.showVideo);
    capture(display, room.snapshot(now), "settings-scrolled");
    CHECK(display.tap(710, 420).tool == Tool::scrollUp && display.tap(830, 420).tool == Tool::none);
    room.turn(20, ++now);
    CHECK(room.snapshot(now).face.list.first == 0 && room.snapshot(now).face.volume == start.volume);

    // A held wake contact cannot scroll the newly visible list.
    room.blank();
    display.render(room.snapshot(now));
    const auto wake = display.touch(cx, cy + 90, true);
    CHECK(wake.key == Key::wake);
    room.press(wake.key, ++now);
    display.render(room.snapshot(now));
    CHECK(display.touch(cx, cy, true).key == Key::none && display.touch(cx, cy, false).key == Key::none);
    CHECK(room.snapshot(now).face.settings.volumeRing && room.snapshot(now).face.list.first == 0);
    tap(0, 90, Key::volumeTicks);
    tap(0, ui::navY, Key::scenes);
    tap(0, -ui::navY, Key::home);
    const auto home = room.snapshot(now).face;
    CHECK(home.view == View::home && !home.settings.volumeRing && !home.settings.showVideo);
    CHECK(home.time == changed.time && !home.playing && home.volume == start.volume);
    capture(display, room.snapshot(now), "home-options");
    tap(0, 0, Key::play);
    CHECK(room.snapshot(now).face.playing);
    tap(0, ui::navY, Key::scenes);
    tap(-103, -103, Key::scene1);
    room.update(now + 125);
    const auto disc = room.snapshot(now + 125).face;
    CHECK(disc.view == View::home && disc.source == "Blu-ray" && disc.audio == "DTS-HD MA");

    auto off = cfg;
    off.initial = 0;
    Room idle(off);
    idle.press(Key::settings, 1);
    idle.turn(-1, 2);
    CHECK(idle.snapshot(2).face.list.position() == 20 && idle.snapshot(2).status == "Room off");
    idle.press(Key::home, 3);
    const auto idleMap = ui::pageFor(idle.snapshot(3).face).taps;
    CHECK(idleMap.center == Key::none && idleMap.bottom == Key::scenes);
}

void sceneTiles(Display& display) {
    // The preview firmware can compile this same file.
    Json example;
    std::ifstream("docs/examples/shield-presets.json") >> example;
    Room room(parseConfig(example));
    Millis now = 0;
    auto settle = [&] {
        for (int i = 0; i < 40 && room.decision().phase != av::Phase::ready; ++i)
            room.update(now += 125);
        CHECK(room.decision().phase == av::Phase::ready);
        return room.snapshot(now);
    };

    room.press(Key::play, now); // Pause so both Home frames show the same position.
    room.press(Key::scenes, ++now);
    const auto start = room.snapshot(now);
    const auto& tiles = start.face.sceneTiles;
    CHECK(tiles[0].label == "Late night" && !tiles[0].selected);
    CHECK(tiles[1].label == "Cinema" && !tiles[1].selected);
    CHECK(start.face.controls.playback && start.face.active == Scene::shield && start.face.preset.empty());
    display.render(start);
    CHECK(display.tap(cx - 103, cy + 103).key == Key::scene3 &&
          display.tap(cx + 103, cy + 103).key == Key::none);
    room.press(display.tap(cx - 103, cy - 103).key, ++now);
    CHECK(!room.menuOpen());
    const auto night = settle();
    CHECK(room.seen().switches[0].at(now) == av::Power::off &&
          room.seen().switches[1].at(now) == av::Power::off);
    CHECK(room.receiver().signal->compression == denon::Compression::high);
    CHECK(room.confirmedPlayer(now) == Scene::shield);
    CHECK(night.face.source == "Shield" && night.face.preset == "Late night" && night.face.notice.empty());
    capture(display, night, "preset-night");
    CHECK(display.tap(cx, cy).key == Key::play && display.tap(cx, cy + 177).key == Key::scenes);
    room.press(Key::scenes, ++now);
    const auto end = room.snapshot(now);
    CHECK(end.face.sceneTiles[0].selected && !end.face.sceneTiles[1].selected);
    display.render(end);
    CHECK(display.tap(cx, cy).key == Key::off);
    room.press(display.tap(cx + 103, cy - 103).key, ++now);
    CHECK(room.decision().phase == av::Phase::settling && room.snapshot(now).face.preset.empty());
    const auto movie = settle();
    CHECK(now >= 3000); // Audio on requires three seconds of receiver uptime.
    CHECK(room.seen().switches[0].at(now) == av::Power::on &&
          room.seen().switches[1].at(now) == av::Power::on);
    CHECK(room.receiver().signal->compression == denon::Compression::off);
    CHECK(movie.face.source == "Shield" && movie.face.preset == "Cinema");
    CHECK(!movie.face.playing && movie.face.time == night.face.time);
    CHECK(movie.face.audio == night.face.audio && movie.face.video == night.face.video);
    CHECK(!movie.face.sceneTiles[0].selected && movie.face.sceneTiles[1].selected);
    capture(display, movie, "preset-cinema");

    room.press(Key::scenes, ++now);
    display.render(room.snapshot(now));
    room.press(display.tap(cx - 103, cy + 103).key, ++now);
    CHECK(room.snapshot(now).face.preset.empty());
    const auto disc = settle().face;
    CHECK(disc.source == "Blu-ray" && disc.preset == "Blu-ray" && disc.sceneTiles[2].selected);
    room.press(Key::scene1, ++now);
    const auto back = settle().face;
    CHECK(back.preset == "Late night" && !back.playing && back.time == night.face.time);
    CHECK(room.snapshot(now + av::maxAge).face.preset.empty());
}

void customDial(Display& display, Json example) {
    example["pages"]["home"] = {
        {"top", "scenes"}, {"right", "mute"}, {"bottom", "next"}, {"left", "previous"}};
    const auto scenes = example["scenes"];
    example["scenes"] = {scenes[2], scenes[0], scenes[3], scenes[1]};
    example["demo"]["volume"] = {{"min_db", -65.0}, {"max_db", -35.5}};
    // Ship the same offline settings that produced the two example pages.
    const auto sample = shareableSettings(example);
    std::ofstream file(std::string(PUCK_CAPTURE_DIR) + "/dial-preview.json");
    file << sample.dump(2) << '\n';
    file.close();
    CHECK(file.good());

    Room room(parseConfig(sample));
    const auto start = room.snapshot(0);
    CHECK(start.face.volume == "-35.5" && start.face.level == 100);
    CHECK(start.face.notice == "Maximum volume");
    capture(display, start, "custom-limit");
    Millis now = 0;
    auto change = [&](int steps) {
        room.turn(steps, ++now);
        room.update(now += 75);
        room.update(now += 125);
    };
    change(-1000);
    CHECK(room.snapshot(now).face.volume == "-38.5"); // One batch is at most 3 dB.
    for (int i = 0; i < 9; ++i)
        change(-1000);
    CHECK(room.snapshot(now).face.volume == "-65.0" && room.snapshot(now).face.level == 0);
    CHECK(room.snapshot(now).face.notice == "Minimum volume");
    for (int i = 0; i < 10; ++i)
        change(1000);
    CHECK(room.snapshot(now).face.volume == "-35.5");
    change(-6);
    change(-4);
    CHECK(room.snapshot(now).face.volume == "-40.5" && room.snapshot(now).face.notice.empty());

    capture(display, room.snapshot(now), "custom-player");
    CHECK(sample["pages"]["home"]["top"]["page"] == "scenes");
    CHECK(display.tap(cx, cy - 178).key == Key::scenes && display.tap(cx, cy + 177).key == Key::next);
    CHECK(display.tap(cx - 178, cy).key == Key::previous && display.tap(cx + 178, cy).key == Key::mute);
    room.press(display.tap(cx, cy).key, ++now);
    CHECK(!room.snapshot(now).face.playing);

    room.press(display.tap(cx, cy - 178).key, ++now);
    capture(display, room.snapshot(now), "custom-scenes");
    CHECK(display.tap(cx, cy).key == Key::off);
    const auto tiles = room.snapshot(now).face.sceneTiles;
    CHECK(tiles[0].label == "Roku" && tiles[1].label == "Blu-ray" && tiles[2].label == "Phone");
    CHECK(tiles[3].label == "Shield" && !tiles[3].selected);
    CHECK(display.tap(cx + 103, cy - 103).key == Key::scene2 &&
          display.tap(cx + 103, cy + 103).key == Key::scene4);
    CHECK(display.tap(cx - 103, cy + 103).key == Key::scene3);
    room.press(display.tap(cx - 103, cy - 103).key, ++now);
    const auto pending = room.snapshot(now);
    CHECK(pending.face.audio == "Switching to Roku");
    display.render(pending);
    CHECK(display.tap(cx, cy - 178).key == Key::scenes && display.tap(cx, cy + 177).key == Key::none);
    room.press(display.tap(cx + 178, cy).key, ++now);
    CHECK(!room.snapshot(now).face.muted);
    room.update(now += 125);
    CHECK(room.snapshot(now).face.muted);
    room.update(now += 625);
    display.render(room.snapshot(now));
    CHECK(room.snapshot(now).face.source == "Roku" && display.tap(cx, cy).key == Key::play);
}

void confirmedDisplay(Display& display, Config cfg) {
    Room room(cfg);
    const auto first = room.snapshot(0);
    CHECK(first.face.controls.playback && first.face.source == "Shield");
    room.press(Key::play, 10);
    const auto paused = room.snapshot(100);
    CHECK(paused.status == "Paused" && paused.face.time == first.face.time);
    capture(display, paused, "paused");

    room.press(Key::scene3, 200);
    const auto pending = room.snapshot(300);
    CHECK(pending.face.source == "Media Player" && pending.face.audio == "Switching to Roku");
    CHECK(pending.face.detail == "Attempt 1 of 3" && pending.face.notice == "Waiting for Denon input");
    CHECK(pending.face.time.empty() && pending.face.progress == -1 && !pending.face.playing);
    CHECK(pending.rows[2].value == "Waiting" && pending.note.find("Chapter") == std::string::npos);
    const auto pendingTaps = ui::pageFor(pending.face).taps;
    CHECK(pendingTaps.at(233, 55) == Key::mute && pendingTaps.at(233, 233) == Key::none);
    CHECK(pendingTaps.at(233, 410) == Key::scenes && pendingTaps.at(410, 233) == Key::none);
    capture(display, pending, "source-pending");
    room.press(Key::next, 310);
    room.press(Key::play, 320);
    room.turn(1, 330);
    room.press(Key::scene2, 340); // The earlier Roku request is still on the wire.
    const auto switchingBack = room.snapshot(341);
    CHECK(!switchingBack.face.controls.playback && switchingBack.face.controls.volume);
    CHECK(switchingBack.face.time.empty() && switchingBack.face.notice == "Prior request pending");
    capture(display, switchingBack, "scene-replaced");
    CHECK(display.tap(cx, cy).key == Key::none && display.tap(cx, cy - 178).key == Key::mute);
    room.press(Key::play, 350);
    room.update(950);
    CHECK(room.receiver().zone.input == "CBL/SAT" && !room.snapshot(950).face.controls.playback);
    room.update(1075);
    const auto restored = room.snapshot(1075);
    CHECK(!restored.face.playing && restored.face.time == paused.face.time && restored.note == paused.note);
    // The route changed before the turn could be sent.
    CHECK(restored.face.volume == "-32.0" && restored.face.notice.empty());

    room.press(Key::scene3, 1400);
    room.update(2150);
    const auto ready = room.snapshot(2150);
    CHECK(ready.face.controls.playback && ready.face.playing && ready.face.time == "-43:00");
    CHECK(ready.face.notice == "Setting Compression" &&
          ui::pageFor(ready.face).taps.at(233, 233) == Key::play);
    room.update(2275);
    room.update(2400);
    const auto stale = room.snapshot(7400);
    CHECK(stale.face.volume == "--" && stale.face.time.empty() && stale.face.detail.empty());
    CHECK(stale.face.warning && stale.face.notice == "Reading expired");
    CHECK(!stale.face.controls.playback && !stale.face.controls.volume);
    const auto staleTaps = ui::pageFor(stale.face).taps;
    CHECK(staleTaps.at(233, 410) == Key::scenes && staleTaps.at(233, 55) == Key::none);
    capture(display, stale, "source-stale");
    CHECK(display.tap(710, 420).tool == Tool::none && display.tap(cx, cy - 178).key == Key::none);

    room.applyTest(MockEquipment::PlugTest::offline, 7501);
    const auto partial = room.snapshot(7501);
    CHECK(partial.face.notice == "Plug B unavailable" && partial.face.warning);
    CHECK(partial.face.controls.volume && ui::pageFor(partial.face).taps.at(233, 233) == Key::play);
    CHECK(partial.status == "Playing" && partial.face.source == "Roku");
    CHECK(partial.face.time == "-42:55");
    capture(display, partial, "plug-missing");

    auto seek = first;
    seek.face.showPlayback({2730000, 5460000, 1200, true}, 1200);
    CHECK(seek.face.time == "-45:30" && seek.face.progress == 50);
    capture(display, seek, "seek");
    auto phone = cfg;
    phone.initial = phone.sceneIndex("phone");
    Room playlist(phone);
    playlist.update(125);
    playlist.press(Key::next, 150);
    auto next = playlist.snapshot(150);
    CHECK(next.face.detail == "Blue Hour" && next.face.time == "-3:56" && next.note == "Up next   Old Town");
    capture(display, next, "next-track");

    auto live = first;
    live.face.showPlayback({0, 0, 100, true}, 5000);
    live.face.detail = "Live stream";
    CHECK(live.face.time.empty() && live.face.progress == -1);
    capture(display, live, "live-stream");
    live.face.notice = "Plug B unavailable";
    live.face.warning = true;
    capture(display, live, "live-warning");
    auto& initial = cfg.targets[cfg.initial];
    initial.equipment.input.clear();
    CHECK(!Room(cfg).snapshot(0).face.controls.playback);
    initial.playback = Scene::off;
    const auto none = Room(cfg).snapshot(0);
    CHECK(none.status == "No player" && !none.face.controls.playback && none.face.controls.volume);

    const auto& font = lv_font_montserrat_16;
    CHECK(fitLine(u8"23\u00b0\n\u6771\u4eac\U00020000", 200, font) == u8"23\u00b0 ???");
    CHECK(fitLine(LV_SYMBOL_PLAY, 40, font) == LV_SYMBOL_PLAY);
    const auto line = fitLine(u8"23\u00b0 A long label with extra words", 100, font);
    CHECK(line.rfind(u8"23\u00b0", 0) == 0 && line.substr(line.size() - 3) == "...");
    lv_point_t size;
    lv_text_get_size(&size, line.c_str(), &font, 0, 0, LV_COORD_MAX, LV_TEXT_FLAG_NONE);
    CHECK(size.x <= 100);
}
} // namespace

void checkPages(Display& display, const Config& cfg, const Json& example) {
    pageChanges(display, cfg);
    modeControls(display, example);
    switchPreview(display);
    dialNavigation(display, cfg);
    displayPreferences(display, example);
    sceneTiles(display);
    customDial(display, example);
    confirmedDisplay(display, cfg);
}
} // namespace desktop_tests
