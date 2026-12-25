#include "display.h"
#include "paint.h"
#include "observe.h"
#include "room.h"
#include "denon_view.h"
#include "denon_demo.h"
#include <fstream>
#include <iostream>
#include <stdexcept>
#include <nlohmann/json.hpp>

namespace {
using namespace sim;
using namespace puck;
int checks = 0;
#define CHECK(expr) do { ++checks; if (!(expr)) throw std::runtime_error(#expr); } while (false)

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
    view.record({zone, pcm}, 4400, 6200);

    zone.input = "MPLAY";
    view.record({zone, {}}, 6400, 6500);
    CHECK(view.snapshot(6500).face.detail.empty() && view.detailRequest() && view.detailRequest()->input == "MPLAY");
    view.failed("Denon unreachable", 6600);
    CHECK(!view.snapshot(6600).connected && !view.due(11599) && view.due(11600));
    CHECK(!view.detailRequest());
    zone.power = denon::Power::standby;
    view.record({zone, {}}, 11600, 11700);
    CHECK(view.snapshot(11700).face.audio == "Standby" && !view.detailRequest());
    CHECK(!view.snapshot(17600).connected);
}

void targets(Json example) {
    const auto cfg = parseConfig(example);
    const char* routes[] = {"", "Blu-ray", "Media Player", "CBL/SAT", "Bluetooth"};
    auto legacy = example;
    legacy["version"] = 1;
    legacy.erase("scene_worker");
    legacy["demo"].erase("targets");
    legacy["demo"]["inputs"] = {{"disc","Blu-ray"},{"shield","Media Player"},{"roku","CBL/SAT"},{"phone","Bluetooth"}};
    auto previous = parseConfig(legacy);
    CHECK(previous.timing.maxAttempts == 3 && previous.timing.timeout == 4000);
    for (size_t i = 0; i < cfg.targets.size(); ++i) {
        const auto scene = static_cast<Scene>(i);
        const auto& t = cfg.forScene(scene);
        const auto& old = previous.forScene(scene);
        CHECK(t.playback == scene && t.playback == old.playback);
        CHECK(t.equipment.input == routes[i] && t.equipment.input == old.equipment.input);
        CHECK(t.equipment.sound == (i != 0) && t.equipment.sound == old.equipment.sound);
        CHECK(t.equipment.receiver == old.equipment.receiver && t.equipment.tv == old.equipment.tv);
        Config initial = cfg;
        initial.initial = scene;
        Room room(initial);
        CHECK(av::plan(t.equipment,room.seen(),0,cfg.timing).phase == av::Phase::ready);
    }
    auto& phone = example["demo"]["targets"]["phone"];
    phone["tv"] = "leave";
    phone["playback"] = "roku";
    Room custom(parseConfig(example));
    custom.press(Key::phone,10);
    custom.update(135);
    CHECK(custom.seen().tv.at(135) == av::Power::on);
    CHECK(custom.snapshot(135).rows[2].value == "Roku");
    CHECK(custom.snapshot(135).face.time == "-43:00");
    CHECK(custom.snapshot(135).face.source == "Roku" && custom.snapshot(135).face.controls.playback);
    for (const auto* bad : {"", "   ", "BD\rPWON", "X\n"}) {
        phone["input"] = bad;
        bool rejected = false;
        try { parseConfig(example); } catch (const std::runtime_error& e) {
            rejected = std::string(e.what()).find("demo.targets.phone.input") != std::string::npos;
        }
        CHECK(rejected);
    }
}

void scenePairs(Config cfg) {
    const Key keys[] = {Key::off, Key::disc, Key::shield, Key::roku, Key::phone};
    for (size_t i = 0; i < cfg.targets.size(); ++i) {
        cfg.initial = static_cast<Scene>(i);
        for (size_t j = 0; j < cfg.targets.size(); ++j) {
            Room room(cfg);
            room.press(keys[j],1);
            for (Millis t = 126; t <= 6001; t += 125) room.update(t);
            if (i && j) { // No power cycling between active sources.
                CHECK(room.seen().subA.since() == 0 && room.seen().subB.since() == 0);
                CHECK(room.seen().receiver.since() == 0);
            }
            CHECK(av::plan(cfg.targets[j].equipment,room.seen(),6001,cfg.timing).phase == av::Phase::ready);
            CHECK(room.snapshot(6001).status == (j == 0 ? "Room off" : "Playing"));
        }
    }
}

