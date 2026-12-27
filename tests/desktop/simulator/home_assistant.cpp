#include "simulator_checks.h"
#include <iterator>
#include <algorithm>
#include "home_assistant/observe.h"

namespace desktop_tests {
using namespace sim;
using namespace puck;
namespace {
Dashboard observationChecks() {
    Json conf = {{"origin", "https://ha.local:8123"},
                 {"denon", "media_player.denon"},
                 {"lg", "media_player.tv"},
                 {"player", "media_player.shield"},
                 {"subwoofers", {"switch.sub1", "switch.sub2"}}};
    auto ep = parseEndpoint(conf);
    CHECK(ep.server.tls && ep.server.port == 8123 && ep.server.host == "ha.local");
    for (const char* origin : {"http://ha.local", "https://user@ha.local", "https://ha.local/path",
                               "https://ha.local:99999", "https://ha.local?query"}) {
        bool rejected = false;
        conf["origin"] = origin;
        try {
            parseEndpoint(conf);
        } catch (const std::runtime_error&) {
            rejected = true;
        }
        CHECK(rejected);
    }
    auto duplicate = conf;
    duplicate["origin"] = "https://ha.local:8123";
    duplicate["subwoofers"] = {"switch.sub1", "switch.sub1"};
    bool rejected = false;
    try {
        parseEndpoint(duplicate);
    } catch (const std::runtime_error&) {
        rejected = true;
    }
    CHECK(rejected);
    duplicate["subwoofers"] = Json::array();
    CHECK(parseEndpoint(duplicate).sources.size() == 3);
    std::vector<Json> replies;
    std::transform(ep.sources.begin(), ep.sources.end(), std::back_inserter(replies),
                   [](const auto& src) { return Json{{"entity_id", src.entity.id}, {"state", "on"}}; });
    replies[0]["attributes"] = {
        {"source", "Media Player"}, {"volume_level", 0.48}, {"sound_mode_raw", "Dolby Surround"}};
    replies[1]["attributes"] = {{"source", "HDMI 2"}};
    replies[2]["attributes"] = {
        {"media_title", u8"23\u00b0 \u6771\u4eac \U00020000  A long title with more words than fit"}};
    replies[4]["state"] = "off";

    // Complete reads in a different order than their roles appear in config.
    auto record = [&](size_t i, const Json& data, Millis t) {
        auto& item = ep.sources[i].entity;
        item.record(ha::decode(item.id, 200, data.dump()), t, t);
    };
    for (size_t i : {2, 0, 3, 1})
        record(i, replies[i], 100);
    CHECK(observed(ep, 100).rows[3].value == "Unknown");
    record(4, replies[4], 200);
    auto d = observed(ep, 200);
    CHECK(d.face.readOnly() && d.connected && d.face.volume == "48" && d.face.units == "%");
    CHECK(d.face.audio == "Mode  Dolby Surround");
    CHECK(d.rows[1].value == "HDMI 2" && d.rows[3].value == "1 / 2 on");
    auto duplicateReply = ep;
    auto& subB = duplicateReply.sources[4].entity;
    subB.record(ha::decode(subB.id, 200, replies[3].dump()), 250, 250);
    CHECK(observed(duplicateReply, 250).rows[3].value == "Unknown");
    CHECK(subB.outcome() == ha::Outcome::stopEntity);

    // A delayed player refresh cannot extend the receiver's lifetime.
    record(2, replies[2], 4000);
    const auto aged = observed(ep, 12100);
    CHECK(aged.face.volume == "--" && !aged.face.detail.empty());
    CHECK(aged.face.warning && aged.face.notice == "Denon unavailable");
    CHECK(aged.rows[3].value == "Unknown" && aged.rows[2].value == "on");
    replies[0]["state"] = "unavailable";
    replies[3]["state"] = "unknown";
    record(0, replies[0], 12200);
    record(3, replies[3], 12200);
    const auto unknown = observed(ep, 12200);
    CHECK(unknown.face.volume == "--" && unknown.rows[0].value == "unavailable");
    CHECK(unknown.rows[3].value == "Unknown");
    return d;
}

void observedPlayback(Display& display) {
    auto ep = parseEndpoint({{"origin", "https://ha.local"},
                             {"denon", "media_player.receiver"},
                             {"lg", "media_player.tv"},
                             {"player", "media_player.player"},
                             {"subwoofers", Json::array()}});
    auto record = [&](size_t i, const char* state, const Json& attributes) {
        auto& entity = ep.sources[i].entity;
        const Json reply = {{"entity_id", entity.id}, {"state", state}, {"attributes", attributes}};
        entity.record(ha::decode(entity.id, 200, reply.dump()), 100, 200);
    };
    record(0, "on", {{"source", "Media Player"}, {"sound_mode", "Stereo"}, {"volume_level", 0.38}});
    record(1, "on", {{"source", "HDMI 2"}});
    Json media = {{"media_title", "A sample chapter"},
                  {"media_position", 45},
                  {"media_duration", 120},
                  {"media_position_updated_at", "2026-01-01T00:00:00.000000+00:00"}};
    const auto utc = std::chrono::system_clock::from_time_t(1767225615); // 15 s after the report.
    record(2, "playing", media);
    const auto playing = observed(ep, 200, utc);
    CHECK(playing.face.progress == 50 && playing.face.time == "-1:00" && playing.face.playing);
    const auto prefs = displayOptions({{"display", {{"elapsed_time", true}, {"show_audio", false}}}});
    const auto compact = observed(ep, 200, utc, prefs);
    CHECK(compact.face.time == "1:00" && compact.face.progress == playing.face.progress);
    CHECK(compact.face.audio.empty() && compact.face.detail == "A sample chapter");
    capture(display, playing, "observer-progress");
    CHECK(display.tap(cx, cy).key == Key::none && !playing.face.controls.playback);
    CHECK(observed(ep, 12100, utc).face.progress < 0);
    record(2, "paused", media);
    CHECK(observed(ep, 300, utc).face.time == "-1:15" && !observed(ep, 300, utc).face.playing);
    record(2, "idle", media);
    CHECK(observed(ep, 400, utc).face.progress < 0);
    media.erase("media_position_updated_at");
    record(2, "playing", media);
    CHECK(observed(ep, 500, utc).face.time == "-1:15");
    media.erase("media_duration");
    record(2, "playing", media);
    CHECK(observed(ep, 600, utc).face.progress < 0);
}

Dashboard partialObserver(Display& display) {
    auto ep = parseEndpoint({{"origin", "https://ha.local"},
                             {"denon", "media_player.receiver"},
                             {"lg", "media_player.tv"},
                             {"player", "media_player.player"},
                             {"subwoofers", Json::array()}});
    ep.sources[0].entity.record(
        ha::decode("media_player.receiver", 200,
                   R"({"entity_id":"media_player.receiver","state":"on","attributes":{"source":"Media Player",
            "volume_level":0.48,"sound_mode":"Stereo"}})"),
        0, 100);
    ep.sources[1].entity.record(
        ha::decode("media_player.tv", 200,
                   R"({"entity_id":"media_player.tv","state":"on","attributes":{"source":"HDMI 2"}})"),
        100, 200);
    ep.sources[2].entity.record({ha::Outcome::retry, "Timed out"}, 200, 3700);
    auto d = observed(ep, 3700);
    CHECK(d.connected && d.face.volume == "48" && d.rows[2].value == "Unknown");
    CHECK(d.face.readOnly() && d.status == "Player unavailable");
    CHECK(d.face.notice == d.status && ui::pageFor(d.face).taps.at(233, 233) == Key::none);
    CHECK(!ep.next(5099) && ep.next(5100) == 0);
    capture(display, d, "observer-partial");
    CHECK(display.tap(830, 580).tool == Tool::none && display.tap(710, 480).tool == Tool::none);
    auto& player = ep.sources[2].entity;
    player.record({ha::Outcome::retry, "Timed out"}, 5700, 5900);
    player.record({ha::Outcome::retry, "Timed out"}, 9900, 10000);
    auto stopped = observed(ep, 10000);
    display.render(stopped);
    CHECK(stopped.retry && display.tap(830, 580).tool == Tool::retry);
    CHECK(display.tap(710, 580).tool == Tool::none && display.tap(cx, cy).key == Key::none);
    for (auto& src : ep.sources)
        src.entity.retry();
    CHECK(ep.next(10001) == 2 && !observed(ep, 10001).retry);
    CHECK(ep.sources[0].entity.current(10001) && ep.sources[1].entity.current(10001));
    ep.sources[0].entity.record({ha::Outcome::stopSession, "HTTP 401"}, 10002, 10003);
    CHECK(!ep.next(99999) && !observed(ep, 10003).retry);
    return stopped;
}
} // namespace

