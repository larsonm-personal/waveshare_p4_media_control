#include "image_remote.h"
#include "artwork.h"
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
    check(p.buttonArea().smallestSpan == 30, "Rocker width limits zoom");
    auto single = p;
    single.buttons = {p.buttons[1]};
    const auto area = single.buttonArea();
    check(area.left == 12 && area.right == 48 && area.top == 14 && area.bottom == 60,
          "Ignore casing outside the remaining key");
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
        auto doc = readDocument(file);
        const auto p = parse(doc);
        std::ifstream face(folder.path() / "face.svg", std::ios::binary);
        std::string svg(std::istreambuf_iterator<char>{face}, {});
        const auto original = svg;
        check(!prepareArtwork(doc, svg, false) && svg == original, "Unexpected artwork rewrite");
        const bool hidden = prepareArtwork(doc, svg, true);
        const auto filtered = parse(doc);
        check(hidden == (filtered.buttons.size() < p.buttons.size()), "Artwork and map must change together");
        if (hidden) {
            check(svg.find("key-netflix") == svg.npos && svg.find("NETFLIX") == svg.npos,
                  "Filtered face retained shortcut or caption");
            check(!prepareArtwork(doc, svg, true), "Filtering should be idempotent");
        }
        auto invalid = original;
        invalid.replace(invalid.find("viewBox"), 7, "badView");
        reject([&] { prepareArtwork(doc, invalid, false); });
        for (const auto* item :
             {"<image/>", "<script/>", "<g onload='run'/>", "<g onLoad='run'/>", "<g fill='url(elsewhere)'/>",
              "<style>.a{fill:u<!--split-->rl(elsewhere)}</style>"}) {
            invalid = original;
            invalid.insert(invalid.find("</svg>"), item);
            reject([&] { prepareArtwork(doc, invalid, true); });
        }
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
    // A missing learned name would also block the press, hiding a broken guard.
    for (const auto* id : {"power", "tv_power", "quick_1", "quick_2", "quick_3", "quick_4"}) {
        auto guarded = up;
        guarded.id = id;
        choice["ir"]["commands"][id] = "Old assignment";
        const auto blocked = route(choice, guarded, false);
        check(blocked.transport == Transport::None && blocked.value == "Requires API",
              "Power and Quick Select require a guarded path");
    }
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
    choice["hide_app_buttons"] = false;
    validate();
    const auto saved = choice;
    for (const auto& field :
         {"/hide_app_buttons", "/mode", "/ir/destination", "/ir/device", "/ir/commands/up"}) {
        choice = saved;
        choice[Json::json_pointer(field)] = "script/invalid";
        reject(validate);
    }
    choice.erase("ir");
    reject(validate);
}

void testTvInput() {
    auto doc = sample();
    auto& action = doc["buttons"][0]["action"];
    action = {{"action", "tv.input"}, {"value", "HDMI_2"}};
    doc["device"] = "receiver";
    const auto button = parse(doc).buttons[0];
    check(button.action == Action::TvInput && button.value == "HDMI_2", "Use the TV port ID");
    auto choice = Json::parse(R"({"profile":"pad","revision":1,"mode":"ip_first",
        "ir":{"destination":"remote.closet","device":"AVR","commands":{"up":"Up"}}})");
    choice["overrides"]["up"]["action"] = action;
    for (const auto* role : {"receiver", "tv", "shield", "disc"})
        validateSelections(Json{{role, choice}});
    check(route(choice, button, true).transport == Transport::Api, "TV port available");
    check(route(choice, button, false).transport == Transport::None, "No IR for a missing TV port");
    choice["mode"] = "ir_only";
    check(route(choice, button, true).transport == Transport::None, "No TV input in IR only");
    action["value"] = "Living room";
    reject([&] { parse(doc); });
}

void testTvWheelAndCaptions() {
    auto doc = sample();
    const auto choice = Json::parse(R"({"profile":"pad","revision":1,"mode":"ip_first",
        "ir":{"destination":"remote.closet","device":"LG","commands":{"up":"Old"}}})");
    for (const auto* key : {"wheel_up", "wheel_down", "tv_cc"}) {
        doc["buttons"][0]["action"]["key"] = key;
        const auto button = parse(doc).buttons[0];
        check(route(choice, button, true).transport == Transport::Api, "TV control");
        check(route(choice, button, false).transport == Transport::None, "No inherited IR command");
    }
    doc["device"] = "receiver";
    reject([&] { parse(doc); });
}

void testShieldKeys() {
    auto choice = Json::parse(R"({"profile":"pad","revision":1,"mode":"ip_first",
        "ir":{"destination":"remote.closet","device":"Fixture","commands":{"menu":"Toggle"}}})");
    auto& action = choice["overrides"]["menu"]["action"];
    action = {{"action", "remote.key"}, {"key", "captions_toggle"}};
    auto validate = [&] { validateSelections(Json{{"shield", choice}}); };
    validate();
    reject([&] { validateSelections(Json{{"tv", choice}}); });
    for (const auto* key : {"subtitles_on", "subtitles_off", "KEYCODE_MENU", "power"}) {
        action["key"] = key;
        reject(validate);
    }
}