void scenes(Config cfg) {
    using P = av::Power;
    cfg.initial = Scene::off;
    cfg.timing.timeout = 1000; // Shorter than Plug B's two-second response.
    Room room(cfg);
    CHECK(room.menuOpen());
    room.press(Key::disc,100);
    CHECK(room.seen().receiver.at(100) == P::off);
    CHECK(!room.snapshot(100).face.controls.volume && room.snapshot(100).face.volume == "--");
    room.turn(1,101);
    room.press(Key::mute,102);
    room.update(225);
    CHECK(room.seen().receiver.at(225) == P::on && room.seen().tv.at(225) == P::off);
    CHECK(room.snapshot(225).face.volume == "-32.0" && !room.snapshot(225).face.muted);
    room.update(350);
    room.update(475);
    CHECK(room.seen().input.at(475) == "Blu-ray");
    CHECK(room.snapshot(475).face.controls.playback);
    room.update(3224);
    CHECK(room.snapshot(3224).status == "Subs on in 1 s");
    room.update(3225);
    CHECK(room.seen().subA.at(3225) == P::off);
    room.update(3350);
    CHECK(room.seen().subA.at(3350) == P::on && room.seen().subB.at(3350) == P::off);
    room.update(3475);
    CHECK(room.seen().subB.at(3475) == P::on);
    room.press(Key::phone,3500);
    room.update(3625);
    room.update(3750);
    CHECK(room.seen().tv.at(3750) == P::off && room.seen().input.at(3750) == "Bluetooth");
    CHECK(room.seen().subA.since() == 3350 && room.seen().subB.since() == 3475);

    room.cyclePlug(3800); // Slow B
    room.press(Key::off,4000);
    room.update(4125);
    CHECK(room.seen().subA.at(4125) == P::off && room.seen().subB.at(4125) == P::on);
    room.update(5125); // Retry while the original response is still on the way.
    room.update(6125);
    CHECK(room.snapshot(6125).status == "Denon off in 3 s");
    CHECK(room.snapshot(6125).face.notice == "Denon off" && room.snapshot(6125).face.detail == "in 3 s");
    room.press(Key::shield,9025);
    for (Millis t = 9150; t <= 11775; t += 125) room.update(t);
    CHECK(room.seen().receiver.at(11775) == P::on && room.seen().receiver.since() == 225);
    CHECK(room.seen().input.at(11775) == "Media Player");
    CHECK(room.seen().subA.at(11775) == P::on && room.seen().subB.at(11775) == P::on);
    room.press(Key::off,12000);
    room.update(12125);
    room.press(Key::shield,12250); // Cancel the pending slow B command.
    room.update(12375);
    room.update(14500);
    CHECK(room.seen().subB.at(14500) == P::on);
    room.press(Key::off,15000);
    room.update(15125);
    room.update(17125);
    room.update(20125);
    CHECK(room.seen().receiver.at(20125) == P::on);
    room.update(20250);
    CHECK(room.seen().receiver.at(20250) == P::off && room.seen().tv.at(20250) == P::on);
    room.update(20375);
    CHECK(room.seen().tv.at(20375) == P::off && room.menuOpen());
    CHECK(room.snapshot(20375).status == "Room off" && room.snapshot(20375).face.notice.empty());
    room.update(14420375);
    CHECK(room.screen() == Screen::asleep);
}

