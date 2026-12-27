#include "config/config_store.h"
#include "simulator_checks.h"
#include "simulator/room.h"
#include <algorithm>

namespace desktop_tests {
using namespace sim;
using namespace puck;
namespace {
void targets(Json example) {
    const auto cfg = parseConfig(example);
    const char* routes[] = {"", "Blu-ray", "Media Player", "CBL/SAT", "Bluetooth"};
    auto legacy = example;
    legacy["version"] = 1;
    for (const auto* key : {"switches", "subscenes", "new_scene_defaults", "all_off", "receiver_guard"})
        legacy.erase(key);
    legacy["subwoofers"] = {{"on_delay_ms", 3000}, {"off_lead_ms", 3000}};
    legacy.erase("scene_worker");
    legacy.erase("scenes");
    legacy["demo"]["inputs"] = {
        {"disc", "Blu-ray"}, {"shield", "Media Player"}, {"roku", "CBL/SAT"}, {"phone", "Bluetooth"}};
    auto previous = parseConfig(legacy);
    CHECK(previous.timing.maxAttempts == 3 && previous.timing.timeout == 4000);
    for (size_t i = 0; i < cfg.targets.size(); ++i) {
        const auto scene = static_cast<Scene>(i);
        const auto& t = cfg.targets[i];
        const auto& old = previous.targets[i];
        CHECK(t.playback == scene && t.playback == old.playback);
        CHECK(t.equipment.input == routes[i] && t.equipment.input == old.equipment.input);
        CHECK(t.equipment.switches.afterRoute.empty() == (i == 0));
        CHECK(t.equipment.switches.afterRoute.size() == old.equipment.switches.afterRoute.size());
        CHECK(t.equipment.receiver == old.equipment.receiver && t.equipment.tv == old.equipment.tv);
        Config initial = cfg;
        initial.initial = i;
        Room room(initial);
        CHECK(av::plan(t.equipment, room.seen(), 0, cfg.timing).phase == av::Phase::ready);
    }
    auto& phone = example["scenes"][3];
    phone["tv"] = "leave";
    phone["playback"] = "roku";
    Room custom(parseConfig(example));
    custom.press(Key::scene4, 10);
    custom.update(135);
    CHECK(custom.seen().tv.at(135) == av::Power::on);
    CHECK(custom.snapshot(135).rows[2].value == "Roku");
    CHECK(custom.snapshot(135).face.time == "-43:00");
    CHECK(custom.snapshot(135).face.source == "Roku" && custom.snapshot(135).face.controls.playback);
    for (const auto* bad : {"", "   ", "BD\rPWON", "X\n"}) {
        phone["input"] = bad;
        bool rejected = false;
        try {
            parseConfig(example);
        } catch (const std::runtime_error& e) {
            rejected = std::string(e.what()).find("scenes[3].input") != std::string::npos;
        }
        CHECK(rejected);
    }
}

void joinPlayback(Config cfg) {
    cfg.initial = cfg.sceneIndex("disc");
    std::vector<std::string> lines;
    OutputLog log([&](const auto& line) { lines.push_back(line); });
    Room room(cfg, {}, TvLink::independent, [cfg] { return cfg; }, log);
    const auto start = room.snapshot(0).face;
    CHECK(start.active == Scene::disc && start.playing && start.progress > 0 && !start.time.empty());
    CHECK(!start.sceneTiles[0].selected && room.decision().phase == av::Phase::ready);
    CHECK(room.receiver().signal->compression == denon::Compression::off); // Disc requests Medium.
    room.remoteInput(10);
    CHECK(room.snapshot(10).face.time.empty() && !room.snapshot(10).face.controls.playback);
    room.update(135);
    CHECK(room.confirmedPlayer(135) == Scene::shield);
    room.press(Key::settings, 140);
    room.press(Key::restoreDefaults, 150);
    room.press(Key::confirmDefaults, 160);
    CHECK(room.confirmedPlayer(160) == Scene::shield && !room.snapshot(160).face.sceneTiles[1].selected);
    CHECK(room.seen().input.at(160) == "Media Player");
    for (const auto& line : lines)
        CHECK(line.find("Sent ") == std::string::npos && line.find("Selected ") == std::string::npos);

    // The first accepted command may finish after link loss. Its old goal,
    // audio settings and any new taps while offline must not run on reconnect.
    room.press(Key::scene3, 200);
    CHECK(room.decision().command.device == av::Device::input);
    room.toggleConnection(210);
    room.press(Key::scene1, 220);
    room.press(Key::off, 230);
    room.toggleConnection(240);
    CHECK(!room.snapshot(240).face.controls.playback);
    room.update(950);
    CHECK(room.confirmedPlayer(950) == Scene::roku && !room.snapshot(950).face.sceneTiles[2].selected);
    CHECK(room.receiver().signal->compression == denon::Compression::off);
    CHECK(room.decision().phase == av::Phase::ready);
    CHECK(std::count_if(lines.begin(), lines.end(),
                        [](const auto& line) { return line.find("Sent ") != std::string::npos; }) == 1);

    // Different presets may share an input. Only unanimous player mappings
    // are usable without an explicit selection, including Denon aliases.
    auto& second = cfg.targets[2];
    second.equipment.input = "BD";
    for (const auto other : {Scene::shield, Scene::off, Scene::disc}) {
        second.playback = other;
        const auto face = Room(cfg).snapshot(0).face;
        CHECK(!face.sceneTiles[0].selected && !face.sceneTiles[1].selected);
        CHECK(face.controls.volume && face.controls.playback == (other == Scene::disc));
        CHECK(face.time.empty() == (other != Scene::disc));
    }
}

void freshReports(const Config& cfg) {
    struct Monitor : MockEquipment {
        using MockEquipment::MockEquipment;
        PlayerReport report;
        std::optional<av::State> delayed;
        // SceneRun is templated. This fixture supplies delayed reads in place of the normal mock.
        // cppcheck-suppress duplInheritedMember
        void read(av::State& seen, Millis now) {
            if (delayed)
                seen = *delayed;
            else
                MockEquipment::read(seen, now);
        }
        const PlayerReport& readPlayer(Scene, Millis) const { return report; }
    } devices(cfg);
    SceneRun run(cfg, {});
    run.tick(devices, 0);
    CHECK(run.controls(0).volume && !run.controls(0).playback);
    devices.report = {Scene::shield, 10, {1000, 10000, 10, true}, "AAC", "H.264", "First"};
    run.tick(devices, 10);
    CHECK(run.controls(10).playback);
    puck::Face face;
    showHome(face, run, cfg.targets, devices.receiver(), 10, {});
    CHECK(face.audio == "AAC" && face.video == "H.264" && face.detail == "First");
    devices.delayed = run.seen();
    run.setConnected(false, 20);
    run.setConnected(true, 30);
    run.tick(devices, 30);
    CHECK(!run.controls(30).volume && run.seen().input.at(30).empty());
    devices.delayed.reset();
    run.tick(devices, 31);
    CHECK(run.controls(31).volume && !run.controls(31).playback); // Same route, old player response.
    showHome(face, run, cfg.targets, devices.receiver(), 31, {});
    CHECK(face.audio == "Waiting for player" && face.video.empty() && face.detail.empty());
    CHECK(face.time.empty() && face.progress == -1);
    devices.report = {Scene::disc, 40, {2000, 9000, 40, true}};
    run.tick(devices, 40);
    CHECK(!run.controls(40).playback); // Fresh response for the wrong player.
    devices.report = {Scene::shield, 50, {1000, 10000, 50, true}};
    run.tick(devices, 50);
    CHECK(run.controls(50).playback);
    showHome(face, run, cfg.targets, devices.receiver(), 50, {});
    CHECK(face.controls.playback && face.audio.empty() && face.video.empty() && face.detail.empty());
    run.tick(devices, 100);
    CHECK(run.controls(50 + av::maxAge).volume && !run.controls(50 + av::maxAge).playback);
    CHECK(!run.roomOff(100 + av::maxAge));

    auto idle = cfg;
    idle.initial = 0;
    Room off(idle);
    CHECK(off.menuOpen() && !off.snapshot(0).face.canTurnOff);
    off.toggleConnection(1);
    off.setPlugTest(MockEquipment::PlugTest::offline);
    off.press(Key::home, 2);
    off.toggleConnection(3);
    CHECK(!off.menuOpen() && off.snapshot(3).status == "Room state unknown");
    off.setPlugTest(MockEquipment::PlugTest::normal);
    off.update(4);
    CHECK(off.menuOpen() && off.snapshot(4).status == "Room off");
}

void scenePairs(Config cfg, TvLink link = TvLink::independent) {
    const Millis end = link == TvLink::independent ? 6001 : 10001;
    const Key keys[] = {Key::off, Key::scene1, Key::scene2, Key::scene3, Key::scene4};
    for (size_t i = 0; i < cfg.targets.size(); ++i) {
        cfg.initial = i;
        for (size_t j = 0; j < cfg.targets.size(); ++j) {
            Room room(cfg, {}, link);
            room.press(keys[j], 1);
            for (Millis t = 126; t <= end; t += 125)
                room.update(t);
            const bool linkedChange =
                link != TvLink::independent && cfg.targets[i].equipment.tv != cfg.targets[j].equipment.tv;
            if (i && j && !linkedChange) { // Ordinary active input changes keep power.
                CHECK(room.seen().switches[0].since() == 0 && room.seen().switches[1].since() == 0);
                CHECK(room.seen().receiver.since() == 0);
            }
            CHECK(room.decision().phase == av::Phase::ready);
            CHECK(av::plan(cfg.targets[j].equipment, room.seen(), end, cfg.timing).phase == av::Phase::ready);
            CHECK(room.snapshot(end).status == (j == 0 ? "Room off" : "Playing"));
        }
    }
}

void scenes(Config cfg) {
    using P = av::Power;
    cfg.initial = 0;
    cfg.timing.timeout = 1000; // Shorter than Plug B's two-second response.
    unsigned plugBStops = 0;
    OutputLog log([&](const std::string& line) {
        if (line.find("Sent Plug B off") != std::string::npos)
            ++plugBStops;
    });
    Room room(cfg, {}, TvLink::independent, {}, log);
    CHECK(room.menuOpen());
    room.press(Key::scene1, 100);
    CHECK(room.seen().receiver.at(100) == P::off);
    CHECK(!room.snapshot(100).face.controls.volume && room.snapshot(100).face.volume == "--");
    room.turn(1, 101);
    room.press(Key::mute, 102);
    room.update(225);
    CHECK(room.seen().receiver.at(225) == P::on && room.seen().tv.at(225) == P::off);
    CHECK(room.snapshot(225).face.volume == "-32.0" && !room.snapshot(225).face.muted);
    room.update(350);
    room.update(475);
    CHECK(room.seen().input.at(475) == "Blu-ray");
    CHECK(room.snapshot(475).face.controls.playback);
    room.update(3224);
    CHECK(room.snapshot(3224).status == "Plug A on in 1 s");
    room.update(3225);
    CHECK(room.seen().switches[0].at(3225) == P::off);
    room.update(3350);
    CHECK(room.seen().switches[0].at(3350) == P::on && room.seen().switches[1].at(3350) == P::off);
    room.update(3475);
    CHECK(room.seen().switches[1].at(3475) == P::on);
    room.press(Key::scene4, 3500);
    CHECK(room.decision().phase == av::Phase::finishing); // Disc audio was already sent.
    room.update(3625);
    room.update(3750);
    room.update(3875);
    CHECK(room.seen().tv.at(3875) == P::off && room.seen().input.at(3875) == "Bluetooth");
    CHECK(room.seen().switches[0].since() == 3350 && room.seen().switches[1].since() == 3475);

    room.applyTest(MockEquipment::PlugTest::slow, 3900); // Slow B
    room.press(Key::off, 4000);
    room.update(4125);
    CHECK(room.seen().switches[0].at(4125) == P::off && room.seen().switches[1].at(4125) == P::on);
    room.update(5125); // The original response is still on the way.
    CHECK(room.decision().phase == av::Phase::confirming && room.decision().attempt == 2);
    CHECK(plugBStops == 1);
    room.update(6125);
    CHECK(plugBStops == 1);
    CHECK(room.snapshot(6125).status == "Denon off in 3 s");
    CHECK(room.snapshot(6125).face.notice == "Denon off" && room.snapshot(6125).face.detail == "in 3 s");
    room.press(Key::scene2, 9025);
    for (Millis t = 9150; t <= 11775; t += 125)
        room.update(t);
    CHECK(room.seen().receiver.at(11775) == P::on && room.seen().receiver.since() == 225);
    CHECK(room.seen().input.at(11775) == "Media Player");
    CHECK(room.seen().switches[0].at(11775) == P::on && room.seen().switches[1].at(11775) == P::on);
    room.press(Key::off, 12000);
    room.update(12125);
    room.press(Key::scene2, 12250); // B already accepted the off request.
    CHECK(room.decision().phase == av::Phase::finishing);
    room.update(14125);
    CHECK(room.seen().switches[1].at(14125) == P::off);
    room.update(14250);
    room.update(16250);
    CHECK(room.seen().switches[1].at(16250) == P::on);
    CHECK(room.seen().receiver.since() == 225);
    room.press(Key::off, 17000);
    room.update(17125);
    room.update(19125);
    room.update(22125);
    CHECK(room.seen().receiver.at(22125) == P::on);
    room.update(22250);
    CHECK(room.seen().receiver.at(22250) == P::off && room.seen().tv.at(22250) == P::on);
    room.update(22375);
    CHECK(room.seen().tv.at(22375) == P::off && room.menuOpen());
    CHECK(room.snapshot(22375).status == "Room off" && room.snapshot(22375).face.notice.empty());
    room.update(14422375);
    CHECK(room.screen() == Screen::asleep);
}

Dashboard sceneFaults(const Config& cfg) {
    using P = av::Power;
    Room cancelled(cfg);
    cancelled.press(Key::off, 20);
    auto pending = cancelled.snapshot(20).face;
    const auto cancel = ui::pageFor(pending).taps.at(233, 233);
    CHECK(cancel == Key::cancelScene);
    pending.pages.scenes.cancel = Key::none;
    CHECK(ui::pageFor(pending).taps.at(233, 233) == Key::none);
    cancelled.press(cancel, 30);
    cancelled.update(10000);
    CHECK(cancelled.seen().receiver.at(10000) == P::on);

    Room room(cfg);
    room.applyTest(MockEquipment::PlugTest::offline, 2);
    room.press(Key::off, 100);
    room.update(225);
    CHECK(room.snapshot(225).rows[3].value == "Off  /  Unknown");
    room.update(4225);
    CHECK(!room.snapshot(4225).retry && room.snapshot(4225).note == "Audio off  /  2/3  /  No reading");
    room.update(8225);
    room.update(12225);
    const auto held = room.snapshot(12225);
    CHECK(held.retry && held.status == "Plug B timed out");
    CHECK(held.face.view == View::scenes && held.face.warning && held.face.notice == "Plug B" &&
          held.face.detail == "Timed out");
    const auto heldTaps = ui::pageFor(held.face).taps;
    CHECK(heldTaps.at(233, 233) == Key::retryOff && heldTaps.at(330, 130) == Key::scene2);
    auto noCenter = held.face;
    noCenter.pages.scenes.center = Key::none;
    CHECK(ui::pageFor(noCenter).taps.at(233, 233) == Key::none);
    CHECK(room.seen().receiver.at(12225) == P::on && room.seen().tv.at(12225) == P::on);

    room.applyTest(MockEquipment::PlugTest::stuck,
                   12300); // Stuck on. Recovery alone does not restart a failed scene.
    CHECK(room.snapshot(12300).retry);
    room.press(heldTaps.at(233, 233), 12400);
    CHECK(ui::pageFor(room.snapshot(12400).face).taps.at(233, 233) == Key::cancelScene);
    room.update(12525);
    room.applyTest(MockEquipment::PlugTest::normal,
                   12600); // Normal again. The retry should finish shutdown unaided.
    room.update(16400);
    room.update(16525);
    CHECK(room.snapshot(16525).status == "Denon off in 3 s");
    room.update(19525);
    room.update(19650);
    room.update(19775);
    CHECK(room.snapshot(19775).status == "Room off");
    return held;
}

void switchDiagnostics(Json doc) {
    // The lamp sorts first. The retry control still exercises the protected outlet.
    doc["switches"]["lamp"] = {{"label", "Lamp"}, {"via", "home_assistant"}};
    Room expanded(parseConfig(doc));
    expanded.applyTest(MockEquipment::PlugTest::offline, 2);
    CHECK(expanded.snapshot(2).plugTest == "Plug B lost");
    CHECK(expanded.seen().switches[2].at(2) == av::Power::unknown);
    CHECK(expanded.seen().switches[1].at(2) == av::Power::on);
    expanded.openPicker();
    expanded.movePicker(true); // Wrap from the last protected switch to the lamp.
    CHECK(expanded.snapshot(2).rows[1].value == "Lamp");
    CHECK(expanded.snapshot(2).plugTest == "Plug B lost"); // Browsing changes nothing.
    expanded.closePicker();
    expanded.openPicker();
    CHECK(expanded.snapshot(2).rows[1].value == "Plug B");
    expanded.movePicker(false);
    expanded.applyTest(MockEquipment::PlugTest::stuck, 3);
    CHECK(expanded.snapshot(3).plugTest == "Plug A stuck" && !expanded.snapshot(3).switchPicker);
    CHECK(expanded.seen().switches[2].at(3) == av::Power::on);
    expanded.press(Key::off, 4);
    expanded.openPicker();
    expanded.movePicker(false);
    expanded.applyTest(MockEquipment::PlugTest::offline, 5);
    expanded.update(129);
    CHECK(expanded.seen().outlet(1).at(129) == av::Power::on); // Already ignored by Plug A.
    CHECK(expanded.seen().outlet(0).at(129) == av::Power::unknown);

    Room idle(parseConfig(doc));
    idle.openPicker();
    CHECK(idle.snapshot(av::maxAge).rows[2].value == "Stale"); // Picker still owns the reading row.

    doc["switches"].erase("sub_b");
    doc["switches"].erase("lamp");
    for (auto& group : doc["subscenes"])
        group["set"].erase("sub_b");
    Room single(parseConfig(doc));
    single.openPicker();
    CHECK(!single.snapshot(0).switchPicker->multiple);
    single.applyTest(MockEquipment::PlugTest::slow, 1);
    CHECK(single.snapshot(1).plugTest == "Plug A slow");

    for (const auto* key : {"switches", "subscenes", "new_scene_defaults", "all_off", "receiver_guard"})
        doc.erase(key);
    for (auto& scene : doc["scenes"])
        scene.erase("after_route");
    Room bare(parseConfig(doc));
    bare.openPicker();
    CHECK(!bare.snapshot(1).switchPicker);
    CHECK(bare.snapshot(1).plugTest.empty());
    bare.press(Key::off, 2);
    CHECK(bare.decision().command.device == av::Device::receiver);
}

void switchOutage(Config cfg) {
    // A third required switch is unavailable. The confirmed player and
    // direct volume controls remain usable even after scene retries stop.
    cfg.initial = 2;
    cfg.timing.maxAttempts = 1;
    cfg.timing.timeout = 500;
    cfg.switches.push_back({"amp", "Auxiliary amp"});
    cfg.targets[2].equipment.switches.afterRoute.push_back({2, true, true, 0, 0});
    Room room(cfg);
    room.setPlugTest(MockEquipment::PlugTest::offline, 2);
    room.press(Key::scene2, 100);
    CHECK(room.decision().phase == av::Phase::missing && room.decision().command.slot == 2);
    room.press(Key::play, 150);
    CHECK(!room.playing(150));
    room.update(600);
    CHECK(room.decision().phase == av::Phase::failed);
    room.turn(1, 620);
    room.update(695);
    room.update(820);
    const auto face = room.snapshot(820).face;
    CHECK(face.controls.volume && face.volume == "-31.5");
    CHECK(face.controls.playback && face.active == Scene::shield);
    CHECK(face.notice == "Auxiliary amp timed out");
}

void lateInput(Config cfg) {
    Room changed(cfg);
    changed.press(Key::scene3, 10);
    changed.press(Key::scene2, 100);
    changed.press(Key::scene1, 200); // The intermediate Shield goal must never run.
    CHECK(changed.decision().phase == av::Phase::finishing);
    changed.update(760);
    CHECK(changed.decision().command.input == "Blu-ray" && changed.decision().attempt == 1);
    changed.update(885);
    CHECK(changed.snapshot(885).face.source == "Blu-ray");

    // A timed-out write can still land. Observe it, but wait for a manual retry.
    cfg.timing.timeout = 125;
    cfg.timing.maxAttempts = 1;
    Room lost(cfg);
    lost.press(Key::scene3, 10);
    lost.press(Key::scene2, 100);
    lost.update(225);
    CHECK(lost.snapshot(225).retry && !lost.snapshot(225).face.controls.playback);
    lost.update(760);
    CHECK(lost.receiver().zone.input == "CBL/SAT" && lost.snapshot(760).retry);
    lost.retry(800);
    CHECK(lost.decision().command.input == "Media Player");
    lost.update(925);
    CHECK(lost.decision().phase == av::Phase::ready && lost.snapshot(925).face.source == "Shield");
}

void playbackClock(Config config) {
    config.initial = 0;
    for (bool ticks : {false, true}) {
        Room player(config);
        player.press(Key::scene4, 0);
        player.update(125);
        player.update(250); // Bluetooth confirmed, playback starts here.
        if (ticks)
            player.update(500);
        player.press(Key::play, 1250);
        CHECK(player.snapshot(1250).face.time == "-3:55");
        if (ticks)
            player.update(10000);
        CHECK(player.snapshot(10999).face.time.empty() == !ticks);
        player.update(11000); // Refresh the receiver after the long pause.
        player.press(Key::play, 11000);
        CHECK(player.snapshot(11000).face.time == "-3:55");
        if (ticks)
            player.update(12500);
        player.press(Key::next, 13000);
        player.update(13000);
        CHECK(player.snapshot(13000).face.time == "-3:56");
    }
}

void inputs(const Config& cfg) {
    CHECK(onRim(cx + 250, cy) && !onRim(cx + 220, cy));
    Drag drag;
    drag.begin(cx - 250, cy + 14);
    CHECK(drag.move(cx - 250, cy - 14) == 1);
    CHECK(drag.move(cx - 250, cy + 16) == -1);
    drag.begin(cx + 250, cy);
    CHECK(drag.move(cx + 250, cy + 18) == 0);
    CHECK(drag.move(cx + 1, cy) == 0 && drag.move(cx - 1, cy) == 0);
    CHECK(drag.move(cx - 250, cy) == 0);
    CHECK(drag.move(cx - 250, cy - 18) == 0); // Discard the previous partial step.
    CHECK(drag.move(cx - 250, cy - 30) == 1);
    Room room(cfg);
    Millis now = 60000;
    auto tick = [&] { room.update(now += 125); };
    auto face = [&] { return room.snapshot(now).face; };
    room.update(now);
    room.turn(1, ++now);
    CHECK(room.screen() == Screen::awake && face().volume == "--");
    tick();
    CHECK(face().volume == "-32.0");
    tick();
    CHECK(face().volume == "-31.5");
    room.turn(1000, ++now);
    tick(); // Dispatch the bounded request.
    tick(); // Read it back.
    CHECK(face().volume == "-28.5");
    room.turn(-1000, ++now);
    tick();
    tick();
    CHECK(face().volume == "-31.5");
    room.press(Key::play, ++now);
    CHECK(!face().playing);
    room.press(Key::mute, ++now);
    CHECK(!face().muted);
    tick();
    CHECK(face().muted);
    room.press(Key::scene4, ++now);
    room.press(Key::next, ++now);
    CHECK(face().time.empty());
    tick();
    tick();
    CHECK(face().detail == "Night Train");
    room.press(Key::next, ++now);
    CHECK(face().detail == "Blue Hour");
    room.press(Key::previous, ++now);
    CHECK(face().detail == "Night Train");
    tick();
    CHECK(room.snapshot(now).note == "Up next   Blue Hour");
}

void linkedTvDemo(Display& display, Config cfg) {
    using P = av::Power;
    cfg.initial = cfg.sceneIndex("shield");
    Room room(cfg, {}, TvLink::standby);
    room.press(Key::scene4, 1);
    room.update(126);
    room.update(251);
    const auto lead = room.snapshot(251);
    CHECK(lead.status == "TV off in 3 s" && lead.face.notice == lead.status);
    CHECK(lead.face.controls.volume && !lead.face.controls.playback && lead.face.time.empty());
    CHECK(lead.rows[3].value == "Off  /  Off");
    capture(display, lead, "tv-standby");

    room.update(3251);
    CHECK(room.decision().command.device == av::Device::tv);
    CHECK(!room.snapshot(3251).face.controls.volume);
    room.press(Key::scene2, 3300); // Replaced after the TV accepted standby.
    CHECK(room.decision().phase == av::Phase::finishing);
    CHECK(!room.snapshot(3300).face.controls.playback);
    room.turn(6, 3310);
    room.update(3376);
    CHECK(room.seen().receiver.at(3376) == P::off && room.seen().tv.at(3376) == P::off);
    room.update(3501);
    CHECK(room.seen().tv.at(3501) == P::on && room.seen().receiver.at(3501) == P::off);
    room.update(3626);
    CHECK(room.snapshot(3626).face.volume == "-32.0");
    CHECK(room.decision().phase == av::Phase::settling && room.decision().remaining == 3000);
    for (Millis t = 3751; t <= 6876; t += 125)
        room.update(t);
    CHECK(room.decision().phase == av::Phase::ready && room.snapshot(6876).face.active == Scene::shield);
}

void sceneAudio(Display& display, Json example) {
    auto& items = example["scenes"];
    items[2]["input"] = "SAT/CBL";
    items[3]["audio"]["compression"] = "high";
    Room room(parseConfig(example));
    room.press(Key::mute, 1);
    room.press(Key::scene3, 10);
    room.update(600); // The simulated route has not changed yet.
    CHECK(room.receiver().zone.input == "Media Player");
    CHECK(room.receiver().signal->compression == denon::Compression::off);
    room.update(760);
    CHECK(room.receiver().zone.input == "CBL/SAT");
    CHECK(room.snapshot(760).status == "Setting Compression");
    room.update(885);
    CHECK(room.receiver().signal->compression == denon::Compression::low);
    CHECK(room.receiver().signal->dynamicVolume == denon::DynamicVolume::off);
    room.update(1010);
    CHECK(room.receiver().signal->dynamicVolume == denon::DynamicVolume::light);
    CHECK(room.snapshot(1010).face.muted && room.snapshot(1010).face.volume == "-32.0");
    room.press(Key::mute, 1011);
    capture(display, room.snapshot(1011), "scene-audio");

    room.press(Key::scene1, 1100);
    room.update(1225); // The compression command has already been submitted.
    room.press(Key::scene4, 1250);
    room.update(1375);
    CHECK(room.receiver().signal->compression == denon::Compression::medium);
    for (Millis t = 1500; t <= 1875; t += 125)
        room.update(t);
    CHECK(room.receiver().zone.listeningMode == "Stereo");
    CHECK(room.receiver().signal->dynamicVolume == denon::DynamicVolume::off);
    CHECK(!room.receiver().signal->compression);
    CHECK(room.snapshot(1875).note == "Compression unavailable");
    CHECK(room.snapshot(1875).status == "Playing");

    items[0]["audio"]["volume"] = "-20";
    bool rejected = false;
    try {
        parseConfig(example);
    } catch (const std::runtime_error&) {
        rejected = true;
    }
    CHECK(rejected);
}
} // namespace

void checkScenes(Display& display, const Config& cfg, const Json& example) {
    targets(example);
    joinPlayback(cfg);
    freshReports(cfg);
    switchDiagnostics(example);
    switchOutage(cfg);
    auto changed = example;
    changed["scene_worker"] = {{"max_attempts", 2}, {"timeout_ms", 500}};
    CHECK(parseConfig(changed).timing.maxAttempts == 2 && parseConfig(changed).timing.timeout == 500);
    changed["subscenes"]["audio_on"]["receiver_on_ms"] = 750;
    CHECK(parseConfig(changed).targets[1].equipment.switches.afterRoute.at(0).receiverOnMs == 750);
    changed["subscenes"]["audio_on"]["receiver_on_ms"] = -1;
    bool rejected = false;
    try {
        parseConfig(changed);
    } catch (const std::runtime_error&) {
        rejected = true;
    }
    CHECK(rejected);
    CHECK(cfg.policy.darkAfter == 60000 && cfg.policy.sleepAfter == 14400000);
    scenePairs(cfg);
    scenePairs(cfg, TvLink::standby);
    scenePairs(cfg, TvLink::both);
    scenes(cfg);
    inputs(cfg);
    lateInput(cfg);
    playbackClock(cfg);
    sceneAudio(display, example);
    capture(display, sceneFaults(cfg), "scene-hold");
    CHECK(display.tap(830, 580).tool == Tool::retry);
    linkedTvDemo(display, cfg);
}
} // namespace desktop_tests
