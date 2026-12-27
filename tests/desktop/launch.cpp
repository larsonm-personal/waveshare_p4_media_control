#include "windows/launch.h"
#include <iostream>
#include <stdexcept>

namespace {
using namespace sim;
using Source = ConfigSource;
#define CHECK(expr)                                                                                          \
    do {                                                                                                     \
        if (!(expr))                                                                                         \
            throw std::runtime_error(#expr);                                                                 \
    } while (false)

void settings() {
    CHECK(parseLaunch({}).config == Source::localWheel);
    const auto preview = parseLaunch({L"--config", L"my wheel.json"});
    CHECK(preview.mode == Mode::demo && preview.config == Source::file);
    CHECK(preview.settingsFile == L"my wheel.json" && preview.irCatalog.empty());
    const auto linked = parseLaunch({L"--tv-link", L"both"});
    CHECK(linked.config == Source::factory && linked.tvLink == TvLink::both);
    CHECK(parseLaunch({L"--hid-demo"}).config == Source::factory);
    const auto ha = parseLaunch({L"--observe"});
    CHECK(ha.mode == Mode::ha && ha.config == Source::connection && ha.intervalMs == 500);
}

void receiver() {
    const auto replay = parseLaunch({L"--denon-replay", L"zone.jsonl", L"--display", L"theme.json"});
    CHECK(replay.mode == Mode::denonReplay && replay.config == Source::file);
    CHECK(replay.denonTrace == L"zone.jsonl" && replay.settingsFile == L"theme.json");
    CHECK(parseLaunch({L"--denon-replay", L"zone.jsonl"}).config == Source::none);
    auto record = parseLaunch({L"--denon-record", L"test log.jsonl"});
    CHECK(record.mode == Mode::denonDirect && record.config == Source::connection);
    CHECK(record.denonTrace == L"test log.jsonl" && record.settingsFile.empty());
    CHECK(parseLaunch({L"--denon"}).denonTrace.empty());
    const auto demo = parseLaunch({L"--denon-step-demo"});
    CHECK(demo.mode == Mode::stepDemo && demo.config == Source::none && demo.startDb == -45);
    const auto live = parseLaunch({L"--denon-step", L"-45.5"});
    CHECK(live.mode == Mode::denonStep && live.config == Source::connection && live.startDb == -45.5);
    CHECK(parseLaunch({L"--denon-demo"}).intervalMs == 25);
}

void players() {
    const auto disc = parseLaunch({L"--disc-feed", L"--display", L"disc.json"});
    CHECK(disc.mode == Mode::playerFeed && disc.player == PlayerKind::disc && disc.playerInput.empty());
    CHECK(disc.config == Source::file && disc.settingsFile == L"disc.json");
    const auto heos = parseLaunch({L"--heos-feed", L"HEOS Music"});
    CHECK(heos.mode == Mode::roomFeed && heos.config == Source::connection);
    CHECK(heos.player == PlayerKind::heos && heos.playerInput == "HEOS Music");
    CHECK(parseLaunch({L"--cast-feed"}).config == Source::none);
    const auto watch = parseLaunch({L"--room-watch", L"Media Player", L"BD"});
    CHECK(watch.playerInput == "Media Player" && watch.discInput == "BD");
    CHECK(parseLaunch({L"--shield-feed"}).config == Source::none);
    const auto shield = parseLaunch({L"--shield-feed", L"Media Player"});
    CHECK(shield.config == Source::connection && shield.intervalMs == 40);
    CHECK(parseLaunch({L"--tv-feed"}).config == Source::connection);
    for (const auto* flag : {L"--shield-demo", L"--tv-demo", L"--room-demo"})
        CHECK(parseLaunch({flag}).config == Source::none);
}

void rejects(const std::vector<std::wstring>& args) {
    try {
        parseLaunch(args);
    } catch (const std::exception&) {
        return;
    }
    throw std::runtime_error("Accepted invalid launch arguments");
}

void remotes() {
    const auto catalog = parseLaunch({L"--ir-catalog", L"menu.json"});
    CHECK(catalog.config == Source::localWheel && catalog.irCatalog == L"menu.json");
    CHECK(catalog.settingsFile.empty() && catalog.denonTrace.empty());
#ifdef PUCK_BEAMHOUND
    CHECK(parseLaunch({L"--ir-picker-demo"}).irDatabase.empty());
    const auto picker = parseLaunch({L"--ir-picker", L"remote.bin", L"keys.json"});
    CHECK(picker.irDatabase == L"remote.bin" && picker.irLibrary == L"keys.json");
    CHECK(picker.config == Source::localWheel && picker.settingsFile.empty());
#else
    rejects({L"--ir-picker-demo"});
    rejects({L"--ir-picker", L"remote.bin"});
#endif
}
} // namespace

int main() {
    try {
        settings();
        receiver();
        players();
        remotes();
        rejects({L"--config", L""});
        rejects({L"--tv-link", L"invalid"});
        rejects({L"--denon-step", L"-40dB"});
        rejects({L"--denon-replay", L"zone.jsonl", L"--display"});
        rejects({L"--disc-feed", L"--display"});
        rejects({L"--shield-feed", L"--display"});
        rejects({L"--room-watch", L"Cast"});
        rejects({L"--denon-demo", L"--denon-step", L"-40"});
    } catch (const std::exception& e) {
        std::cerr << e.what() << '\n';
        return 1;
    }
}
