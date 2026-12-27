#include "image_remote.h"
#include <filesystem>
#include <fstream>
#include <iostream>
#include <sstream>
#include <stdexcept>
#include <nlohmann/json.hpp>

namespace {
using namespace image_remote;
using Json = nlohmann::json;

void check(bool ok, const char* message) {
    if (!ok)
        throw std::runtime_error(message);
}

template <class Function> void reject(Function operation) {
    try {
        operation();
    } catch (const std::exception&) {
        return;
    }
    throw std::runtime_error("Invalid profile accepted");
}

Json sample() {
    std::istringstream input(R"({
        // A U and a center button, plus a rocker
        "version":1,"id":"pad","device":"tv","revision":1,"name":"Sample",
        "image":{"file":"face.svg","width":100,"height":100,"source":"Test",
            "sha256":"0000000000000000000000000000000000000000000000000000000000000000"},
        "buttons":[
            {"id":"up","label":"Up","polygon":[[0,0],[60,0],[60,60],[50,60],[50,12],[10,12],[10,60],[0,60]],
                "action":{"action":"remote.key","key":"up"}},
            {"id":"ok","label":"OK","polygon":[[12,14],[48,14],[48,60],[12,60]],
                "action":{"action":"remote.key","key":"select"}},
            {"id":"plus","label":"Louder","polygon":[[70,0],[100,0],[100,50],[70,50]],
                "action":{"action":"remote.key","key":"volume_up"}},
            {"id":"minus","label":"Quieter","polygon":[[70,50],[100,50],[100,100],[70,100]],
                "unavailable":"No assignment"}
        ]
    })");
    return readDocument(input);
}

void testTaps() {
    const auto p = parse(sample());
    check(p.hit(4, 45) == &p.buttons[0], "Left of pad");
    check(p.hit(55, 45) == &p.buttons[0], "Right of pad");
    check(p.hit(11, 25) == nullptr, "Gap");
    check(p.hit(30, 25) == &p.buttons[1] && p.buttons[1].value == "select", "Center");
    check(p.hit(85, 49.99) == &p.buttons[2], "Rocker top");
    check(p.hit(85, 50) == nullptr && !p.hit(0, 0) && !p.hit(100, 50), "Edges");
    check(p.hit(85, 50.01) == &p.buttons[3] && p.buttons[3].action == Action::Unavailable, "Rocker bottom");
}

void testPolygons() {
    auto doc = sample();
    auto& shape = doc["buttons"][1]["polygon"];
    auto invalid = [&](const Json& vertices) {
        shape = vertices;
        reject([&] { parse(doc); });
    };
    invalid({{12, 14}, {12, 20}});
    invalid({{12, 14}, {12, 20}, {12, 21}});
    invalid({{12, 14}, {12, 20}, {12, 20}, {20, 14}});
    invalid({{12, 14}, {50, 60}, {50, 14}, {12, 60}});
    invalid({{12, 14}, {12, 20}, {12, 18}, {25, 20}, {22, 14}});
    invalid({{-1, 0}, {20, 0}, {10, 5}});
    invalid({{12, 14.1}, {12, 20}, {15, 16}});
    invalid({{12, 14}, {101, 14}, {12, 60}});
    invalid({{12, 14}, {12, 101}, {15, 16}});
    invalid({{2, 2}, {2, 8}, {8, 8}});                 // Contained
    invalid({{40, 25}, {65, 25}, {65, 30}, {40, 30}}); // Crossing, no inside vertices
    invalid({{70, 25}, {85, 50}, {100, 25}, {85, 0}}); // Only corners touch
    invalid(doc["buttons"][0]["polygon"]);
    shape = {{10, 12}, {10, 60}, {50, 60}, {50, 12}};
    check(!parse(doc).hit(10, 39), "Shared edge");
}