Dashboard sceneFaults(const Config& cfg) {
    using P = av::Power;
    CHECK(toolAt(710,580) == Tool::plugTest && toolAt(830,580) == Tool::retry);
    CHECK(toolAt(710,580,true) == Tool::link && toolAt(830,580,true) == Tool::standby);
    Room room(cfg);
    room.cyclePlug(1);
    room.cyclePlug(2);
    room.press(Key::off,100);
    room.update(225);
    CHECK(room.snapshot(225).rows[3].value == "Off  /  ?");
    room.update(4225);
    CHECK(!room.snapshot(4225).retry && room.snapshot(4225).note == "Attempt 2 of 3   /   No reading");
    room.update(8225);
    room.update(12225);
    const auto held = room.snapshot(12225);
    CHECK(held.retry && held.status == "Plug B timed out");
    CHECK(held.face.menu && held.face.warning && held.face.notice == "Plug B" && held.face.detail == "Timed out");
    CHECK(hit(233,233,held.face) == Key::none && hit(330,130,held.face) == Key::shield);
    CHECK(room.seen().receiver.at(12225) == P::on && room.seen().tv.at(12225) == P::on);

    room.cyclePlug(12300); // Stuck on. Recovery alone does not restart a failed scene.
    CHECK(room.snapshot(12300).retry);
    room.retry(12400);
    room.update(12525);
    room.cyclePlug(12600); // Normal again. The retry should finish shutdown unaided.
    room.update(16400);
    room.update(16525);
    CHECK(room.snapshot(16525).status == "Denon off in 3 s");
    room.update(19525);
    room.update(19650);
    room.update(19775);
    CHECK(room.snapshot(19775).status == "Room off");
    return held;
}

void playbackClock(Config config) {
    config.initial = Scene::off;
    for (bool ticks : {false,true}) {
        Room player(config);
        player.press(Key::phone,0);
        player.update(125);
        player.update(250); // Bluetooth confirmed, playback starts here.
        if (ticks) player.update(500);
        player.press(Key::play,1250);
        CHECK(player.snapshot(1250).face.time == "-3:55");
        if (ticks) player.update(10000);
        CHECK(player.snapshot(10999).face.time.empty() == !ticks);
        player.update(11000); // Refresh the receiver after the long pause.
        player.press(Key::play,11000);
        CHECK(player.snapshot(11000).face.time == "-3:55");
        if (ticks) player.update(12500);
        player.press(Key::next,13000);
        player.update(13000);
        CHECK(player.snapshot(13000).face.time == "-3:56");
    }
}

void inputs(const Config& cfg) {
    CHECK(onRim(cx+250,cy) && !onRim(cx+220,cy));
    Drag drag;
    drag.begin(cx-250,cy+14);
    CHECK(drag.move(cx-250,cy-14) == 1);
    CHECK(drag.move(cx-250,cy+16) == -1);
    Room room(cfg);
    room.update(60000);
    room.turn(1,60001);
    CHECK(room.screen() == Screen::awake);
    CHECK(room.snapshot(60001).face.volume == "-31.5");
    room.turn(1000,60002);
    CHECK(room.snapshot(60002).face.volume == "0.0");
    room.turn(-1000,60003);
    CHECK(room.snapshot(60003).face.volume == "-80.0");
    room.press(Key::play,60004);
    CHECK(!room.snapshot(60004).face.playing);
    room.press(Key::mute,60005);
    CHECK(room.snapshot(60005).face.muted);
    room.press(Key::phone,60006);
    room.press(Key::next,60007);
    CHECK(room.snapshot(60007).face.time.empty());
    room.update(60131);
    room.update(60256);
    CHECK(room.snapshot(60256).face.detail == "Night Train");
    room.press(Key::next,60257);
    CHECK(room.snapshot(60257).face.detail == "Blue Hour");
    room.press(Key::previous,60258);
    CHECK(room.snapshot(60258).face.detail == "Night Train");
    room.update(60381);
    CHECK(room.snapshot(60381).note == "Up next   Blue Hour");
}

