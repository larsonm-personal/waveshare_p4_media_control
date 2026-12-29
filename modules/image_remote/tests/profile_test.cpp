#include "image_remote.h"
#ifdef PUCK_TEST_ARTWORK
#include "artwork.h"
#endif
#include <filesystem>
#include <fstream>
#include <iostream>
#include <sstream>
#include <stdexcept>
#include <nlohmann/json.hpp>
#ifdef PROFILE_TEST_ADAPTER
#include PROFILE_TEST_ADAPTER
#endif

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

#ifdef PUCK_TEST_ARTWORK
void testVisibility() {
    const std::string svg =
        R"(<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100" viewBox="0 0 100 100">
        <g id="key-up"><path/><text>Top</text></g>
        <polygon id="key-ok"/><text>Center</text>
        <g id="key-plus"/><g id="key-minus"/></svg>)";
    auto source = sample();
    source["buttons"][0]["tags"] = {"voice", "app_shortcut"};
    source["buttons"][1]["tags"] = {"color_key"};
    Json choice = {{"profile", "pad"},
                   {"revision", 1},
                   {"hide_tags", {"voice", "color_key"}},
                   {"overrides", {{"up", {{"unavailable", "Disabled"}}}}}};
    auto doc = source;
    bindSelection(doc, "tv", choice);
    auto drawing = svg;
    check(prepareArtwork(doc, drawing, choice["hide_tags"]), "Expected a filtered drawing");
    check(parse(doc).buttons.size() == 2 && !parse(doc).hit(20, 20) &&
              drawing.find("Top") == std::string::npos && drawing.find("Center") == std::string::npos &&
              drawing.find("key-plus") != std::string::npos,
          "An override must not change which keys and captions disappear");
    for (const auto& bad : {Json("voice"), Json({"typo"}), Json({"voice", "voice"}), Json({4})}) {
        doc = source;
        doc["buttons"][0]["tags"] = bad;
        reject([&] { parse(doc); });
        choice["hide_tags"] = bad;
        reject([&] { validateSelections({{"tv", choice}}); });
    }
    doc = source;
    for (auto& key : doc["buttons"])
        key["tags"] = {"voice"};
    drawing = svg;
    reject([&] { prepareArtwork(doc, drawing, {"voice"}); });
    drawing.replace(drawing.find("key-up"), 6, "other");
    reject([&] { prepareArtwork(doc, drawing, Json::array()); });
}

#endif

void testTaps() {
    const auto p = parse(sample());
#ifdef PROFILE_TEST_ADAPTER
    regions_check::compare(p);
#endif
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

void testProtocolBindings() {
    auto doc = sample();
    doc["ip"] = {{"protocol", "lg_webos"}};
    doc["ir"] = {
        {"database", "OpenInfrared"}, {"revision", std::string(40, 'a')}, {"profile", "TV/LG/NEC-04"}};
    auto& ok = doc["buttons"][1];
    ok.erase("action");
    ok["ip"] = {{"command", "ENTER"}};
    ok["ir"] = {{"button", "OK"}, {"profile", "TV/LG/Example"}};
    const auto key = parse(doc).buttons[1];
    check(key.action == Action::Key && key.value == "select", "Resolve a webOS command");
    auto choice = Json::parse(R"({
        "profile":"pad","revision":1,"mode":"ip_first",
        "ir":{"destination":"infrared.closet","device":"TV","commands":{}}
    })");
    check(route(choice, key, false).transport == Transport::None, "A catalog reference is not a trial");
    choice["ir"]["commands"]["ok"] = "verified";
    check(route(choice, key, false).value == "verified" &&
              route(choice, key, true).transport == Transport::Api,
          "Route by capability and local assignment");

    const auto invalid = [&](const char* field, const Json& value) {
        auto bad = doc;
        bad[Json::json_pointer(field)] = value;
        reject([&] { parse(bad); });
    };
    invalid("/ip/protocol", "android_tv");
    invalid("/buttons/1/ip/command", "DPAD_CENTER");
    invalid("/buttons/1/ip/command", "POWER");
    invalid("/buttons/1/ip/url", "elsewhere");
    invalid("/buttons/1/action", {{"action", "remote.ir"}});
    invalid("/buttons/1/unavailable", "disabled");
    invalid("/ir/database", "unknown");
    invalid("/ir/revision", "latest");
    invalid("/ir/profile", "TV/../Escape");
    invalid("/buttons/1/ir/profile", "/TV/LG");
    invalid("/buttons/1/ir/button", "");
    invalid("/buttons/1/ir/revision", std::string(40, 'b'));
    invalid("/buttons/1/ir/uncertainty", "");
    invalid("/buttons/1/ir/uncertainty", true);
    invalid("/buttons/1/ir/allowed", true);
    invalid("/buttons/2/ir_allowed", true);
    doc["buttons"][2]["ir"] = {{"button", "LOUDER"}};
    doc["buttons"][3]["ir"] = {{"button", "QUIETER"}, {"uncertainty", "From an earlier handset."}};
    auto preview = doc;
    describeBindings(preview);
    check(preview["buttons"][1]["ir_allowed"] == true && preview["buttons"][2]["ir_allowed"] == false &&
              preview["buttons"][3]["ir_allowed"] == false,
          "Describe guarded and disabled references without enabling IR");
    const auto guarded = parse(doc);
    for (const auto& index : {2, 3}) {
        const auto& button = guarded.buttons[index];
        choice["ir"]["commands"][button.id] = "verified";
        check(route(choice, button, false).transport == Transport::None,
              "A reference and a learned name cannot bypass a guard");
    }
    for (const auto* name : {"ip", "ir"}) {
        auto bad = doc;
        bad.erase(name);
        reject([&] { parse(bad); });
    }
    auto installed = doc;
    bindSelection(installed, "tv", choice);
    check(!installed.contains("ip") && !installed["buttons"][1].contains("ip") &&
              parse(installed).buttons[1].value == "select",
          "Compile IP into an installed checked action");
    check(!installed.contains("ir"), "Leave catalog metadata out of the installed pack");
    for (const auto& button : installed.at("buttons"))
        check(!button.contains("ir") && !button.contains("ir_allowed"), "Source data leaked into the pack");
    choice["overrides"]["ok"] = {{"unavailable", "disabled"}};
    preview = doc;
    bindSelection(preview, "tv", choice, BindingView::Preview);
    const auto& overridden = preview["buttons"][1];
    check(!overridden.contains("ip") && !overridden.contains("ir") && !overridden.contains("ir_allowed"),
          "An overridden button cannot be a catalog match");
    bindSelection(doc, "tv", choice);
    check(!ok.contains("ip") && !ok.contains("ir") && parse(doc).buttons[1].action == Action::Unavailable,
          "An override must not inherit the previous command or IR source");
}

