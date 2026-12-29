#include "simulator_checks.h"
#include "denon/denon_demo.h"
#include "denon/denon_trace.h"
#include "denon/denon_trial.h"
#include "denon/denon_view.h"
#include <denon/denon_dial.h>
#include "simulator/room.h"
#include <fstream>
#include <sstream>

namespace desktop_tests {
using namespace sim;
using namespace puck;
namespace {
void denonPolling() {
    DenonMonitor view;
    denon::Zone zone{denon::Power::on, "BD", -40, false, "Stereo"};
    denon::Signal pcm{"PCM", "48 kHz", "2160p", "1080p"};
    CHECK(view.due(0) && !view.detailRequest());
    view.record({zone, {}}, 0, 100);
    CHECK(view.snapshot(100).face.volume == "-40.0" && view.snapshot(100).face.detail.empty());
    CHECK(view.due(100) && view.detailRequest() && view.detailRequest()->input == "BD");
    view.record({zone, pcm}, 100, 400);
    CHECK(!view.due(400) && view.due(2100) && !view.detailRequest());

    // A remote can change volume without interrupting the active signal.
    zone.volumeDb = -42;
    view.record({zone, {}}, 2100, 2200);
    CHECK(view.snapshot(2200).face.volume == "-42.0" && !view.snapshot(2200).face.detail.empty());
    CHECK(!view.due(2200));
    view.record({zone, {}}, 4200, 4400);
    CHECK(view.due(4400) && view.detailRequest());
    CHECK(view.snapshot(6100).face.detail.empty() && view.snapshot(6100).connected);
    CHECK(view.snapshot(6100).face.video.empty());
    view.record({zone, pcm}, 4400, 6200);

    zone.input = "MPLAY";
    view.record({zone, {}}, 6400, 6500);
    CHECK(view.snapshot(6500).face.detail.empty() && view.detailRequest() &&
          view.detailRequest()->input == "MPLAY");
    view.failed("Denon unreachable", 6600);
    CHECK(!view.snapshot(6600).connected && !view.due(11599) && view.due(11600));
    CHECK(!view.detailRequest());
    zone.power = denon::Power::standby;
    view.record({zone, {}}, 11600, 11700);
    CHECK(view.snapshot(11700).face.audio == "Standby" && !view.detailRequest());
    CHECK(!view.snapshot(17600).connected);

    // A new listening mode on the same input invalidates both signal lines.
    zone.power = denon::Power::on;
    view.record({zone, {}}, 18000, 18050);
    view.record({zone, pcm}, 18050, 18100);
    CHECK(!view.snapshot(18100).face.video.empty());
    zone.listeningMode = "Direct";
    view.record({zone, {}}, 18200, 18300);
    const auto changed = view.snapshot(18300);
    CHECK(changed.face.detail.empty() && changed.face.video.empty() && view.detailRequest());
    CHECK(view.inputSince() == 18050);
    view.record({zone, {}}, 18300, 18400); // Optional diagnostics unavailable.
    CHECK(view.snapshot(18400).connected && !view.due(18400));
}

void dialExpiry() {
    DenonDial dial;
    denon::Zone zone{denon::Power::on, "BD", -40, false, "Stereo"};
    denon::Signal pcm{"PCM", "48 kHz", "2160p", "1080p"};
    dial.begin(0);
    dial.finish(denon::Reading{zone, {}}, 100);
    dial.begin(100);
    dial.finish(denon::Reading{zone, pcm}, 200);
    dial.begin(4100);
    dial.finish(denon::Reading{zone, {}}, 4200);
    CHECK(dial.poll.detailRequest() && !dial.face.detail.empty());
    dial.begin(4200);
    CHECK(!dial.tick(6099) && dial.tick(6100));
    CHECK(dial.pending() && dial.face.detail.empty() && dial.face.video.empty());
    CHECK(dial.face.volume == "-40.0" && !dial.face.warning);
    dial.finish(denon::Reading{zone, {}}, 6200);
    CHECK(!dial.pending() && dial.face.volume == "-40.0" && dial.face.detail.empty());
}

void denonReplay(Display& display) {
    std::ifstream source("denon.example.jsonl");
    DenonReplay replay(source);
    CHECK(!replay.snapshot(0).connected);
    CHECK(replay.snapshot(125).face.audio == "Standby");
    auto pcm = replay.snapshot(2500);
    CHECK(pcm.face.observer == "DENON REPLAY" && pcm.face.readOnly() && pcm.status == "Replaying");
    CHECK(pcm.face.detail == "PCM  2.0  48 kHz" && pcm.extraRows[0].value == "--");
    CHECK(replay.snapshot(4375).face.volume == "-46.5");
    CHECK(replay.snapshot(6500).face.detail.empty()); // No signal from MPLAY on BD.
    const auto disc = replay.snapshot(6750);
    CHECK(disc.face.audio == "Mode  Dolby Surround" && disc.face.detail == "Dolby Digital  5.1  48 kHz");
    CHECK(disc.face.video == "2160p HDR10 > 2160p SDR");
    CHECK(disc.extraRows[0].value == "Medium" && disc.extraRows[3].value == "Off");
    const auto prefs = displayOptions({{"display", {{"volume_ring", false}, {"show_audio", false}}}});
    const auto compact = replay.snapshot(6750, prefs);
    CHECK(!compact.face.settings.volumeRing && compact.face.audio.empty() && compact.face.detail.empty());
    CHECK(compact.extraRows[0].value == disc.extraRows[0].value && compact.note == disc.note);
    capture(display, disc, "denon-replay");
    CHECK(display.tap(cx, cy).key == Key::none);
    CHECK(replay.snapshot(8625).face.muted);
    CHECK(replay.snapshot(11000).face.detail == pcm.face.detail);
    const auto lost = replay.snapshot(14625);
    CHECK(!lost.connected && lost.face.detail.empty() && lost.rows[0].value == "Unknown");
    capture(display, lost, "denon-replay-lost");
    CHECK(replay.snapshot(19750).rows[3].value == "--");
    CHECK(replay.snapshot(20000).rows[3].value == "Off");
    CHECK(replay.snapshot(30000, prefs).face.audio == "Standby");
    CHECK(replay.snapshot(30000).status == "Replay complete");

    replay.step(-1, 30000);
    // The later PCM reading did not report any channels.
    CHECK(replay.snapshot(50000).face.detail == "Signal  PCM  48 kHz");
    CHECK(replay.snapshot(50000).status == "Paused");
    replay.step(-3, 50000);
    CHECK(!replay.snapshot(50000).face.muted);
    replay.toggle(50000);
    CHECK(replay.snapshot(50125).face.detail == pcm.face.detail);
    replay.restart(51000);
    CHECK(!replay.snapshot(51000).connected);

    // A late response expires from dispatch, even if playback skips over the gap.
    std::istringstream slow("{\"at_ms\":2000,\"read_ms\":1900,\"zone\":{\"on\":true,\"input\":\"BD\"}}\n"
                            "{\"at_ms\":8100,\"read_ms\":6100,\"zone\":{\"on\":true,\"input\":\"BD\"}}\n");
    DenonReplay delay(slow);
    CHECK(delay.snapshot(6099).connected && delay.snapshot(6100).status == "Reading expired");
    CHECK(delay.snapshot(8100).status == "Reading expired");
    std::istringstream broken("{\"at_ms\":20,\"read_ms\":5,\"unavailable\":true}\n{\"at_ms\":");
    bool rejected = false;
    try {
        DenonReplay invalid(broken);
    } catch (const std::runtime_error& e) {
        rejected = std::string(e.what()).find("line 2") != std::string::npos;
    }
    CHECK(rejected);
}

void denonTrialChecks(Display& display) {
    for (double db : {-80.0, -41.1, 0.0}) {
        bool invalid = false;
        try {
            DenonTrial trial(db);
        } catch (const std::invalid_argument&) {
            invalid = true;
        }
        CHECK(invalid);
    }
    denon::Zone zone{denon::Power::on, "BD", -45.0, false, "Stereo"};
    DenonTrial trial(-45);
    CHECK(!trial.snapshot(0).canArm);
    trial.record(zone, 0, 10);
    display.render(trial.snapshot(10));
    CHECK(display.tap(cx, cy - 177).key == Key::none); // Only the side panel can arm a live trial.
    CHECK(display.tap(cx, cy + 177).key == Key::none);
    CHECK(display.tap(710, 425).tool == Tool::armStep);
    capture(display, trial.snapshot(10, true), "denon-step-ready");
    CHECK(display.tap(cx, cy - 177).key == Key::armStep);
    trial.arm(20);
    display.render(trial.snapshot(20));
    CHECK(display.tap(858, 425).tool == Tool::cancelStep);
    CHECK(display.tap(cx, cy + 177).key == Key::quieter);
    CHECK(display.tap(cx + 177, cy).key == Key::none && display.tap(cx, cy).key == Key::none);
    CHECK(display.tap(cx, cy - 177).key == Key::none);
    capture(display, trial.snapshot(20, true), "denon-step-armed");
    CHECK(display.tap(cx, cy - 177).key == Key::cancelStep);
    trial.turn(-30, 21);
    auto step = trial.dispatch(22);
    CHECK(step && step->before.volumeDb == -45.0 && step->remainingMs == 2999);
    CHECK(denon::commandPath(step->target) == "/goform/formiPhoneAppVolume.xml?1+-45.5");
    trial.turn(-2, 23);
    CHECK(!trial.dispatch(24));
    trial.record(zone, 22, 60);
    CHECK(!trial.due(309) && trial.due(310) && !trial.dispatch(310));
    CHECK(trial.snapshot(310).face.volume == "-45.0");
    auto after = zone;
    after.volumeDb = -45.5;
    trial.record(after, 310, 350);
    capture(display, trial.snapshot(350, true), "denon-step-confirmed");
    CHECK(trial.snapshot(350).status == "Step confirmed" && trial.snapshot(350).face.volume == "-45.5");
    CHECK(display.tap(cx, cy + 177).key == Key::none);
    trial.record(zone, 1400, 1450);
    const auto takeover = trial.snapshot(1450);
    CHECK(!takeover.canArm && takeover.face.volume == "-45.0");
    CHECK(takeover.face.audio == "Confirmed -45.5 dB" && takeover.face.detail == "Level changed");
    CHECK(trial.elapsed() == "329 ms"); // From the gesture, including the wait for dispatch.

    DenonTrial guarded(-45);
    auto changed = zone;
    changed.power = denon::Power::standby;
    guarded.record(changed, 0, 1);
    CHECK(!guarded.snapshot(1).canArm);
    changed = zone;
    changed.muted = true;
    guarded.record(changed, 2, 3);
    CHECK(!guarded.snapshot(3).canArm);
    changed.muted.reset();
    guarded.record(changed, 4, 5);
    CHECK(!guarded.snapshot(5).canArm);
    guarded.record(zone, 6, 7);
    guarded.arm(8);
    guarded.turn(1, 9);
    guarded.turn(-1, 10);
    CHECK(!guarded.dispatch(11));
    guarded.arm(12);
    changed = zone;
    changed.input = "MPLAY";
    guarded.record(changed, 13, 14);
    guarded.turn(-1, 15);
    CHECK(!guarded.dispatch(16));
    guarded.arm(17);
    guarded.turn(-1, 18);
    changed.volumeDb = -47;
    guarded.record(changed, 18, 19);
    CHECK(!guarded.dispatch(20) && !guarded.snapshot(20).canArm);
    guarded.record(zone, 30, 31);
    guarded.arm(32);
    guarded.turn(-1, 3030);
    CHECK(!guarded.dispatch(3031)); // Stale even if the user acted within ten seconds.
    guarded.record(zone, 4000, 4001);
    guarded.arm(4002);
    for (Millis t = 5000; t <= 14000; t += 1000)
        guarded.record(zone, t, t + 1);
    guarded.turn(-1, 14002);
    CHECK(!guarded.dispatch(14003));

    // A poll already in flight fails after the gesture. Recovery must
    // require a fresh arm, never act on the queued turn.
    DenonTrial disconnected(-45);
    disconnected.record(zone, 0, 1);
    disconnected.arm(2);
    disconnected.turn(-1, 3);
    disconnected.finish({}, 2, 4);
    disconnected.record(zone, 5100, 5120);
    disconnected.turn(-1, 5121);
    CHECK(!disconnected.dispatch(5122) && disconnected.snapshot(5122).canArm);

    // Each path owns a fresh trial. An armed session cannot be copied.
    const auto startTrial = [&](OutputLog log = {}) {
        DenonTrial pending(-45, std::move(log));
        pending.record(zone, 0, 1);
        pending.arm(2);
        pending.turn(-1, 3);
        CHECK(pending.dispatch(4));
        return pending;
    };
    auto pending = startTrial();
    auto lost = startTrial();
    lost.failed("Timeout", 5);
    capture(display, lost.snapshot(6, true), "denon-step-lost");
    lost.record(zone, 5100, 5120);
    CHECK(lost.snapshot(5120).status == "Not confirmed" && !lost.snapshot(5120).canArm);
    auto skipped = startTrial();
    skipped.skipped(5);
    CHECK(skipped.snapshot(5).status == "No step sent" && skipped.due(5));
    auto slowGuard = startTrial();
    slowGuard.tick(3003);
    slowGuard.skipped(3400);
    CHECK(slowGuard.elapsed() == "3000 ms" && slowGuard.snapshot(3400).status == "No step sent");
    std::string messages;
    auto late = startTrial(OutputLog([&](const auto& line) { messages += line; }));
    late.record(after, 2900, 3004);
    CHECK(late.snapshot(3004).status == "Not confirmed");
    const auto update = messages.find("Denon now reports -45.5 dB. Controls locked.");
    CHECK(update != std::string::npos && messages.find("confirmation timed out") < update);
    late.record(after, 3050, 3070);
    CHECK(messages.find("Denon now reports", update + 1) == std::string::npos);
    CHECK(late.elapsed() == "3001 ms" && !late.dispatch(3071));
    for (Millis t : {10, 310, 610})
        pending.record(zone, t, t + 10);
    CHECK(pending.snapshot(620).status == "Not confirmed" && !pending.due(870));
}

void wakeChecks(Display& display, Config cfg) {
    Room fresh(cfg);
    fresh.blank();
    fresh.turn(-1, 6000); // The reading from startup has expired.
    CHECK(fresh.snapshot(6000).face.volume == "--");
    fresh.update(6125);
    CHECK(fresh.snapshot(6125).face.volume == "-32.0");
    fresh.update(6250);
    CHECK(fresh.snapshot(6250).face.volume == "-32.5");

    // Unknown while idle is different from a confirmed running receiver.
    const auto idle = cfg.policy.sleepAfter;
    Room active(cfg);
    active.setPlugTest(MockEquipment::PlugTest::offline);
    active.press(Key::off, 1);
    for (Millis t = 126; t <= 13000; t += 125)
        active.update(t);
    active.update(idle + 13000);
    CHECK(active.snapshot(idle + 13000).retry && active.screen() == Screen::dark);

    cfg.initial = 0;
    Room quiet(cfg);
    quiet.setPlugTest(MockEquipment::PlugTest::offline);
    quiet.press(Key::off, 1);
    for (Millis t = 126; t <= 13000; t += 125)
        quiet.update(t);
    CHECK(quiet.snapshot(13000).retry);
    quiet.update(idle + 13000);
    CHECK(quiet.screen() == Screen::asleep);
    quiet.turn(1, idle + 13001);
    quiet.retry(idle + 13002);
    CHECK(quiet.screen() == Screen::asleep && quiet.snapshot(idle + 13002).retry);
    quiet.press(Key::power, idle + 13003);
    quiet.update(idle + 13004);
    CHECK(quiet.screen() == Screen::awake && quiet.snapshot(idle + 13004).retry);
    quiet.blank();
    quiet.turn(1, idle + 13005);
    CHECK(quiet.screen() == Screen::awake && quiet.seen().receiver.at(idle + 13005) == av::Power::off);

    DenonDemo demo;
    display.render(demo.snapshot());
    demo.press(display.tap(cx, cy + 177).key, 1);
    CHECK(demo.snapshot().face.screen == Screen::dark);
    demo.remote(5000); // The handheld changes -45 to -47 while polling is suspended.
    demo.update(5100);
    demo.turn(-1, 5200);
    demo.update(5499);
    CHECK(demo.snapshot().dialDemo->requests == 0 && demo.snapshot().face.volume == "--");
    CHECK(demo.snapshot().face.detail == "Turn  -0.5 dB");
    capture(display, demo.snapshot(), "denon-wake");
    demo.update(5500);
    CHECK(demo.lastPath() == "/goform/formiPhoneAppVolume.xml?1+-47.5");
    demo.update(5800);
    CHECK(demo.snapshot().face.volume == "-47.5" && demo.snapshot().dialDemo->requests == 1);

    demo.press(Key::screenOff, 5900);
    display.render(demo.snapshot());
    demo.press(display.tap(cx, cy - 178).key, 6000); // Tap over mute only wakes.
    demo.update(6030);
    CHECK(!demo.snapshot().face.muted && demo.snapshot().face.screen == Screen::awake);
    demo.press(Key::screenOff, 6100);
    demo.toggleLoss();
    demo.turn(1, 6200);
    demo.update(7400);
    demo.update(7425);
    CHECK(demo.snapshot().status == "Turn expired" && demo.snapshot().face.volume == "-47.5");
    CHECK(demo.snapshot().dialDemo->requests == 1);
    capture(display, demo.snapshot(), "denon-wake-expired");
    demo.press(Key::screenOff, 7500);
    demo.turn(1, 7510);
    demo.toggleLink(7600);
    demo.toggleLink(7700);
    demo.update(7800);
    CHECK(demo.snapshot().face.volume == "-47.5" && demo.snapshot().dialDemo->requests == 1);
    demo.press(Key::screenOff, 7900);
    demo.turn(-1, 7910);
    demo.cycle(DenonDemo::Setting::input, 8000);
    demo.update(8500);
    CHECK(demo.snapshot().face.volume == "-47.5" && demo.snapshot().dialDemo->requests == 2);
    CHECK(demo.snapshot().rows[0].value == "CBL/SAT");
}

void denonDemoChecks(Display& display) {
    DenonDemo demo;
    display.render(demo.snapshot());
    CHECK(display.tap(710, 480).tool == Tool::compression);
    CHECK(display.tap(805, 480).tool == Tool::dynamicVolume);
    CHECK(display.tap(690, 520).tool == Tool::remote && display.tap(830, 520).tool == Tool::loss);
    CHECK(display.tap(710, 580).tool == Tool::link && display.tap(830, 580).tool == Tool::standby);
    CHECK(display.tap(cx - 178, cy).key == Key::quieter && display.tap(cx + 178, cy).key == Key::louder);
    CHECK(display.tap(cx, cy).key == Key::none && display.tap(cx, cy + 177).key == Key::screenOff);
    CHECK(!demo.update(0));
    demo.turn(1, 0);
    demo.turn(-1, 0);
    CHECK(demo.snapshot().status == "No change");
    CHECK(demo.snapshot().face.volumeOnly && demo.snapshot().face.volume == "-45.0");
    demo.turn(4, 1);
    demo.update(75);
    CHECK(demo.lastPath().empty());
    demo.update(76);
    CHECK(demo.lastPath() == "/goform/formiPhoneAppVolume.xml?1+-43.0");
    CHECK(demo.snapshot().face.volume == "-45.0" && demo.snapshot().face.detail == "Target  -43.0 dB");
    demo.update(376);
    CHECK(demo.snapshot().face.volume == "-43.0" && demo.snapshot().face.audio == "Auto");
    demo.press(Key::mute, 400);
    demo.update(400);
    CHECK(demo.lastPath() == "/goform/formiPhoneAppMute.xml?1+MuteOn");
    CHECK(!demo.snapshot().face.muted);
    demo.update(700);
    CHECK(demo.snapshot().face.muted);
    demo.press(Key::mute, 710);
    demo.update(710);
    demo.update(1010);
    CHECK(!demo.snapshot().face.muted && demo.snapshot().dialDemo->requests == 3);
    demo.toggleLoss();
    demo.turn(2, 1100);
    demo.update(1175);
    CHECK(demo.snapshot().status == "Reply lost");
    demo.turn(5, 1300);
    demo.update(2375);
    CHECK(demo.snapshot().face.volume == "--");
    demo.update(2400);
    CHECK(demo.snapshot().status == "Recovered");
    CHECK(demo.snapshot().face.volume == "-42.0" && demo.snapshot().dialDemo->requests == 4);
    demo.turn(3, 2500);
    demo.update(2575);
    demo.turn(4, 2600);
    demo.remote(2650);
    demo.update(2800);
    CHECK(demo.snapshot().face.volume == "-42.5" && demo.snapshot().dialDemo->requests == 5);
    demo.turn(3, 2900);
    demo.toggleLink(2920);
    demo.turn(99, 3000);
    demo.update(3300);
    CHECK(!demo.snapshot().connected && demo.snapshot().face.volume == "--");
    CHECK(ui::PageProbe(demo.snapshot().face).at(55, 233) == Key::none &&
          !demo.snapshot().face.controls.volume);
    demo.toggleLink(3400);
    demo.update(3425);
    CHECK(demo.snapshot().face.volume == "-42.5" && demo.snapshot().dialDemo->requests == 5);
    demo.togglePower(3500);
    demo.turn(-1, 3550);
    demo.update(3600);
    CHECK(demo.snapshot().status == "Standby" && demo.snapshot().dialDemo->requests == 6);
    demo.togglePower(3700);
    demo.update(3725);
    demo.turn(1, 3730);
    demo.cycle(DenonDemo::Setting::input, 3740);
    CHECK(demo.lastPath() == "/goform/formiPhoneAppDirect.xml?SISAT/CBL");
    demo.update(4040);
    CHECK(demo.snapshot().rows[0].value == "CBL/SAT");
    demo.cycle(DenonDemo::Setting::compression, 4050);
    CHECK(demo.snapshot().rows[2].value == "Off");
    demo.update(4350);
    CHECK(demo.snapshot().rows[2].value == "Low");
    demo.cycle(DenonDemo::Setting::dynamicVolume, 4360);
    demo.update(4660);
    CHECK(demo.snapshot().rows[3].value == "Light");
    demo.cycle(DenonDemo::Setting::mode, 4670);
    demo.update(4970);
    CHECK(demo.snapshot().rows[1].value == "Stereo");
    capture(display, demo.snapshot(), "denon-demo");
    CHECK(demo.snapshot().face.volume == "-42.5");
}
} // namespace

void checkDenon(Display& display, const Config& cfg) {
    denonTrialChecks(display);
    denonDemoChecks(display);
    wakeChecks(display, cfg);
    denonPolling();
    dialExpiry();
    denonReplay(display);

    denon::Reading reading{{denon::Power::standby, "NET", -35.0, false, "Stereo"},
                           denon::Signal{"PCM", "48 kHz", "2160p", "1080p"}};
    const auto standby = denonDashboard(reading);
    CHECK(standby.connected && standby.face.readOnly() && standby.face.audio == "Standby");
    CHECK(standby.face.volume == "--" && standby.face.detail.empty() && !standby.face.playing);
    CHECK(standby.face.video.empty());
    CHECK(standby.rows[2].label == "Last level" && standby.rows[2].value == "-35.0 dB");
    capture(display, standby, "denon-standby");
    reading.zone.power = denon::Power::on;
    reading.zone.volumeDb = -31.5;
    const auto awake = denonDashboard(reading);
    CHECK(awake.face.volume == "-31.5" && awake.face.audio == "Mode  Stereo");
    CHECK(awake.face.detail == "Signal  PCM  48 kHz" && awake.face.observer == "DENON DIRECT");
    CHECK(awake.note == "HDMI  In 2160p  /  Out 1080p");
    CHECK(awake.face.video == "In 2160p  /  Out 1080p");
    capture(display, awake, "denon-active");
    const auto expired = denonUnavailable("Reading expired");
    CHECK(!expired.connected && expired.rows[0].value == "Unknown" && expired.face.volume == "--");
    CHECK(expired.face.warning && expired.face.notice == "Reading expired");
}
} // namespace desktop_tests