Dashboard observationChecks() {
    Json conf = {{"origin","https://ha.local:8123"},{"denon","media_player.denon"},
                 {"lg","media_player.tv"},{"player","media_player.shield"},
                 {"subwoofers",{"switch.sub1","switch.sub2"}}};
    auto ep = parseEndpoint(conf);
    CHECK(ep.server.tls && ep.server.port == 8123 && ep.server.host == "ha.local");
    for (const char* origin : {"http://ha.local","https://user@ha.local","https://ha.local/path",
                               "https://ha.local:99999","https://ha.local?query"}) {
        bool rejected = false;
        conf["origin"] = origin;
        try { parseEndpoint(conf); } catch (const std::runtime_error&) { rejected = true; }
        CHECK(rejected);
    }
    auto duplicate = conf;
    duplicate["origin"] = "https://ha.local:8123";
    duplicate["subwoofers"] = {"switch.sub1", "switch.sub1"};
    bool rejected = false;
    try { parseEndpoint(duplicate); } catch (const std::runtime_error&) { rejected = true; }
    CHECK(rejected);
    duplicate["subwoofers"] = Json::array();
    CHECK(parseEndpoint(duplicate).sources.size() == 3);
    std::vector<Json> replies;
    for (auto& src : ep.sources) replies.push_back({{"entity_id",src.entity.id},{"state","on"}});
    replies[0]["attributes"] = {{"source","Media Player"},{"volume_level",0.48},
                                 {"sound_mode_raw","Dolby Surround"}};
    replies[1]["attributes"] = {{"source","HDMI 2"}};
    replies[2]["attributes"] = {{"media_title",u8"23\u00b0 \u6771\u4eac \U0001f3ac  A long title with more words than fit"}};
    replies[4]["state"] = "off";

    // Complete reads in a different order than their roles appear in config.
    auto record = [&](size_t i, const Json& data, Millis t) {
        auto& item = ep.sources[i].entity;
        item.record(ha::decode(item.id,200,data.dump()), t, t);
    };
    for (size_t i : {2, 0, 3, 1}) record(i, replies[i], 100);
    CHECK(observed(ep,100).rows[3].value == "Unknown");
    record(4,replies[4],200);
    auto d = observed(ep,200);
    CHECK(d.face.readOnly() && d.connected && d.face.volume == "48" && d.face.units == "%");
    CHECK(d.face.audio == "Mode  Dolby Surround");
    CHECK(d.rows[1].value == "HDMI 2" && d.rows[3].value == "1 / 2 on");
    auto duplicateReply = ep;
    auto& subB = duplicateReply.sources[4].entity;
    subB.record(ha::decode(subB.id,200,replies[3].dump()),250,250);
    CHECK(observed(duplicateReply,250).rows[3].value == "Unknown");
    CHECK(subB.outcome() == ha::Outcome::stopEntity);

    // A delayed player refresh cannot extend the receiver's lifetime.
    record(2, replies[2], 4000);
    const auto aged = observed(ep,12100);
    CHECK(aged.face.volume == "--" && !aged.face.detail.empty());
    CHECK(aged.face.warning && aged.face.notice == "Denon unavailable");
    CHECK(aged.rows[3].value == "Unknown" && aged.rows[2].value == "on");
    replies[0]["state"] = "unavailable";
    replies[3]["state"] = "unknown";
    record(0,replies[0],12200);
    record(3,replies[3],12200);
    const auto unknown = observed(ep,12200);
    CHECK(unknown.face.volume == "--" && unknown.rows[0].value == "unavailable");
    CHECK(unknown.rows[3].value == "Unknown");
    return d;
}

void capture(Display& display, const Dashboard& d, const char* name) {
    auto pixels = display.render(d);
    CHECK((pixels[cy*width+cx] & 0xffffff) != 0);
    std::ofstream file(std::string(PUCK_CAPTURE_DIR)+"/"+name+".ppm",std::ios::binary);
    file << "P6\n" << width << ' ' << height << "\n255\n";
    for (int i=0; i<width*height; ++i) {
        for (int shift : {16,8,0}) file.put(static_cast<char>(pixels[i] >> shift));
    }
    CHECK(file.good());
}