void checkObserver(Display& display) {
    capture(display, observationChecks(), "observer");
    observedPlayback(display);
    capture(display, partialObserver(display), "observer-retry");
}

#ifdef _WIN32
void checkHaServer(const char* port) {
    const auto origin = std::string("http://127.0.0.1:") + port;
    Json config = {{"origin", origin},
                   {"denon", "media_player.denon"},
                   {"lg", "media_player.lg"},
                   {"player", "media_player.slow"},
                   {"subwoofers", Json::array()}};
    auto ep = parseEndpoint(config);
    auto read = [&](Millis start, Millis end) {
        const auto index = ep.next(start);
        CHECK(index);
        auto& entity = ep.sources[*index].entity;
        entity.record(fetch(ep.server, entity.id), start, end);
    };
    read(0, 100);
    read(100, 200);
    read(200, 3800); // The server stalls the first player read past the WinHTTP timeout.
    auto d = observed(ep, 3800);
    CHECK(d.face.volume == "48" && d.rows[1].value == "HDMI 2");
    CHECK(ep.sources[2].entity.reason() == "Timed out");
    CHECK(ep.sources[2].entity.outcome() == ha::Outcome::retry);
    d.status = "Renamed";
    read(5100, 5150);
    read(5200, 5250);
    CHECK(!ep.next(5799));
    read(5800, 5950);
    CHECK(observed(ep, 5950).status == "Connected");
    CHECK(ep.sources[2].entity.failures() == 0);

    auto failure = [&](const char* name, const char* reason, ha::Outcome expected) {
        auto result = fetch(ep.server, std::string("media_player.") + name);
        CHECK(result.reason == reason && result.outcome == expected);
    };
    failure("blocked", "HTTP 401", ha::Outcome::stopSession);
    failure("redirect", "HTTP 302", ha::Outcome::stopSession);
    failure("bad", "Invalid response", ha::Outcome::retry);
    failure("closed", "Connection failed", ha::Outcome::retry);
}
#endif
} // namespace desktop_tests