void testReceiverControls() {
    auto doc = sample();
    auto& action = doc["buttons"][0]["action"];
    auto choice = Json::parse(R"({"profile":"pad","revision":1,"mode":"ip_first",
        "ir":{"destination":"remote.closet","device":"LG TV","commands":{"up":"Up"}}})");
    auto validate = [&] {
        choice["overrides"]["up"]["action"] = action;
        validateSelections(Json{{"shield", choice}});
    };
    action = {{"action", "receiver.input"}, {"value", "BD"}};
    choice["overrides"]["up"]["action"] = action;
    for (const auto* role : {"receiver", "tv", "shield", "disc"})
        validateSelections(Json{{role, choice}});
    const auto source = parse(doc).buttons[0];
    check(source.action == Action::ReceiverInput && source.value == "BD", "Distinct receiver input");
    check(route(choice, source, true).transport == Transport::Api, "Select the main zone input");
    check(route(choice, source, false).transport == Transport::None, "No inherited input IR");
    choice["mode"] = "ir_only";
    check(route(choice, source, true).transport == Transport::None, "No input in IR only");
    action["zone"] = 2;
    reject(validate);
    for (const auto* invalid : {"HDMI_2", "TV;echo", "power"}) {
        action = {{"action", "receiver.input"}, {"value", invalid}};
        reject(validate);
    }
    choice["mode"] = "ip_first";
    for (const auto* key : {"volume_up", "volume_down", "mute"}) {
        action = {{"action", "receiver.volume"}, {"key", key}};
        validate();
        const auto button = parse(doc).buttons[0];
        check(button.action == Action::ReceiverVolume && button.value == key, "Explicit receiver target");
        check(route(choice, button, true).transport == Transport::Api, "Direct receiver control");
        check(route(choice, button, false).transport == Transport::None, "No IR fallback on a reused key");
    }
    choice["mode"] = "ir_only";
    check(route(choice, parse(doc).buttons[0], true).transport == Transport::None, "Respect IR-only mode");
    action["zone"] = 2;
    reject(validate);
    action = {{"action", "receiver.volume"}, {"key", "power"}};
    reject(validate);

    choice["mode"] = "ip_first";
    for (const auto* level : {"off", "low", "medium", "high", "auto"}) {
        action = {{"action", "receiver.compression"}, {"value", level}};
        validate();
        const auto button = parse(doc).buttons[0];
        check(button.action == Action::ReceiverCompression && button.value == level, "Fixed DRC level");
        check(route(choice, button, true).transport == Transport::Api, "Direct compression control");
        check(route(choice, button, false).transport == Transport::None, "No IR for compression");
    }
    choice["mode"] = "ir_only";
    check(route(choice, parse(doc).buttons[0], true).transport == Transport::None, "No IR shortcut");
    action["value"] = "toggle";
    reject(validate);
    action = {{"action", "receiver.compression"}, {"value", "medium"}, {"zone", 2}};
    reject(validate);
}

void testSelection() {
    auto choice = Json::parse(R"({
        "profile":"pad","revision":1,"mode":"ip_first",
        "ir":{"destination":"remote.wardrobe","device":"TV","commands":{"minus":"Quieter"}},
        "overrides":{"minus":{"action":{"action":"remote.key","key":"volume_down"}},
                     "ok":{"unavailable":"Unassigned"}}
    })");
    auto bind = [&] {
        auto doc = sample();
        validateSelections({{"tv", choice}});
        bindSelection(doc, "tv", choice);
        return parse(doc);
    };
    const auto resolved = bind();
    check(resolved.buttons[1].action == Action::Unavailable && resolved.buttons[3].value == "volume_down",
          "Both kinds of override replace the previous binding");
    choice["ir"]["commands"]["absent"] = "Unknown";
    reject(bind);
    choice["ir"]["commands"].erase("absent");
    choice["overrides"]["absent"] = {{"unavailable", "Unknown"}};
    reject(bind);
    choice.erase("overrides");
    choice["revision"] = 2;
    reject(bind);
    choice["revision"] = 1;
    choice["profile"] = "other";
    reject(bind);
    choice["profile"] = "pad";
    auto doc = sample();
    reject([&] { bindSelection(doc, "disc", choice); });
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
}
} // namespace

int main() {
    try {
        testTaps();
        testPolygons();
        testSchema();
        testSelection();
        testRoutes();
        testTvInput();
        testTvWheelAndCaptions();
        testShieldKeys();
        testReceiverControls();
        testIllustrations();
    } catch (const std::exception& e) {
        std::cerr << e.what() << '\n';
        return 1;
    }
}