Dashboard partialObserver(Display& display) {
    auto ep = parseEndpoint({{"origin","https://ha.local"},{"denon","media_player.receiver"},
                             {"lg","media_player.tv"},{"player","media_player.player"},
                             {"subwoofers",Json::array()}});
    ep.sources[0].entity.record(ha::decode("media_player.receiver",200,
        R"({"entity_id":"media_player.receiver","state":"on","attributes":{"source":"Media Player",
            "volume_level":0.48,"sound_mode":"Stereo"}})"),0,100);
    ep.sources[1].entity.record(ha::decode("media_player.tv",200,
        R"({"entity_id":"media_player.tv","state":"on","attributes":{"source":"HDMI 2"}})"),100,200);
    ep.sources[2].entity.record({ha::Outcome::retry,"Timed out"},200,3700);
    auto d = observed(ep,3700);
    CHECK(d.connected && d.face.volume == "48" && d.rows[2].value == "Unknown");
    CHECK(d.face.readOnly() && d.status == "Player unavailable");
    CHECK(d.face.notice == d.status && hit(233,233,d.face) == Key::none);
    CHECK(!ep.next(5099) && ep.next(5100) == 0);
    capture(display,d,"observer-partial");
    auto& player = ep.sources[2].entity;
    player.record({ha::Outcome::retry,"Timed out"},5700,5900);
    player.record({ha::Outcome::retry,"Timed out"},9900,10000);
    auto stopped = observed(ep,10000);
    CHECK(stopped.retry && toolAt(830,580) == Tool::retry);
    for (auto& src : ep.sources) src.entity.retry();
    CHECK(ep.next(10001) == 2 && !observed(ep,10001).retry);
    CHECK(ep.sources[0].entity.current(10001) && ep.sources[1].entity.current(10001));
    ep.sources[0].entity.record({ha::Outcome::stopSession,"HTTP 401"},10002,10003);
    CHECK(!ep.next(99999) && !observed(ep,10003).retry);
    return stopped;
}

void confirmedDisplay(Display& display, Config cfg) {
    Room room(cfg);
    const auto first = room.snapshot(0);
    CHECK(first.face.controls.playback && first.face.source == "Shield");
    room.press(Key::play,10);
    const auto paused = room.snapshot(100);
    CHECK(paused.status == "Paused" && paused.face.time == first.face.time);
    capture(display,paused,"paused");

    room.press(Key::roku,200);
    const auto pending = room.snapshot(300);
    CHECK(pending.face.source == "Media Player" && pending.face.audio == "Switching to Roku");
    CHECK(pending.face.detail == "Attempt 1 of 3" && pending.face.notice == "Waiting for Denon input");
    CHECK(pending.face.time.empty() && pending.face.progress == -1 && !pending.face.playing);
    CHECK(pending.rows[2].value == "Waiting" && pending.note.find("Chapter") == std::string::npos);
    CHECK(hit(233,55,pending.face) == Key::mute && hit(233,233,pending.face) == Key::scenes);
    CHECK(hit(233,410,pending.face) == Key::none && hit(410,233,pending.face) == Key::none);
    capture(display,pending,"source-pending");
    room.press(Key::next,310);
    room.press(Key::play,320);
    room.turn(1,330);
    room.press(Key::shield,340); // Cancel before the receiver replies.
    const auto restored = room.snapshot(341);
    CHECK(!restored.face.playing && restored.face.time == paused.face.time && restored.note == paused.note);
    CHECK(restored.face.volume == "-31.5" && restored.face.notice.empty());

    room.press(Key::roku,400);
    room.update(1150);
    const auto ready = room.snapshot(1150);
    CHECK(ready.face.controls.playback && ready.face.playing && ready.face.time == "-43:00");
    CHECK(ready.face.notice == "Setting Compression" && hit(233,410,ready.face) == Key::play);
    room.update(1275);
    room.update(1400);
    const auto stale = room.snapshot(6400);
    CHECK(stale.face.volume == "--" && stale.face.time.empty() && stale.face.detail.empty());
    CHECK(stale.face.warning && stale.face.notice == "Reading expired");
    CHECK(!stale.face.controls.playback && !stale.face.controls.volume);
    CHECK(hit(233,233,stale.face) == Key::scenes && hit(233,55,stale.face) == Key::none);
    capture(display,stale,"source-stale");

    room.cyclePlug(6500);
    room.cyclePlug(6501);
    const auto partial = room.snapshot(6501);
    CHECK(partial.face.notice == "Plug B unavailable" && partial.face.warning);
    CHECK(partial.face.controls.volume && hit(233,410,partial.face) == Key::play);
    CHECK(partial.status == "Playing" && partial.face.source == "Roku");
    CHECK(partial.face.time == "-42:55");
    capture(display,partial,"plug-missing");

    auto seek = first;
    seek.face.showPlayback({2730000,5460000,1200,true},1200);
    CHECK(seek.face.time == "-45:30" && seek.face.progress == 50);
    capture(display,seek,"seek");
    auto phone = cfg;
    phone.initial = Scene::phone;
    Room playlist(phone);
    playlist.update(125);
    playlist.press(Key::next,150);
    auto next = playlist.snapshot(150);
    CHECK(next.face.detail == "Blue Hour" && next.face.time == "-3:56" && next.note == "Up next   Old Town");
    capture(display,next,"next-track");

    auto live = first;
    live.face.showPlayback({0,0,100,true},5000);
    live.face.detail = "Live stream";
    CHECK(live.face.time.empty() && live.face.progress == -1);
    capture(display,live,"live-stream");
    auto& initial = cfg.targets[static_cast<size_t>(cfg.initial)];
    initial.equipment.input.clear();
    CHECK(!Room(cfg).snapshot(0).face.controls.playback);
    initial.playback = Scene::off;
    const auto none = Room(cfg).snapshot(0);
    CHECK(none.status == "No player" && !none.face.controls.playback && none.face.controls.volume);

    const auto& font = lv_font_montserrat_16;
    CHECK(fitLine(u8"23\u00b0\n\u6771\u4eac\U0001f3ac",200,font) == u8"23\u00b0 ???");
    CHECK(fitLine(LV_SYMBOL_PLAY,40,font) == LV_SYMBOL_PLAY);
    const auto line = fitLine(u8"23\u00b0 A long label with extra words",100,font);
    CHECK(line.substr(0,4) == u8"23\u00b0" && line.substr(line.size()-3) == "...");
    lv_point_t size;
    lv_text_get_size(&size,line.c_str(),&font,0,0,LV_COORD_MAX,LV_TEXT_FLAG_NONE);
    CHECK(size.x <= 100);
}

