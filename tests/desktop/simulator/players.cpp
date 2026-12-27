#include "simulator_checks.h"
#include <denon/denon_dial.h>
#include "players/player_view.h"
#include "players/room_view.h"
#include "players/shield_remote.h"
#include "players/tv_view.h"
#include <fstream>
#include <iostream>

namespace desktop_tests {
using namespace sim;
using namespace puck;
namespace {
void roomWatchChecks() {
    bool invalid = false;
    try {
        RoomWatch ambiguous("BD", "BD");
    } catch (const std::invalid_argument&) {
        invalid = true;
    }
    CHECK(invalid);
    RoomWatch watch("Media Player", "BD");
    DenonMonitor avr;
    denon::Zone zone{denon::Power::on, "TV Audio", -45.0, false, "Direct"};
    auto selectInput = [&](const char* input, Millis now) {
        zone.input = input;
        avr.record({zone, {}}, now, now);
        return watch.update(avr, now);
    };
    auto view = [&](Millis now) { return watch.snapshot(avr, now); };
    CHECK(watch.update(avr, 0).empty());
    CHECK(selectInput("MPLAY", 10).empty() && view(10).status == "Receiver only");
    CHECK(selectInput("Media Player", 20) == "cast 1\n");
    const std::string cast = R"({"session":1,"playback":{"state":"PLAYING","title":"First"}})"
                             "\n";
    watch.reader().feed(cast, 30);
    CHECK(view(30).note == "First" && view(30).face.readOnly());
    zone.volumeDb = -46;
    CHECK(selectInput("Media Player", 40).empty() && view(40).face.volume == "-46.0");

    CHECK(selectInput("BD", 50) == "disc 2\n");
    CHECK(view(50).note != "First" && view(50).face.progress == -1);
    const std::string disc = R"({"session":2,"playback":{"state":"PAUSED","position_ms":1,"duration_ms":4}})"
                             "\n";
    watch.reader().feed(disc + cast, 60);
    CHECK(view(60).status == "Disc  /  Paused" && view(60).face.progress == 25);
    CHECK(selectInput("Media Player", 70) == "cast 3\n");
    watch.reader().feed(cast + disc, 80);
    CHECK(view(80).status == "Connecting" && view(80).face.progress == -1);
    watch.reader().feed("{\"session\":3,", 90);
    watch.reader().feed("\"playback\":{\"state\":\"PAUSED\",\"title\":\"Back\"}}\n", 95);
    CHECK(view(95).note == "Back");
    watch.reader().feed("{\"session\":3,\"stopped\":true}\n", 100);
    CHECK(view(100).status == "Reader stopped" && view(100).face.volume == "-46.0");
    CHECK(selectInput("Media Player", 110).empty()); // No restart loop after three failures.

    CHECK(selectInput("TV Audio", 120) == "none 4\n");
    CHECK(view(120).status == "Receiver only" && view(120).face.volume == "-46.0");
    CHECK(selectInput("BD", 130) == "disc 5\n");
    zone.power = denon::Power::standby;
    CHECK(selectInput("BD", 140) == "none 6\n" && view(140).face.audio == "Standby");
    zone.power = denon::Power::on;
    CHECK(selectInput("BD", 150) == "disc 7\n");
    avr.failed("Offline", 160);
    CHECK(watch.update(avr, 160) == "none 8\n" && !view(160).connected);
    CHECK(selectInput("BD", 170) == "disc 9\n");
    CHECK(watch.update(avr, 6170) == "none 10\n" && view(6170).status == "Reading expired");
    CHECK(selectInput("BD", 6180) == "disc 11\n");
    CHECK(selectInput("BD", 13000) == "disc 12\n"); // A full expiry between UI frames.
}

void sharedPlayerChecks() {
    DenonMonitor receiver;
    DenonDial dial;
    PlayerView cast;
    auto zone = [&](const char* input, Millis now) {
        denon::Reading reading{{denon::Power::on, input, -42.5, false, "Stereo"},
                               denon::Signal{"PCM", "48 kHz", "2160p", "1080p"}};
        receiver.record(reading, now, now, false);
        dial.begin(now);
        dial.finish(reading, now, false);
    };
    auto compare = [&](Millis now) {
        dial.tick(now);
        const auto face = roomDashboard(receiver, cast, "MPLAY", now).face;
        const auto& f = dial.face;
        CHECK(f.source == face.source && f.volume == face.volume && f.muted == face.muted);
        CHECK(f.audio == face.audio && f.video == face.video && f.detail == face.detail);
        CHECK(f.progress == face.progress && f.time == face.time && f.playing == face.playing);
        CHECK(f.mediaFormat == face.mediaFormat && f.readOnly() && !f.controls.playback);
    };
    const std::string movie =
        R"({"read_ms":20,"playback":{"state":"PLAYING","rate":1,"position_ms":3000,"duration_ms":10000,"codecs":"avc1"}})"
        "\n";
    zone("MPLAY", 100);
    cast.feed(movie, 200);
    CHECK(dial.observe("MPLAY", cast.report(), 200) == PlayerMatch::attached);
    compare(1200);
    CHECK(dial.face.time == "-0:06" && dial.face.mediaFormat == "Cast  avc1");
    CHECK(dial.face.detail == "Signal  PCM  48 kHz" && !dial.face.video.empty());
    zone("BD", 1300);
    compare(1300);
    zone("MPLAY", 1400);
    cast.feed(movie, 1410); // This read started on BD.
    CHECK(dial.observe("MPLAY", cast.report(), 1410) == PlayerMatch::waiting);
    compare(1410);
    CHECK(dial.face.progress == -1 && dial.face.mediaFormat.empty());
    cast.feed(movie, 1500);
    CHECK(dial.observe("MPLAY", cast.report(), 1500) == PlayerMatch::attached);
    zone("MPLAY", 5000);
    compare(7479);
    CHECK(dial.face.progress >= 0);
    compare(7480); // Six seconds from the start of the player read.
    CHECK(dial.face.progress == -1 && !dial.face.detail.empty());
}

void shieldChecks(Display& display) {
    ShieldRemote demo(true);
    Millis now = 10;
    auto view = [&] { return demo.snapshot(now); };
    auto tap = [&](int x, int y) {
        display.render(view());
        const auto hit = display.tap(x, y);
        CHECK(demo.press(hit.key, hit.tool, ++now).empty());
        return hit;
    };
    capture(display, view(), "shield-home");
    CHECK(tap(cx, cy + 178).key == Key::none && tap(cx + 53, cy).key == Key::none);
    CHECK(tap(cx + 112, cy).key == Key::navRight && tap(cx, cy + 94).key == Key::navDown);
    CHECK(view().tvScreen->focus == 3);
    tap(cx, cy);
    CHECK(view().tvScreen->opened && view().tvScreen->playing);
    CHECK(tap(cx + 112, cy + 94).key == Key::next && view().tvScreen->clip == 2);
    display.render(view());
    const auto play = display.touch(cx, cy + 178, true);
    CHECK(play.key == Key::play && demo.press(play.key, play.tool, ++now).empty());
    CHECK(!view().tvScreen->playing);
    display.render(view()); // The capture helper resets the pointer, so capture after release.
    CHECK(display.touch(cx, cy + 178, true).key == Key::none);
    CHECK(display.touch(cx, cy + 178, false).key == Key::none);
    capture(display, view(), "shield-pause");
    CHECK(tap(706, 533).tool == Tool::input && view().status == "Other input");
    CHECK(tap(cx, cy + 178).key == Key::none && tap(cx, cy).key == Key::none);
    capture(display, view(), "shield-other-input");
    CHECK(tap(706, 533).tool == Tool::input && !view().tvScreen->playing);
    CHECK(tap(862, 533).tool == Tool::loss && view().status == "Input unknown");
    CHECK(tap(cx + 112, cy + 94).key == Key::none);
    CHECK(tap(862, 533).tool == Tool::loss && view().tvScreen->clip == 2);
    CHECK(tap(862, 587).tool == Tool::link && !view().connected);
    CHECK(tap(cx, cy + 178).key == Key::none && tap(cx, cy).key == Key::none);
    CHECK(tap(862, 587).tool == Tool::link && !view().tvScreen->playing);
    CHECK(tap(cx - 112, cy + 94).key == Key::previous && view().tvScreen->clip == 1);
    CHECK(tap(cx - 112, cy - 94).key == Key::back && !view().tvScreen->opened);
    CHECK(tap(706, 587).tool == Tool::standby && !view().face.controls.navigation);
    CHECK(tap(cx + 112, cy - 94).key == Key::none);
    tap(706, 587);
    CHECK(tap(cx - 112, cy).key == Key::navLeft && tap(cx, cy - 94).key == Key::navUp);
    CHECK(tap(cx + 112, cy - 94).key == Key::home && view().tvScreen->focus == 0);

    ShieldRemote paired(false);
    auto press = [&](Key key) { return paired.press(key, Tool::none, now); };
    CHECK(press(Key::play).empty());
    paired.feed("{\"revision\":4,\"is_on\":true,\"model\":\"Example\",\"app_id\":\"example.video\"}\n", now);
    auto preview = paired.snapshot(now);
    CHECK(preview.face.source == "SHIELD PREVIEW" && !preview.face.controls.volume);
    capture(display, preview, "shield-preview");
    paired.presented(preview);
    CHECK(press(Key::mute).empty() && press(Key::power).empty());
    CHECK(press(Key::play) == "4 toggle\n" && press(Key::next).empty());
    paired.feed("{\"revision\":5,\"is_on\":true,\"result\":\"Screen changed\",\"live\":true}\n", now);
    CHECK(paired.snapshot(now).status == "Screen changed" && press(Key::play).empty());
    CHECK(press(Key::select).empty()); // The new report has not reached the display.
    paired.presented(paired.snapshot(now));
    CHECK(press(Key::select) == "5 select\n");
    paired.feed("{\"revision\":5,\"is_on\":true,\"result\":\"Key submitted\",\"live\":true}\n", now);
    CHECK(paired.snapshot(now).face.source == "SHIELD LIVE");
    now += 3000;
    CHECK(press(Key::home).empty() && paired.snapshot(now).status == "Feed expired");
    paired.feed("{\"revision\":6,\"is_on\":false}\n", now);
    CHECK(press(Key::select).empty() && paired.snapshot(now).status == "Standby");
    paired.feed("{\"revision\":7,\"is_on\":null}\n", now);
    CHECK(press(Key::navRight).empty() && paired.snapshot(now).status == "Power unknown");
    paired.feed("{\"revision\":8,\"is_on\":true}\n", now);
    CHECK(paired.snapshot(now).status == "Ready");
    paired.finish();
    CHECK(paired.snapshot(now).status == "Disconnected");

    ShieldRemote changed(false);
    auto present = [&] {
        const auto frame = changed.snapshot(now);
        display.render(frame);
        changed.presented(frame);
    };
    changed.feed("{\"revision\":4,\"is_on\":true,\"app_id\":\"first\"}\n", now);
    present();
    changed.feed("{\"revision\":5,\"is_on\":true,\"app_id\":\"second\"}\n", ++now);
    CHECK(changed.snapshot(now).face.controls.playback);
    const auto stale = display.tap(cx, cy + 178);
    CHECK(stale.key == Key::play && changed.press(stale.key, stale.tool, ++now).empty());
    present();
    const auto fresh = display.tap(cx, cy + 178);
    CHECK(changed.press(fresh.key, fresh.tool, ++now) == "5 toggle\n");
}

void shieldInputChecks(Display& display) {
    ShieldRemote remote(false, "Media Player");
    DenonMonitor receiver;
    denon::Zone zone{denon::Power::on, "Media Player", -45.0, false, "Stereo"};
    auto read = [&](Millis start, Millis end) {
        receiver.record({zone, {}}, start, end, false);
        CHECK(!receiver.detailRequest());
        return remote.updateInput(receiver, end);
    };
    auto tap = [&](Millis now) {
        remote.presented(remote.snapshot(now));
        CHECK(remote.press(Key::play, Tool::none, now).empty());
        return remote.checkingInput();
    };
    remote.feed("{\"revision\":1,\"is_on\":true,\"app_id\":\"example.video\"}\n", 0);
    CHECK(!tap(1)); // No receiver reading yet.
    CHECK(read(2, 10).empty() && tap(20));
    CHECK(read(15, 30).empty()); // A read started before the tap.
    CHECK(remote.press(Key::next, Tool::none, 40).empty());
    CHECK(read(50, 60) == "1 toggle\n" && remote.updateInput(receiver, 70).empty());
    remote.feed("{\"revision\":1,\"is_on\":true,\"app_id\":\"example.video\",\"result\":\"Preview only\"}\n",
                80);
    capture(display, remote.snapshot(80), "shield-linked");

    CHECK(tap(90));
    zone.input = "Media Player 2";
    CHECK(read(100, 110).empty() && !tap(120));
    CHECK(remote.snapshot(120).status == "Other input");
    zone.input = "Media Player";
    CHECK(read(130, 140).empty() && tap(150)); // No replay when the input returns.
    remote.feed("{\"revision\":2,\"is_on\":true,\"app_id\":\"other.app\"}\n", 160);
    CHECK(read(155, 170).empty() && !remote.checkingInput());
    CHECK(tap(180) && read(190, 1180).empty());
    CHECK(!remote.checkingInput() && remote.snapshot(1180).status == "Tap cancelled");
    CHECK(tap(1200));
    receiver.failed("Disconnected", 1210);
    CHECK(remote.updateInput(receiver, 1210).empty() && !tap(1220));
    zone.power = denon::Power::standby; // Retained input name cannot enable controls.
    CHECK(read(1230, 1240).empty() && !tap(1250));
    CHECK(remote.snapshot(1250).status == "Denon standby");
}

void tvViewChecks(Display& display) {
    TvViewDemo demo;
    auto hdmi = demo.snapshot(0);
    CHECK(hdmi.face.readOnly() && hdmi.face.source == "MPLAY" && hdmi.face.mediaFormat == "LG   HDMI3");
    CHECK(hdmi.face.detail == "Signal  PCM  48 kHz" && hdmi.note == "Receiver");
    capture(display, hdmi, "tv-hdmi");
    CHECK(display.tap(cx, cy).key == Key::none && display.tap(cx, cy + 177).key == Key::none);
    auto disc = demo.snapshot(4000);
    CHECK(disc.face.source == "BD" && disc.face.mediaFormat == hdmi.face.mediaFormat);
    CHECK(disc.face.detail == "Signal  DTS-HD MA  48 kHz" && disc.face.video == hdmi.face.video);
    auto app = demo.snapshot(8000);
    CHECK(app.face.source == "TV Audio" && app.face.mediaFormat == "LG   Movies");
    CHECK(app.extraRows[1].value == "--" && app.extraRows[2].value == "app.movies" && app.face.video.empty());
    capture(display, app, "tv-app");
    auto standby = demo.snapshot(12000);
    CHECK(standby.extraRows[0].value == "Active Standby" && standby.extraRows[2].value == "--");
    auto lost = demo.snapshot(16000);
    CHECK(!lost.connected && lost.face.warning);
    CHECK(lost.status == "LG unavailable" && lost.extraRows[0].value == "--" && lost.face.volume == "-42.5");
    capture(display, lost, "tv-lost");
    auto noAvr = demo.snapshot(20000);
    CHECK(noAvr.face.audio == "AVR unavailable" && !noAvr.face.warning);
    CHECK(noAvr.face.volume == "--" && noAvr.rows[0].value == "Unknown" &&
          noAvr.extraRows[1].value == "HDMI3");
    capture(display, noAvr, "tv-no-avr");
    CHECK(demo.snapshot(24000).face.source == "MPLAY");

    DenonMonitor avr;
    TvView tv;
    tv.feed("{\"input_id\":\"HD", 10);
    CHECK(tv.snapshot(avr, 10).status == "Waiting for LG");
    tv.feed("MI1\"}\n{\"app_id\":\"hdmi.app\",\"input_id\":null}\n", 20);
    CHECK(tv.snapshot(avr, 20).extraRows[1].value == "--"); // Never guess a port from an app ID.
    tv.feed("{\"power\":\"Active\",\"input_id\":\"HDMI2\"}\n", 1000);
    avr.record({{denon::Power::on, "BD", -45.0, false, "Direct"}, {}}, 4000, 4000);
    CHECK(tv.snapshot(avr, 4999).extraRows[1].value == "HDMI2");
    auto expired = tv.snapshot(avr, 5000);
    CHECK(expired.status == "LG reading expired" && expired.extraRows[0].value == "--");
    CHECK(expired.face.source == "BD" && expired.face.volume == "-45.0");
    tv.feed("{\"app_title\":\"Movies\"}\n", 5200);
    CHECK(tv.snapshot(avr, 5200).face.mediaFormat == "LG   Movies");
    tv.finish();
    CHECK(tv.snapshot(avr, 5201).status == "LG reader stopped" &&
          tv.snapshot(avr, 5201).note == "TV power unknown");
}

void roomViewChecks(Display& display) {
    RoomViewDemo demo;
    CHECK(demo.snapshot(0).face.progress == -1);
    auto playing = demo.snapshot(1000);
    CHECK(playing.face.readOnly() && playing.face.volume == "-42.5" && playing.face.progress == 43);
    CHECK(playing.face.detail == "Signal  PCM  48 kHz" && playing.extraRows[2].value == "avc1, mp4a");
    CHECK(playing.face.video == "In 2160p  /  Out 2160p" && playing.note == "Mountain crossing");
    CHECK(playing.face.mediaFormat == "Cast  avc1, mp4a");
    capture(display, playing, "room-playing");
    CHECK(display.tap(cx, cy).key == Key::none && display.tap(cx, cy + 177).key == Key::none);
    const auto paused = demo.snapshot(4000);
    CHECK(paused.face.time == demo.snapshot(6500).face.time && !paused.face.playing);
    const auto disc = demo.snapshot(8000);
    CHECK(disc.face.source == "BD" && disc.face.progress == -1 && disc.face.time.empty());
    CHECK(disc.face.detail == "Signal  DTS-HD MA  48 kHz" && disc.note != playing.note);
    CHECK(disc.face.mediaFormat.empty());
    capture(display, disc, "room-disc");
    const auto movie = demo.snapshot(9000);
    CHECK(movie.status == "Disc  /  Playing" && movie.face.progress == 40 && movie.face.time == "-65:59");
    CHECK(movie.face.mediaFormat.empty() && movie.extraRows[1].value == "44:01");
    capture(display, movie, "disc-room");
    CHECK(demo.snapshot(12000).status == "Waiting for Cast");
    CHECK(demo.snapshot(13000).face.progress > 0);
    const auto live = demo.snapshot(16000);
    CHECK(live.face.progress == -1 && live.face.audio == "Playing  /  Live");
    CHECK(live.face.mediaFormat == "Cast  video/webm");
    capture(display, live, "room-live");
    const auto lost = demo.snapshot(20000);
    CHECK(lost.connected && lost.face.volume == "-42.5" && lost.status == "Cast unavailable");
    CHECK(lost.face.warning && lost.face.mediaFormat.empty());
    capture(display, lost, "room-lost");

    DenonMonitor avr;
    PlayerView cast;
    denon::Zone zone{denon::Power::on, "Media Player", -47.0, false, "Stereo"};
    const Json track = {{"title", "Private title"},
                        {"state", "PLAYING"},
                        {"position_ms", 2000},
                        {"duration_ms", 10000},
                        {"rate", 1}};
    Json sample = {{"playback", track}, {"volume_level", 0.99}, {"muted", true}};
    auto report = [&](Millis when) { cast.feed(sample.dump() + "\n", when); };
    auto view = [&](Millis when) { return roomDashboard(avr, cast, "Media Player", when); };
    report(10);
    avr.record({zone, {}}, 20, 30);
    CHECK(view(30).face.progress == -1);
    report(40);
    CHECK(view(40).face.progress == 20 && view(40).face.volume == "-47.0" && !view(40).face.muted);
    CHECK(roomDashboard(avr, cast, "MPLAY", 40).face.progress == -1);
    zone.volumeDb = -48;
    zone.listeningMode = "Direct";
    avr.record({zone, {}}, 50, 60);
    CHECK(view(60).face.progress == 20 && view(60).face.volume == "-48.0");
    zone.input = "BD";
    avr.record({zone, {}}, 70, 80);
    report(90);
    CHECK(view(90).face.progress == -1 && view(90).note != "Private title");
    zone.input = "Media Player";
    avr.record({zone, {}}, 100, 110);
    CHECK(view(110).face.progress == -1);
    sample["read_ms"] = 30;
    report(115);
    CHECK(view(115).status == "Waiting for Cast");
    sample["read_ms"] = 2;
    sample["active_input"] = false;
    report(120);
    CHECK(view(120).status == "Cast HDMI inactive" && view(120).face.progress == -1);
    sample["active_input"] = true;
    sample["hdmi_standby"] = true;
    report(130);
    CHECK(view(130).face.progress == -1);
    sample["hdmi_standby"] = false;
    report(140);
    CHECK(view(140).face.progress == 20);
    avr.record({zone, {}}, 4000, 4020);
    CHECK(view(6140).status == "Reading expired" && view(6140).face.volume == "-48.0");
    report(9900);
    CHECK(!view(10000).connected && view(10000).face.progress == -1);
    avr.record({zone, {}}, 10010, 10020);
    CHECK(view(10020).status == "Waiting for Cast");
    report(10030);
    CHECK(view(10030).face.progress == 20);
    zone.power = denon::Power::standby;
    avr.record({zone, {}}, 10040, 10045);
    CHECK(view(10045).face.audio == "Standby" && view(10045).face.progress == -1);
    avr.failed("Offline", 10050);
    CHECK(view(10050).face.volume == "--" && view(10050).note != "Private title");
}

void observerPreferences(Display& display) {
    // A connection-only file and a display-only preview are both valid inputs.
    const auto defaults = displayOptions(Json::object());
    CHECK(defaults.volumeRing && defaults.showAudio && defaults.showVideo && !defaults.elapsed);
    const auto preview = Json::parse(std::ifstream("display.example.json"));
    const auto settings = displayOptions(preview);
    CHECK(settings.showAudio && !settings.showVideo && settings.elapsed && !settings.volumeRing);
    bool rejected = false;
    try {
        displayOptions({{"display", {{"elapsed_time", 1}}}});
    } catch (const std::runtime_error& e) {
        rejected = std::string(e.what()).find("display.elapsed_time") != std::string::npos;
    }
    CHECK(rejected);

    RoomViewDemo demo;
    demo.snapshot(0, settings);
    auto film = demo.snapshot(1000, settings);
    CHECK(film.face.progress == 43 && film.face.time == "1:09" && film.face.audio == "Playing");
    CHECK(film.face.detail == "Signal  PCM  48 kHz" && !film.face.settings.volumeRing);
    CHECK(film.face.mediaFormat.empty() && film.extraRows[2].value == "avc1, mp4a");
    CHECK(film.face.video == "In 2160p  /  Out 2160p" && film.note == "Mountain crossing");
    capture(display, film, "room-elapsed");

    // Hiding HDMI should have exactly the same visual effect as omitting its line.
    auto pixels = [&] {
        const auto* data = display.render(film);
        return std::vector<uint32_t>(data, data + width * height);
    };
    const auto hidden = pixels();
    film.face.settings.showVideo = true;
    CHECK(pixels() != hidden);
    film.face.video.clear();
    CHECK(pixels() == hidden);

    const auto other = displayOptions({{"display", {{"show_audio", false}}}});
    const auto paused = demo.snapshot(4000, other);
    CHECK(paused.face.time == "-1:28" && paused.face.audio == "Paused" && paused.face.detail.empty());
    CHECK(paused.face.mediaFormat == "Cast  avc1, mp4a" && paused.face.settings.volumeRing);
    CHECK(demo.snapshot(8000, settings).face.time.empty());
    const auto movie = demo.snapshot(9000, settings);
    CHECK(movie.face.time == "44:01" && movie.extraRows[3].value == "65:59");
    CHECK(demo.snapshot(16000, settings).face.time.empty());
    const auto live = demo.snapshot(17000, settings);
    CHECK(live.face.time.empty() && live.face.audio == "Playing  /  Live");
    const auto lost = demo.snapshot(20000, other);
    CHECK(lost.face.warning && lost.status == "Cast unavailable" && lost.face.detail.empty());
    CHECK(denonUnavailable("Reading expired", settings).face.warning);
}

void heosPlayback(Display& display) {
    PlayerView player(PlayerKind::heos);
    auto read = [&](Millis now) {
        std::string line;
        CHECK(std::getline(std::cin, line));
        player.feed(line + "\n", now);
        return player.snapshot(now);
    };
    DenonMonitor avr;
    denon::Zone zone{denon::Power::on, "HEOS", -42.5, false, "Stereo"};
    auto room = [&](Millis when) { return roomDashboard(avr, player, "HEOS", when); };
    avr.record({zone, {}}, 0, 0);
    avr.record({zone, denon::Signal{"PCM", "48 kHz", "", ""}}, 10, 20);
    const auto playing = read(100);
    CHECK(playing.face.observer == "HEOS DEMO" && playing.face.readOnly());
    CHECK(playing.face.detail == "Evening Walk" && playing.face.audio == "Sample Artist");
    CHECK(playing.face.progress == 40 && playing.face.time == "-2:21");
    CHECK(playing.extraRows[1].value == "1024" && playing.rows[1].value == "1:34");
    capture(display, playing, "heos-playing");
    CHECK(display.tap(cx, cy).key == Key::none);
    const auto combined = room(100);
    CHECK(combined.status == "HEOS  /  Playing" && combined.face.volume == "-42.5");
    CHECK(combined.face.detail == "Signal  PCM  48 kHz" && combined.face.mediaFormat.empty());
    CHECK(combined.face.progress == 40 && combined.note == "Evening Walk");
    capture(display, combined, "heos-room");

    const auto paused = read(4100);
    CHECK(!paused.face.playing && paused.face.time == "-2:19");
    const auto elapsed = displayOptions({{"display", {{"elapsed_time", true}}}});
    CHECK(player.snapshot(4800, elapsed).face.time == "1:36");
    zone.input = "BD";
    avr.record({zone, {}}, 4900, 5000);
    CHECK(room(5010).status == "Receiver only" && room(5010).face.progress == -1);
    zone.input = "HEOS";
    avr.record({zone, {}}, 5500, 5600);
    CHECK(room(5700).status == "Waiting for HEOS");
    const auto station = read(8100);
    CHECK(station.face.detail == "Community Radio" && station.face.time.empty());
    CHECK(station.face.progress == -1 && station.rows[2].value == "--");
    CHECK(room(8110).note == "Community Radio");
    capture(display, station, "heos-station");
    CHECK(read(12100).status == "Stopped" && player.snapshot(12100).face.detail.empty());
    CHECK(read(16100).status == "HEOS unavailable");
    player.feed("{\"playback\":{\"state\":\"PLAYING\",\"position_ms\":62000},\"read_ms\":500}\n", 17000);
    CHECK(player.snapshot(17001).face.notice == "1:02");
    CHECK(player.snapshot(22500).status == "Reading expired");
    player.finish();
    CHECK(player.snapshot(22600).status == "Reader stopped");
}

void splitPlaybackReports() {
    PlayerView disc(PlayerKind::disc);
    DenonMonitor avr;
    denon::Zone bd{denon::Power::on, "BD", -45.0, false, "Direct"};
    const std::string start = "{\"read_ms\":10,";
    const std::string end =
        "\"playback\":{\"state\":\"PAUSED\",\"position_ms\":7500,\"duration_ms\":10000}}\n";
    auto room = [&](Millis now) { return roomDashboard(avr, disc, "BD", now); };
    disc.feed(start, 100);
    avr.record({bd, {}}, 190, 200, false);
    auto delayed = disc;
    disc.feed(end, 300);
    CHECK(room(300).status == "Waiting for Disc" && room(300).face.progress == -1);

    avr.record({bd, {}}, 6990, 7000, false);
    disc = delayed;
    disc.feed(end, 7100);
    CHECK(room(7100).status == "Reading expired" && room(7100).face.progress == -1);
    disc.feed("{\"read_ms\":null," + end, 7200);
    CHECK(room(7200).status == "Disc unavailable" && room(7200).face.progress == -1);
    disc.feed(start, 7300);
    avr.record({bd, {}}, 13190, 13200, false);
    disc.feed(end + start + end, 13300);
    CHECK(room(13300).face.progress == 75); // Second line starts in this read.
}

void discPlayback(Display& display) {
    PlayerView disc(PlayerKind::disc);
    auto read = [&](Millis now) {
        std::string line;
        CHECK(std::getline(std::cin, line));
        disc.feed(line + "\n", now);
        return disc.snapshot(now);
    };
    DenonMonitor avr;
    denon::Zone zone{denon::Power::on, "BD", -45.0, false, "Direct"};
    auto room = [&](Millis when) { return roomDashboard(avr, disc, "BD", when); };
    avr.record({zone, {}}, 0, 0);
    avr.record({zone, denon::Signal{"DTS-HD MA", "48 kHz", "2160p", "2160p"}}, 10, 20);
    auto playing = read(100);
    CHECK(playing.face.readOnly() && playing.face.observer == "DISC DEMO" && playing.face.playing);
    CHECK(playing.face.progress == 40 && playing.face.time == "-66:00");
    CHECK(playing.rows[1].value == "44:00" && playing.rows[2].value == "110:00");
    CHECK(disc.snapshot(3100).face.time == "-66:00"); // No reported speed.
    const auto elapsed = displayOptions({{"display", {{"elapsed_time", true}}}});
    CHECK(disc.snapshot(3100, elapsed).face.time == "44:00");
    capture(display, playing, "disc-playing");
    CHECK(display.tap(cx, cy).key == Key::none);
    const auto combined = room(100);
    CHECK(combined.status == "Disc  /  Playing" && combined.face.volume == "-45.0");
    CHECK(combined.face.detail == "Signal  DTS-HD MA  48 kHz" && combined.face.mediaFormat.empty());
    CHECK(combined.extraRows[1].value == "44:00" && combined.face.time == "-66:00");
    const auto paused = read(4100);
    CHECK(!paused.face.playing && paused.face.time == "-65:56");
    zone.input = "MPLAY";
    avr.record({zone, {}}, 4200, 4250);
    CHECK(room(4300).face.progress == -1 && room(4300).status == "Receiver only");
    zone.input = "BD";
    avr.record({zone, {}}, 7200, 7250);
    CHECK(room(7300).status == "Waiting for Disc");
    const auto limited = read(8100);
    CHECK(limited.face.notice == "45:50" && limited.face.progress == -1 && limited.face.time.empty());
    CHECK(limited.rows[2].value == "--" && limited.rows[3].value == "--");
    CHECK(room(8100).face.audio == "Playing  /  45:50" && room(8100).face.time.empty());
    capture(display, limited, "disc-elapsed");
    const auto stopped = read(12100);
    CHECK(stopped.status == "Stopped" && stopped.face.notice.empty() && stopped.rows[1].value == "--");
    CHECK(read(16100).status == "Standby");
    CHECK(!read(20100).connected);

    // A reply covering a route change must wait for the next observation.
    avr.record({zone, {}}, 23000, 23500);
    const auto first = read(24100);
    CHECK(first.face.observer == "DISC DIRECT" && first.face.progress == 0);
    CHECK(room(24100).status == "Waiting for Disc");
    CHECK(read(26100).face.progress == 1 && room(26100).status == "Disc  /  Paused");
    const auto lost = read(28100);
    CHECK(lost.face.warning && lost.status == "Disc unavailable" && lost.rows[1].value == "--");
    CHECK(room(28100).face.volume == "-45.0" && room(28100).face.progress == -1);
    disc.feed("{\"read_ms\":6001,\"playback\":{\"state\":\"PLAYING\"}}\n", 30000);
    CHECK(disc.snapshot(30000).status == "Reading expired");
}

void castPlayback(Display& display) {
    PlayerView view;
    CHECK(!view.snapshot(0).connected);
    auto read = [&](Millis now) {
        std::string line;
        CHECK(std::getline(std::cin, line));
        view.feed(line + "\n", now);
        return view.snapshot(now);
    };
    auto film = read(0);
    CHECK(film.face.readOnly() && film.face.observer == "CAST DEMO" && film.status == "Playing");
    CHECK(film.face.progress == 42 && film.face.time == "-1:32");
    CHECK(film.face.audio == "video/mp4" && film.face.video == "avc1, mp4a");
    CHECK(film.rows[3].value == "40%" && film.face.volume == "--");
    CHECK(view.snapshot(2000).face.time == "-1:30");
    const auto minimal = displayOptions({{"display", {{"elapsed_time", true}, {"show_video", false}}}});
    const auto lean = view.snapshot(2000, minimal);
    CHECK(lean.face.time == "1:10" && lean.face.detail == film.face.detail);
    CHECK(lean.face.audio.empty() && lean.face.video.empty() && lean.extraRows[2].value == "avc1, mp4a");
    capture(display, film, "cast-playing");
    CHECK(display.tap(cx, cy).key == Key::none && display.tap(cx, cy + 177).key == Key::none);
    auto paused = read(4000);
    CHECK(paused.status == "Paused" && paused.face.time == view.snapshot(7100).face.time);
    capture(display, paused, "cast-paused");
    auto seek = read(8000);
    CHECK(seek.face.progress == 64 && view.snapshot(10000).face.time == "-0:54");
    auto live = read(12000);
    CHECK(live.face.notice == "Live" && live.face.progress == -1 && live.face.time.empty());
    CHECK(live.face.detail == "Harbor camera" && live.face.video.empty());
    capture(display, live, "cast-live");
    auto idle = read(16000);
    CHECK(idle.connected && idle.status == "No media report" && idle.face.detail.empty());
    CHECK(idle.rows[1].value == "No" && idle.rows[2].value == "No");
    auto lost = read(20000);
    CHECK(!lost.connected && lost.face.warning && lost.rows[3].value == "--");
    capture(display, lost, "cast-lost");
    for (Millis t : {24000, 26000, 28000})
        CHECK(!read(t).connected);

    // The split line becomes visible on completion but ages from its first byte.
    view.feed("{\"playback\":{\"state\":\"BUFFERING\",", 30000);
    CHECK(!view.snapshot(31000).connected);
    view.feed("\"position_ms\":6000,\"duration_ms\":12000,\"rate\":1}}\n", 32000);
    CHECK(view.snapshot(35999).face.progress == 50);
    auto stale = view.snapshot(36000);
    CHECK(!stale.connected && stale.face.progress == -1 && stale.status == "Reading expired");
    view.feed("{\"unavailable\":true}\n{\"cast_app_id\":\"new\",\"muted\":true,\"volume_level\":0.2}\n",
              39000);
    CHECK(view.snapshot(39000).rows[3].value == "20%" && view.snapshot(39000).extraRows[3].value == "Yes");
    CHECK(view.snapshot(39000).connected && view.snapshot(39000).rows[0].value == "new");
    view.feed("{\"playback\":{\"state\":\"PLAYING\",\"content_type\":\"audio/aac\",\"codecs\":\"mp4a\"}}\n",
              39001);
    CHECK(view.snapshot(39001, minimal).face.audio == "audio/aac");
    const auto quiet = displayOptions({{"display", {{"show_audio", false}}}});
    CHECK(view.snapshot(39001, quiet).face.video.empty() && view.snapshot(39001, quiet).face.audio.empty());
    view.finish();
    CHECK(!view.snapshot(39001).connected && view.snapshot(39001).status == "Reader stopped");
}
} // namespace

void checkPlayers(Display& display) {
    sharedPlayerChecks();
    splitPlaybackReports();
    shieldChecks(display);
    shieldInputChecks(display);
    tvViewChecks(display);
    roomViewChecks(display);
    roomWatchChecks();
    observerPreferences(display);
}

bool runPlayerSamples(std::string_view option) {
    if (option != "--heos-samples" && option != "--disc-samples" && option != "--cast-samples")
        return false;
    Display display;
    if (option == "--heos-samples")
        heosPlayback(display);
    else if (option == "--disc-samples")
        discPlayback(display);
    else
        castPlayback(display);
    return true;
}
} // namespace desktop_tests