// The illustrated faces place the center of each set of vertices on its own key.
// This is a check on these drawings, not a requirement for arbitrary concave traces.
void testIllustrations() {
    int count = 0;
    for (const auto& folder : std::filesystem::directory_iterator(".")) {
        if (!folder.is_directory())
            continue;
        std::ifstream file(folder.path() / "profile.jsonc");
        const auto p = parse(readDocument(file));
        for (const auto& button : p.buttons) {
            double x = 0, y = 0;
            for (const auto& pt : button.polygon) {
                x += pt.x;
                y += pt.y;
            }
            const double n = static_cast<double>(button.polygon.size());
            check(p.hit(x / n, y / n) == &button, "Illustration does not hit its own key");
            ++count;
        }
    }
    check(count > 0, "Missing handset profiles");
}

void testRoutes() {
    auto choice = Json::parse(R"({"profile":"pad","revision":1,"mode":"ip_first",
        "ir":{"destination":"remote.closet","device":"LG TV","commands":{"up":"Up"}}})");
    auto validate = [&] { validateSelections(Json{{"tv", choice}}); };
    validate();
    const auto pad = parse(sample());
    auto up = pad.buttons.at(0);
    check(route(choice, up, true).transport == Transport::Api, "Use IP when available");
    const auto fallback = route(choice, up, false);
    check(fallback.transport == Transport::Infrared && fallback.value == "Up", "Missing API");
    check(route(choice, pad.buttons.at(1), false).transport == Transport::None, "No learned command");
    up.action = Action::Infrared;
    check(route(choice, up, true).transport == Transport::Infrared, "IR-only custom button");
    up.id = "power";
    check(route(choice, up, true).transport == Transport::None, "Power requires a guarded path");
    up.id = "up";
    up.action = Action::Key;
    choice["mode"] = "ip_only";
    check(route(choice, up, false).transport == Transport::None, "IP only");
    choice["mode"] = "ir_only";
    check(route(choice, up, true).transport == Transport::Infrared, "IR only");
    up.value = "volume_up";
    check(route(choice, up, true).transport == Transport::None, "Cannot bypass ceiling");
    up.action = Action::Unavailable;
    check(route(choice, up, true).transport == Transport::None, "Disabled button");
    choice["ir"]["destination"] = "infrared.closet";
    validate();
    const auto saved = choice;
    for (const auto& field : {"/mode", "/ir/destination", "/ir/device", "/ir/commands/up"}) {
        choice = saved;
        choice[Json::json_pointer(field)] = "script/invalid";
        reject(validate);
    }
    choice.erase("ir");
    reject(validate);
}

void testSchema() {
    const auto errors = Json::parse(R"({
        "/version":2,"/revision":0,"/device":"other","/buttons/0/id":"ok",
        "/image/file":"face.png","/image/width":0,"/image/sha256":"broken",
        "/buttons/0/action/key":"top_menu","/buttons/1/action/action":"script",
        "/buttons/0/action/url":"host","/buttons/1/unavailable":"also set",
        "/buttons/3/unavailable":"","/buttons/3/host":"private"
    })");
    for (const auto& [path, value] : errors.items()) {
        auto doc = sample();
        doc[Json::json_pointer(path)] = value;
        reject([&] { parse(doc); });
    }
    std::istringstream duplicate(R"({"a":1,"a":2})");
    reject([&] { readDocument(duplicate); });
    auto doc = sample();
    doc["buttons"][0]["action"] = {{"action", "receiver.input"}, {"value", "BD"}};
    reject([&] { parse(doc); });
    doc["device"] = "receiver";
    check(parse(doc).buttons[0].action == Action::ReceiverInput, "Receiver input");
    doc["buttons"][0]["action"]["value"] = "TV;echo";
    reject([&] { parse(doc); });
}
} // namespace

int main() {
    try {
        testTaps();
        testPolygons();
        testSchema();
        testRoutes();
        testIllustrations();
    } catch (const std::exception& e) {
        std::cerr << e.what() << '\n';
        return 1;
    }
}