void sceneAudio(Display& display, Json example) {
    auto& scenes = example["demo"]["targets"];
    scenes["roku"]["input"] = "SAT/CBL";
    scenes["phone"]["audio"]["compression"] = "high";
    Room room(parseConfig(example));
    room.press(Key::mute,1);
    room.press(Key::roku,10);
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
    room.press(Key::mute,1011);
    capture(display,room.snapshot(1011),"scene-audio");

    room.press(Key::disc,1100);
    room.update(1225); // Cancel the pending compression command with a new scene.
    room.press(Key::phone,1250);
    room.update(1375);
    CHECK(room.receiver().signal->compression == denon::Compression::low);
    for (Millis t = 1500; t <= 1875; t += 125) room.update(t);
    CHECK(room.receiver().zone.listeningMode == "Stereo");
    CHECK(room.receiver().signal->dynamicVolume == denon::DynamicVolume::off);
    CHECK(!room.receiver().signal->compression);
    CHECK(room.snapshot(1875).note == "Compression unavailable");
    CHECK(room.snapshot(1875).status == "Playing");

    scenes["disc"]["audio"]["volume"] = "-20";
    bool rejected = false;
    try { parseConfig(example); } catch (const std::runtime_error&) { rejected = true; }
    CHECK(rejected);
}

