// Feed the real live adapter a deterministic clock and documented public readings.
// On common traces the exported headless goal is an independent comparison.
#include <direct_control.h>
#include <iostream>
#include <stdexcept>

#define CHECK(test)                                                                                          \
    do {                                                                                                     \
        if (!(test))                                                                                         \
            throw std::runtime_error("direct control line " + std::to_string(__LINE__) + ": " #test);        \
    } while (false)

namespace {
using Json = nlohmann::json;
using denon::Compression;
using namespace equipment_button;
struct Fixture {
    puck::abi::Session session;
    live_room::DirectControl direct{session};
    denon::Reading avr;
    av::State observed;
    std::vector<switch_plan::Switch> roles;
    av::Policy policy;
    Json out;
    std::vector<std::string> lines;
    puck::OutputLog log{[this](const auto& line) { lines.push_back(line); }};
    Fixture() {
        policy.maxAttempts = 2;
        policy.timeout = 500;
        direct.configure(policy, 0);
        direct.linked.insert("movie");
        avr.zone = {denon::Power::on, "Media Player", -45, false, "Auto"};
        auto& s = avr.signal.emplace();
        s.codec = "Dolby Digital";
        s.loudness = true;
        s.compression = Compression::off;
        observed.switches.resize(1);
    }
    bool update(uint64_t now, sim::Selection choice = {}, Json data = Json::object()) {
        const sim::ButtonState btn{&avr, roles, observed, true, true};
        out = Json::object();
        return direct.update(choice, btn, data, out, now, log);
    }
    std::string action() const {
        return out.contains("action") ? out.at("action").at("key").get<std::string>() : "";
    }
    void reading(uint64_t now, av::Power power) { CHECK(observed.switches.at(0).record(power, now, now)); }
};

void compare() {
    Fixture f;
    std::vector<std::string> expect;
    const puck::OutputLog log([&](const auto& line) { expect.push_back(line); });
    sim::CompressionGoal goal;
    goal.configure(f.policy);
    const auto level = Compression::low;
    CHECK(goal.request(level, f.avr, 10, log));
    CHECK(goal.poll(&f.avr, 10, log, true).change == level);
    CHECK(!f.update(10, {level}));
    CHECK(f.action() == "compression" && f.out.at("action").at("value") == "Low");
    const auto first = f.direct.operation();
    CHECK(first);
    goal.sent(20, log, "Denon HTTP", true);
    f.update(20, {}, {{"delivery", "uncertain"}, {"direct_id", first}});
    CHECK(f.out.at("check_ms") == 490 && f.action().empty());
    CHECK(!goal.request(level, f.avr, 30, log));
    f.update(30, {level});
    CHECK(f.direct.operation() == first && f.out.at("check_ms") == 480);
    f.update(510);
    CHECK(f.action().empty());
    CHECK(goal.poll(&f.avr, 510, log, true).change == level);
    f.update(510, {}, {{"retry", true}});
    const auto second = f.direct.operation();
    CHECK(first != second && f.action() == "compression");
    f.update(515, {}, {{"delivery", "blocked"}, {"direct_id", first}});
    CHECK(second == f.direct.operation());
    goal.sent(520, log, "Denon HTTP", false);
    f.update(520, {}, {{"delivery", "sent"}, {"direct_id", second}});
    f.avr.signal->compression = level;
    CHECK(goal.poll(&f.avr, 550, log, false).satisfied);
    CHECK(f.update(550));
    CHECK(!f.direct.busy() && f.direct.feedback().notice == goal.message());
    CHECK(f.lines == expect);
    f.update(3050);
    CHECK(f.direct.feedback().notice.empty());
    CHECK(f.update(3051, {level}));
    CHECK(f.action().empty() && f.direct.feedback().notice == "DRC Low already set");
}

void guards() {
    for (int change = 0; change < 6; ++change) {
        Fixture f;
        f.direct.supply(1, 1);
        f.update(1, {Compression::high});
        const auto op = f.direct.operation();
        CHECK(op);
        switch (change) {
        case 0:
            f.avr.signal->codec = "Dolby Atmos";
            break;
        case 1:
            f.avr.signal->loudness = false;
            break;
        case 2:
            f.avr.zone.listeningMode = "Stereo";
            break;
        case 3:
            f.avr.zone.input = "BD";
            break;
        case 4:
            f.direct.supply(3, 1);
            break;
        default:
            f.direct.cancel(2, f.log);
        }
        f.update(3, {}, {{"delivery", "uncertain"}, {"direct_id", op}});
        CHECK(!f.direct.busy() && f.action().empty());
        CHECK(f.lines.back().find("cancelled.") != std::string::npos);
        f.update(600, {}, {{"retry", true}});
        CHECK(f.action().empty());
    }
}

void switches() {
    Fixture f;
    const sim::Selection lamp{Accessory{"lamp", true}};
    f.reading(1, av::Power::off);
    f.update(5, lamp);
    CHECK(f.action() == "check");
    f.update(6, {}, {{"accessory", "checked"}});
    CHECK(f.action().empty() && !f.direct.busy());
    f.update(10, lamp);
    f.reading(11, av::Power::off);
    f.update(12, {}, {{"accessory", "checked"}});
    CHECK(f.action() == "switch" && f.out.at("action").at("target") == "lamp");
    f.update(15, {}, {{"accessory", "uncertain"}});
    CHECK(f.out.at("check_ms") == 497);
    f.update(512, {}, {{"retry", true}});
    CHECK(f.action() == "check");
    f.reading(513, av::Power::on);
    f.update(514, {}, {{"accessory", "checked"}});
    CHECK(f.action().empty() && !f.direct.busy() &&
          f.lines.back().find("HA lamp on confirmed") != std::string::npos);
    const sim::Selection light{LightingScene{"movie"}};
    f.update(520, light);
    CHECK(f.action() == "activate_scene");
    f.update(521, light);
    CHECK(f.action().empty());
    f.update(530, {}, {{"lighting_result", "uncertain"}});
    CHECK(!f.direct.light());
    f.update(540, {}, {{"retry", true}});
    CHECK(f.action().empty() && f.direct.feedback().notice == "Lights uncertain");
}
} // namespace

int main() try {
    compare();
    guards();
    switches();
    std::cout << "Matched direct equipment traces, guard changes and one-shot lighting\n";
    return 0;
} catch (const std::exception& error) {
    std::cerr << error.what() << '\n';
    return 1;
}
