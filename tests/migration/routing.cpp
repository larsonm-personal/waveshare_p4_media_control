// Compare public decisions with the standalone route and handset libraries.
#include <routing.h>
#include <home/home_source.h>
#include <nlohmann/json.hpp>
#include <iostream>
#include <stdexcept>
#include <array>
#define CHECK(test)                                                                                          \
    do {                                                                                                     \
        if (!(test))                                                                                         \
            throw std::runtime_error("routing line " + std::to_string(__LINE__) + ": " #test);               \
    } while (false)
namespace {
using namespace puck;
using Json = nlohmann::json;

size_t compare(live_room::Routing& router) {
    sim::SceneSet config;
    auto add = [&](const char* id, const char* input, const char* port, Scene player) {
        auto& target = config.targets.emplace_back();
        target.id = id;
        target.equipment.input = input;
        target.equipment.tvInput = port;
        target.playback = player;
    };
    add("off", "", "", Scene::off);
    add("one", "MPLAY", "HDMI_1", Scene::shield);
    add("two", "Media Player", "HDMI_2", Scene::shield);
    add("three", "BD", "HDMI_2", Scene::disc);
    add("four", "Game", "", Scene::roku);
    size_t count = 0;
    for (bool conflict : {false, true}) {
        if (conflict)
            config.targets[2].playback = Scene::phone;
        sim::PlayerRoutes expected(config);
        router.configure(config);
        for (const char* name : {"", "MPLAY", "Media Player", "BD", "Game", "Mystery"}) {
            const auto input = sim::PlayerRoutes::key(name);
            for (const char* tv : {"", "HDMI_1", "HDMI_2", "HDMI_3"}) {
                for (unsigned row = 0; row <= config.targets.size(); ++row) {
                    const auto* chosen = row ? &config.targets[row - 1].equipment : nullptr;
                    const bool need = !expected.acceptsTv(input, {}, chosen);
                    const bool match = expected.acceptsTv(input, {tv, false}, chosen);
                    const auto unique =
                        match ? sim::PlayerRoutes::uniqueScene(config, input) : std::string_view{};
                    const auto player = match ? expected.lookup(input) : Scene::off;
                    for (uint32_t flags = 0; flags < 64; flags++) {
                        const auto result = router.resolve(input, tv, row, flags, 0x102, 1);
                        CHECK(static_cast<Scene>(result.active) == player);
                        CHECK(bool(result.check_tv) == need && bool(result.mismatch) == !match);
                        CHECK((result.observed ? config.targets[result.observed - 1].id : "") == unique);
                        const bool suppressed = flags & (PK_ROUTEFLAG_CHANGING | PK_ROUTEFLAG_TV_OFF);
                        const auto current = suppressed
                                                 ? Navigation{}
                                                 : navigationFor(player, flags & PK_ROUTEFLAG_AWAKE, true);
                        CHECK(bool(current) == bool(result.commands));
                        if (current.player == Scene::disc)
                            CHECK(result.commands == 0x102);
                        if (current.player == Scene::roku)
                            CHECK(result.commands == 1);
                        CHECK(bool(result.cast) ==
                              (current.player == Scene::shield && (flags & PK_ROUTEFLAG_FOREGROUND) &&
                               !(flags & (PK_ROUTEFLAG_APP | PK_ROUTEFLAG_EXPIRED))));
                        ++count;
                    }
                }
            }
        }
    }
    return count;
}

size_t transport(live_room::Routing& router) {
    using namespace image_remote;
    size_t count = 0;
    for (auto mode : {"ip_only", "ip_first", "ir_only"}) {
        for (bool api : {false, true}) {
            for (bool assigned : {false, true}) {
                Json choice{{"mode", mode}};
                choice["ir"]["commands"] = Json::object();
                for (auto id : {"power", "up", "tv_cc", "wheel_down", "quick_1", "play", "custom", "mute"}) {
                    if (assigned)
                        choice["ir"]["commands"][id] = "Learned";
                    for (auto action :
                         {Action::Unavailable, Action::Key, Action::TvInput, Action::ReceiverInput,
                          Action::ReceiverVolume, Action::ReceiverCompression, Action::Infrared}) {
                        Button b{id, id, {}, action, id};
                        const auto before = image_remote::route(choice, b, api);
                        const auto after = router.handset(choice, b, api);
                        CHECK(before.transport == after.transport && before.value == after.value);
                        CHECK(router.handset(choice, b, api, false, true).transport == Transport::None);
                        ++count;
                    }
                }
            }
        }
    }
    return count;
}

void permit(live_room::Routing& router) {
    PkPress job{};
    job.pins.config = 1;
    job.pins.owner = 3;
    job.pins.shield = 71;
    job.lane = PK_LANE_PLAYER;
    job.event = PK_PRESS_REQUEST;
    auto p = router.permit(job, 1);
    CHECK(p.operation && p.deadline == 2001 && p.result == PK_PERMIT_RESERVED);
    CHECK(router.permit(job, 2).result == PK_PERMIT_BUSY);
    job.operation = p.operation;
    job.event = PK_PRESS_DISPATCH;
    ++job.pins.shield;
    CHECK(router.permit(job, 3).result == PK_PERMIT_BLOCKED);
    CHECK(router.permit(job, 4).result == PK_PERMIT_IGNORED);
    job.event = PK_PRESS_REQUEST;
    job.operation = 0;
    auto next = router.permit(job, 5);
    job.operation = next.operation;
    job.event = PK_PRESS_DISPATCH;
    CHECK(router.permit(job, 6).result == PK_PERMIT_ALLOWED);
    CHECK(router.permit(job, 7).result == PK_PERMIT_IGNORED);
    job.event = PK_PRESS_UNCERTAIN;
    CHECK(router.permit(job, 8).result == PK_PERMIT_UNCERTAIN);
    CHECK(router.permit(job, 9).result == PK_PERMIT_IGNORED);
}
} // namespace
int main() try {
    puck::abi::Session session;
    live_room::Routing router(session);
    std::cout << compare(router) << " route and " << transport(router) << " transport decisions matched\n";
    permit(router);
    return 0;
} catch (const std::exception& error) {
    std::cerr << error.what() << '\n';
    return 1;
}