void denonDemoChecks(Display& display) {
    CHECK(toolAt(710,480,true) == Tool::compression);
    CHECK(toolAt(710,480,false) == Tool::motion);
    CHECK(toolAt(805,480,true) == Tool::dynamicVolume);
    CHECK(toolAt(690,520,true) == Tool::remote);
    CHECK(toolAt(830,520,true) == Tool::loss);
    DenonDemo demo;
    CHECK(!demo.update(0));
    demo.turn(1,0);
    demo.turn(-1,0);
    CHECK(demo.snapshot().status == "No change");
    CHECK(demo.snapshot().face.volumeOnly && demo.snapshot().face.volume == "-45.0");
    demo.turn(4,1);
    demo.update(75);
    CHECK(demo.lastPath().empty());
    demo.update(76);
    CHECK(demo.lastPath() == "/goform/formiPhoneAppVolume.xml?1+-43.0");
    CHECK(demo.snapshot().face.volume == "-45.0" && demo.snapshot().face.detail == "Target  -43.0 dB");
    demo.update(376);
    CHECK(demo.snapshot().face.volume == "-43.0" && demo.snapshot().face.audio == "Auto");
    demo.mute(400);
    demo.update(400);
    CHECK(demo.lastPath() == "/goform/formiPhoneAppMute.xml?1+MuteOn");
    CHECK(!demo.snapshot().face.muted);
    demo.update(700);
    CHECK(demo.snapshot().face.muted);
    demo.mute(710);
    demo.update(710);
    demo.update(1010);
    CHECK(!demo.snapshot().face.muted && demo.snapshot().dialDemo->requests == 3);
    demo.toggleLoss();
    demo.turn(2,1100);
    demo.update(1175);
    CHECK(demo.snapshot().status == "Reply lost");
    demo.turn(5,1300);
    demo.update(2375);
    CHECK(demo.snapshot().face.volume == "--");
    demo.update(2400);
    CHECK(demo.snapshot().status == "Recovered");
    CHECK(demo.snapshot().face.volume == "-42.0" && demo.snapshot().dialDemo->requests == 4);
    demo.turn(3,2500);
    demo.update(2575);
    demo.turn(4,2600);
    demo.remote(2650);
    demo.update(2800);
    CHECK(demo.snapshot().face.volume == "-42.5" && demo.snapshot().dialDemo->requests == 5);
    demo.turn(3,2900);
    demo.toggleLink(2920);
    demo.turn(99,3000);
    demo.update(3300);
    CHECK(!demo.snapshot().connected && demo.snapshot().face.volume == "--");
    CHECK(hit(55,233,demo.snapshot().face) == Key::none && !demo.snapshot().face.controls.volume);
    demo.toggleLink(3400);
    demo.update(3425);
    CHECK(demo.snapshot().face.volume == "-42.5" && demo.snapshot().dialDemo->requests == 5);
    demo.togglePower(3500);
    demo.turn(-1,3550);
    demo.update(3600);
    CHECK(demo.snapshot().status == "Standby" && demo.snapshot().dialDemo->requests == 6);
    demo.togglePower(3700);
    demo.update(3725);
    demo.turn(1,3730);
    demo.cycle(DenonDemo::Setting::input,3740);
    CHECK(demo.lastPath() == "/goform/formiPhoneAppDirect.xml?SISAT/CBL");
    demo.update(4040);
    CHECK(demo.snapshot().rows[0].value == "CBL/SAT");
    demo.cycle(DenonDemo::Setting::compression,4050);
    CHECK(demo.snapshot().rows[2].value == "Off");
    demo.update(4350);
    CHECK(demo.snapshot().rows[2].value == "Low");
    demo.cycle(DenonDemo::Setting::dynamicVolume,4360);
    demo.update(4660);
    CHECK(demo.snapshot().rows[3].value == "Light");
    demo.cycle(DenonDemo::Setting::mode,4670);
    demo.update(4970);
    CHECK(demo.snapshot().rows[1].value == "Stereo");
    capture(display,demo.snapshot(),"denon-demo");
    CHECK(demo.snapshot().face.volume == "-42.5");
}
} // namespace