void testPolygons() {
    auto doc = sample();
    auto& shape = doc["buttons"][1]["polygon"];
    auto invalid = [&](const Json& vertices) {
        shape = vertices;
#ifdef PROFILE_TEST_ADAPTER
        regions_check::bad(doc);
#endif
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
#ifdef PUCK_TEST_ARTWORK
        std::ifstream face(folder.path() / "face.svg", std::ios::binary);
        std::string svg(std::istreambuf_iterator<char>{face}, {});
        auto preview = doc;
        auto picture = svg;
#ifdef PROFILE_TEST_ADAPTER
        regions_check::stock_cases(doc, svg);
#endif
        check(prepareArtwork(preview, picture, Json::array()) && preview["buttons"] == doc["buttons"] &&
                  parse(preview).image.height < p.image.height,
              "Fit the footer without moving any keys");
        check(!prepareArtwork(preview, picture, Json::array()), "Footer fitting should be idempotent");
        const auto fitted = parse(preview).image.height;
        if (p.id == "lg-mr23gn-us" || p.id == "panasonic-n2qayb001206") {
            auto map = doc;
            auto drawing = svg;
            check(prepareArtwork(map, drawing, {"numeric_keypad"}), "Missing number keys");
            const auto shortened = parse(map);
            if (p.id == "lg-mr23gn-us") {
                check(shortened.image.height == fitted - 333 &&
                          drawing.find("viewBox=\"0 0 480 1648\"") != drawing.npos &&
                          drawing.find("translate(0 -333)") != drawing.npos &&
                          drawing.find("y=\"1493\"") != drawing.npos &&
                          drawing.find("y=\"1555\"") != drawing.npos &&
                          drawing.find("y=\"1596\"") != drawing.npos,
                      "Collapse the three empty rows on the LG");
                auto key = shortened.hit(108, 231);
                check(key && key->id == "guide", "Guide should now occupy the old 1 key");
                key = shortened.hit(173, 113);
                check(key && key->id == "power", "Power should stay put");
            } else {
                check(shortened.image.height == fitted, "Side keys must keep the numeric rows");
            }
        }
        const bool hidden = prepareArtwork(preview, picture, {"app_shortcut"});
        const auto filtered = parse(preview);
        check(hidden == (filtered.buttons.size() < p.buttons.size()), "Artwork and map must change together");
        if (hidden) {
            check(picture.find("key-netflix") == picture.npos && picture.find("NETFLIX") == picture.npos,
                  "Filtered face retained shortcut or caption");
            check(!prepareArtwork(preview, picture, {"app_shortcut"}), "Filtering should be idempotent");
        }
        auto invalid = svg;
        invalid.replace(invalid.find("viewBox"), 7, "badView");
        reject([&] { prepareArtwork(doc, invalid, Json::array()); });
        for (const auto* item :
             {"<image/>", "<script/>", "<g onload='run'/>", "<g onLoad='run'/>", "<g fill='url(elsewhere)'/>",
              "<style>.a{fill:u<!--split-->rl(elsewhere)}</style>"}) {
            invalid = svg;
            invalid.insert(invalid.find("</svg>"), item);
            reject([&] { prepareArtwork(doc, invalid, {"app_shortcut"}); });
        }
#endif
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
    choice["hide_tags"] = Json::array();
    validate();
    choice["hide_tags"] = {"app_shortcut", "voice"};
    validate();
    const auto saved = choice;
    for (const auto& field : {"/hide_tags", "/mode", "/ir/destination", "/ir/device", "/ir/commands/up"}) {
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
#ifdef PUCK_TEST_ARTWORK
        testVisibility();
#endif
        testProtocolBindings();
        testPolygons();
        testSchema();
        testSelection();
        testRoutes();
        testTvInput();
        testTvWheelAndCaptions();
        testShieldKeys();
        testReceiverControls();
        testIllustrations();
#ifdef PROFILE_TEST_ADAPTER
        regions_check::finish();
#endif
    } catch (const std::exception& e) {
        std::cerr << e.what() << '\n';
        return 1;
    }
}