int main(int argc, char** argv) {
    try {
#ifdef _WIN32
        if (argc == 2) {
            const auto origin = std::string("http://127.0.0.1:") + argv[1];
            Json config = {{"origin",origin}, {"denon","media_player.denon"}, {"lg","media_player.lg"},
                           {"player","media_player.slow"}, {"subwoofers",Json::array()}};
            auto ep = parseEndpoint(config);
            auto read = [&](Millis start, Millis end) {
                const auto index = ep.next(start);
                CHECK(index);
                auto& entity = ep.sources[*index].entity;
                entity.record(fetch(ep.server,entity.id),start,end);
            };
            read(0,100);
            read(100,200);
            read(200,3800); // The server stalls the first player read past the WinHTTP timeout.
            auto d = observed(ep,3800);
            CHECK(d.face.volume == "48" && d.rows[1].value == "HDMI 2");
            CHECK(ep.sources[2].entity.reason() == "Timed out");
            CHECK(ep.sources[2].entity.outcome() == ha::Outcome::retry);
            d.status = "Renamed";
            read(5100,5150);
            read(5200,5250);
            CHECK(!ep.next(5799));
            read(5800,5950);
            CHECK(observed(ep,5950).status == "Connected");
            CHECK(ep.sources[2].entity.failures() == 0);

            auto failure = [&](const char* name, const char* reason, ha::Outcome expected) {
                auto result = fetch(ep.server, std::string("media_player.") + name);
                CHECK(result.reason == reason && result.outcome == expected);
            };
            failure("blocked","HTTP 401",ha::Outcome::stopSession);
            failure("redirect","HTTP 302",ha::Outcome::stopSession);
            failure("bad","Invalid response",ha::Outcome::retry);
            failure("closed","Connection failed",ha::Outcome::retry);
            std::cout << "WinHTTP checks passed\n";
            return 0;
        }
#else
        (void)argc; (void)argv;
#endif
        const auto example = Json::parse(std::ifstream("config.example.json"));
        const auto cfg = parseConfig(example);
        targets(example);
        auto changed = example;
        changed["scene_worker"] = {{"max_attempts",2},{"timeout_ms",500}};
        CHECK(parseConfig(changed).timing.maxAttempts == 2 && parseConfig(changed).timing.timeout == 500);
        changed["subwoofers"]["on_delay_ms"] = 750;
        CHECK(parseConfig(changed).timing.onDelay == 750);
        changed["subwoofers"]["on_delay_ms"] = -1;
        bool rejected = false;
        try { parseConfig(changed); } catch (const std::runtime_error&) { rejected = true; }
        CHECK(rejected);
        CHECK(cfg.policy.darkAfter == 60000 && cfg.policy.sleepAfter == 14400000);
        scenePairs(cfg);
        scenes(cfg);
        inputs(cfg);
        playbackClock(cfg);
        Display display;
        confirmedDisplay(display,cfg);
        sceneAudio(display,example);
        capture(display,sceneFaults(cfg),"scene-hold");
        denonDemoChecks(display);
        capture(display,observationChecks(),"observer");
        capture(display,partialObserver(display),"observer-retry");
        denonPolling();
        denon::Reading reading{{denon::Power::standby, "NET", -35.0, false, "Stereo"},
                               denon::Signal{"PCM","48 kHz","2160p","1080p"}};
        const auto standby = denonDashboard(reading);
        CHECK(standby.connected && standby.face.readOnly() && standby.face.audio == "Standby");
        CHECK(standby.face.volume == "--" && standby.face.detail.empty() && !standby.face.playing);
        CHECK(standby.rows[2].label == "Last level" && standby.rows[2].value == "-35.0 dB");
        capture(display,standby,"denon-standby");
        reading.zone.power = denon::Power::on;
        reading.zone.volumeDb = -31.5;
        const auto awake = denonDashboard(reading);
        CHECK(awake.face.volume == "-31.5" && awake.face.audio == "Mode  Stereo");
        CHECK(awake.face.detail == "Signal  PCM  48 kHz" && awake.face.observer == "DENON DIRECT");
        CHECK(awake.note == "HDMI  In 2160p  /  Out 1080p");
        capture(display,awake,"denon-active");
        const auto expired = denonUnavailable("Reading expired");
        CHECK(!expired.connected && expired.rows[0].value == "Unknown" && expired.face.volume == "--");
        CHECK(expired.face.warning && expired.face.notice == "Reading expired");
        Room room(cfg);
        capture(display,room.snapshot(0),"playing");
        room.press(Key::scenes,1);
        capture(display,room.snapshot(1),"scenes");
        std::cout << checks << " checks passed\n";
    } catch (const std::exception& e) {
        std::cerr << "Failed: " << e.what() << '\n';
        return 1;
    }
}
