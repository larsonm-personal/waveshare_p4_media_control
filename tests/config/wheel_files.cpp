#include "wheel_files.h"
#include <scene_config.h>
#include <page_config.h>
#include <puck_documents.hpp>
#include <tests/tap_reference.h>
#include <nlohmann/json.hpp>
#include <algorithm>
#include <stdexcept>
#include <iostream>

namespace {
using namespace wheel_files;
void require(bool ok) {
    if (!ok)
        throw std::runtime_error("Unexpected wheel file result");
}
void reject(Files files, size_t index, const std::string& value, const std::string& path = {}) {
    files[index] = value;
    try {
        read(files);
    } catch (const std::exception& e) {
        if (std::string(e.what()).find(path) == std::string::npos)
            throw;
        return;
    }
    throw std::runtime_error("Accepted invalid file");
}

void rejectPages(const Files& files, const std::string& value, const std::string& path = {}) {
    const auto wheel = read(files);
    try {
        withSection(wheel, "pages", value);
    } catch (const std::exception& e) {
        if (std::string(e.what()).find(path) == std::string::npos)
            throw;
        return;
    }
    throw std::runtime_error("Accepted invalid page edit");
}

void assetPolicy() {
    puck::abi::Documents reader;
    std::string pack(24, 0);
    pack.replace(4, 4, "RMT2");
    pack.append("TV-PACK");
    auto word = [&](size_t at, uint32_t n) {
        for (unsigned i = 0; i < 4; ++i)
            pack[at + i] = char(n >> (8 * i));
    };
    word(0, uint32_t(pack.size() - 4));
    word(12, 7);
    Json selected = {{"tv", {{"profile", "tv-1"}, {"revision", 2}}}};
    const std::string digest(64, 'b');
    Json facts = {{"device", "tv"},   {"id", "tv-1"},     {"revision", 2},     {"width", 300},
                  {"height", 600},    {"buttons", 17},    {"map_bytes", 1024}, {"svg_bytes", 3500},
                  {"digest", digest}, {"drawing", digest}};
    int calls{};
    auto inspect = [&](std::string_view record) {
        require(record == "TV-PACK");
        ++calls;
        return facts;
    };
    auto plan = reader.assets(pack, selected, 11, 11, inspect);
    require(plan.roles == 2 && plan.generation == 12 && plan.bytes == pack.size() && calls == 1);
    auto bad = [&](uint64_t expected = 11) {
        try {
            reader.assets(pack, selected, 11, expected, inspect);
        } catch (const std::invalid_argument&) {
            return;
        }
        throw std::runtime_error("Accepted invalid remote pack");
    };
    bad(10);
    word(12, 8);
    bad();
    word(12, 6);
    bad();
    word(12, 0xFFFFFFFFu);
    bad();
    word(12, 7);
    pack[4] = '?';
    bad();
    pack[4] = 'R';
    word(0, 3);
    bad();
    require(calls == 1);
    word(0, uint32_t(pack.size() - 4));
    word(12, 0);
    word(8, 7);
    bad(); // Right bytes, wrong physical slot.
    word(8, 0);
    word(12, 7);
    const auto original = facts;
    const auto invalid = Json::object({{"device", "receiver"},
                                       {"id", "other"},
                                       {"revision", 3},
                                       {"width", 0},
                                       {"height", 8193},
                                       {"buttons", 0},
                                       {"map_bytes", 65537},
                                       {"svg_bytes", 131073},
                                       {"drawing", std::string(64, 'c')}});
    for (const auto& [field, value] : invalid.items()) {
        facts[field] = value;
        bad();
        facts = original;
    }
    selected = Json::object();
    bad();
    pack.resize(24);
    word(0, 20);
    word(12, 0);
    require(reader.assets(pack, selected, 12, 12, inspect).roles == 0);
}

void documentPolicy(const Json& defaults) {
    static_assert(std::size(pairs) == 23 && PK_LIMIT_DOCUMENT_FILE == maxFile &&
                  PK_LIMIT_DOCUMENT_RECORD == maxRecord);
    puck::abi::Documents reader;
    auto files = render(defaults);
    for (const bool templates : {true, false}) {
        Json sections;
        auto rendered = render(defaults, templates);
        for (size_t i = 0; i < rendered.size(); ++i) {
            auto part = reader.load(rendered[i]);
            require(reader.render(i, part, templates) == rendered[i]);
            pairs[i].add(sections, std::move(part));
        }
        require(sections == split(defaults));
    }
    auto expanded = Json::array();
    for (int i = 0; i < 1600; ++i)
        expanded.push_back(i % 10);
    auto compact = reader.render(3, expanded, false);
    require(compact.size() <= maxFile && reader.load(compact) == expanded);
    for (size_t i : {0u, 3u}) {
        try {
            reader.render(i, i ? Json(std::string(maxFile, 'x')) : expanded, false);
            require(false);
        } catch (const std::length_error&) {
        }
    }
    reader.check(R"([{"key":"SPAce","mods":["shift","Alt"],"bind":"play"}])", PK_SECTION_SHORTCUTS);
    const auto wheel = defaults.dump();
    require(reader.load(wheel, false, PK_SECTION_WHEEL) == defaults);
    auto padded = [](std::string s, size_t bytes) {
        require(s.size() <= bytes);
        return s.append(bytes - s.size(), ' ');
    };
    reader.check(padded(wheel, maxRecord), PK_SECTION_WHEEL);
    const uint64_t base = UINT64_C(0x123456789);
    const auto originalSections = split(defaults);
    for (const auto& [name, part] : originalSections.items()) {
        auto edit = padded(part.dump(), name == "pages" ? maxRecord : maxFile);
        require(reader.replace(defaults, name, edit, base, base) == defaults);
        require(reader.result().base == base && !reader.result().changes);
        try {
            reader.replace(defaults, name, edit + " ", base, base);
            require(false);
        } catch (const std::length_error&) {
        }
        try {
            reader.replace(defaults, name, "[", base, base + 1);
            require(false);
        } catch (const std::invalid_argument&) {
            require(reader.result().diagnostic == PK_DIAGNOSTIC_STALE && !reader.result().records &&
                    !reader.result().changes);
        }
    }
    auto changed = defaults;
    changed["volume_ceiling_db"] = -34.5;
    changed["display"]["show_video"] = !changed.at("display").at("show_video").get<bool>();
    require(reader.changes(defaults, changed, base, base) == "display, room");
    require(reader.result().changes == (PK_DOCUMENT_CHANGE_DISPLAY | PK_DOCUMENT_CHANGE_ROOM));
    try {
        reader.changes(defaults, changed, base, base + 1);
        require(false);
    } catch (const std::invalid_argument&) {
        require(reader.result().diagnostic == PK_DIAGNOSTIC_STALE);
    }
    reader.check(padded(files[0], maxFile), PK_SECTION_DISPLAY);
    for (auto section : {PK_SECTION_DISPLAY, PK_SECTION_WHEEL}) {
        try {
            if (section == PK_SECTION_WHEEL)
                reader.check(padded(wheel, maxRecord + 1), section);
            else
                reader.check(padded(files[0], maxFile + 1), section);
            require(false);
        } catch (const std::length_error&) {
        }
    }
    reader.check(R"({"elapsed_time":true})", PK_SECTION_OPTIONS);
    auto compare = [&](const char* path, Json value, bool accepted = false) {
        auto parts = split(defaults);
        parts[Json::json_pointer(path)] = std::move(value);
        bool display = std::string_view(path).substr(0, 8) == "/display";
        const auto* key = display ? "display" : "room";
        auto input = parts.at(key).dump();
        auto error = [](auto read) {
            try {
                read();
            } catch (const std::exception& e) {
                return std::string(e.what());
            }
            return std::string{};
        };
        auto native = error([&] { withSection(defaults, key, input); });
        auto candidate = error([&] { reader.check(input, display ? PK_SECTION_DISPLAY : PK_SECTION_ROOM); });
        if (native.empty() != accepted || candidate != native)
            throw std::runtime_error(std::string(path) + " mismatched diagnostics [" + native + "] [" +
                                     candidate + "]");
    };
    compare("/display/show_video", 1);
    compare("/display/remote_min_button_px", 466, true);
    compare("/display/remote_min_button_px", 467);
    compare("/display/dark_after_seconds", 0);
    compare("/display/deep_sleep_after_minutes", 1441);
    compare("/display/dark_after_seconds", 3600, true);
    compare("/display/theme/fonts/readout", 48.0);
    compare("/display/theme/fonts/scene", 26);
    compare("/display/theme/colors/button", "#a0F310", true);
    compare("/display/theme/colors/text", "#333");
    compare("/display/theme/colors/other", "#123456");
    compare("/display/theme/button_radius", 28);
    compare("/display/theme/progress_height", 1);
    compare("/display/unknown", false);
    compare("/room/wifi", Json::object());
    compare("/room/scene_worker/timeout_ms", 124);
    compare("/room/scene_worker/max_attempts", 20, true);
    compare("/room/scene_worker/max_attempts", 21);
    compare("/room/volume_ceiling_db", -79.5, true);
    compare("/room/volume_ceiling_db", -80);
    compare("/room/volume_ceiling_db", -40.25);
    compare("/room/volume_ceiling_db", "-40");
    compare("/room/demo/volume/max_db", -80);
    compare("/room/demo/volume/min_db", -42.25);
    compare("/room/demo/volume/max_db", -1.5, true);
}
void handsetPicker(Json wheel) {
    const auto files = render(wheel);
    auto& pages = wheel["pages"];
    auto& picker = pages["handsets"];
    auto& home = pages["home"]["full_remote"];
    require(home == Json{{"action", "page.open"}, {"page", "handsets"}});
    const auto shield = picker["bottom_right"];
    home = shield;
    pages["shortcuts"] =
        Json::parse(R"([{"key":"h","mods":["ctrl"],"bind":{"action":"handset.open","role":"tv"}}])");
    picker["roles"]["shield"] = {{"label", "Streamer"}, {"icon", "video"}};
    picker["captions"]["back"] = "Done";
    picker["top_left"] = shield;
    picker["bottom_left"] = picker["bottom_right"] = "none";
    picker["regions"]["top_left"]["angle"] = {180, 0};
    picker["regions"]["top_right"]["angle"] = {0, 180};
    const auto checked = withSection(wheel, "pages", pages.dump());
    require(checked == wheel && read(render(checked)) == checked);
    const auto bindings = dial(checked).pages;
    require(bindings.home.fullRemote == puck::Key::shieldHandset);
    require(bindings.handsets.tiles[0] == puck::Key::shieldHandset);
    require(bindings.content().handsets.back == "Done");

    for (const auto& bad : {Json("none"), Json("mute"), shield}) {
        auto invalid = pages;
        invalid["handsets"]["center"] = bad;
        rejectPages(files, invalid.dump(), "pages.handsets.center");
    }
    auto rejectPicker = [&](const char* field, const Json& value) {
        auto invalid = pages;
        invalid["handsets"][field] = value;
        rejectPages(files, invalid.dump(), "pages.handsets");
    };
    rejectPicker("top_left", picker["top_right"]);
    rejectPicker("top_left", {{"action", "handset.open"}, {"role", "unknown"}});
    rejectPicker("top_left", {{"action", "handset.open"}, {"role", "tv"}, {"key", "home"}});
    rejectPicker("roles", Json::parse(R"({"tv":{"label":"LG","icon":"unknown"}})"));
    rejectPicker("regions", Json::parse(R"({"top_right":{"angle":[0,290]}})"));
    home["role"] = "missing";
    rejectPages(files, pages.dump(), "pages.home.full_remote.role");
}

void handsetBindings(Json wheel) {
    const auto files = render(wheel);
    auto& pages = wheel["pages"];
    const Json heart{{"action", "handset.press"}, {"role", "tv"}, {"button", "heart"}};
    pages["home"]["right"] = heart;
    pages["shortcuts"] = Json::parse(R"([{"key":"h","mods":["ctrl"],"bind":"mute"}])");
    pages["shortcuts"][0]["bind"] = heart;
    const auto checked = withSection(wheel, "pages", pages.dump());
    require(checked == wheel && read(render(checked)) == checked);
    const auto saved = dial(checked);
    require(saved.pages.home.ring[1] == puck::Key::equipmentRight);
    require(std::get<page_config::HandsetPress>(saved.buttons[1]).button == "heart");
    require(std::get<page_config::HandsetPress>(saved.shortcuts.front().bind).role == "tv");

    auto invalid = pages;
    invalid["home"]["center"] = heart;
    rejectPages(files, invalid.dump(), "pages.home.center");
    for (const auto& edit : Json::parse(R"([{"role":"lg"},{"button":""},{"button":"Home"},
                                             {"button":1},{"button":"a/b"},{"x":3},{"button":null}])")) {
        auto bad = heart;
        bad.merge_patch(edit);
        pages["home"]["right"] = bad;
        rejectPages(files, pages.dump(), "pages.home.right");
        pages["home"]["right"] = heart;
        pages["shortcuts"][0]["bind"] = bad;
        rejectPages(files, pages.dump(), "pages.shortcuts");
        pages["shortcuts"][0]["bind"] = heart;
    }
}

void handsetViewer(Json wheel) {
    const auto files = render(wheel);
    auto& pages = wheel["pages"];
    auto& viewer = pages["handset"];
    std::swap(viewer["left"], viewer["right"]);
    viewer["captions"]["back"] = "Done";
    viewer["regions"]["header_height"] = 120;
    viewer["regions"]["track"] = {{"center", {-200, 0}}, {"size", {10, 180}}};
    const auto checked = withSection(wheel, "pages", pages.dump());
    require(checked == wheel && read(render(checked)) == checked);
    const auto bindings = dial(checked).pages;
    require(bindings.handset.left == puck::Key::handsetZoom && bindings.handset.right == puck::Key::pageBack);
    const auto& layout = bindings.content().handset;
    require(layout.back == "Done" && layout.headerHeight == 120 && layout.track.x == -200);

    const auto valid = viewer;
    for (const auto& patch : Json::parse(R"([
        {"right":null}, {"right":"none"}, {"right":{"action":"handset.zoom"}},
        {"left":{"action":"page.back"}}, {"left":{"action":"player.home"}},
        {"regions":{"left":{"center":[90,-156]}}}, {"regions":{"header_height":90}},
        {"regions":{"track":{"center":[0,0]}}}, {"regions":{"track":{"size":[8,300]}}},
        {"regions":{"feedback":{"center":[0,-120]}}}, {"regions":{"feedback":{"center":[-80,0]}}},
        {"readouts":{"title":[50,-156,90]}}, {"regions":{"unknown":0}}
    ])")) {
        viewer = valid;
        viewer.merge_patch(patch);
        rejectPages(files, pages.dump(), "pages.handset");
    }
}

void sceneHomes(Json wheel) {
    using puck::Key;
    const auto original = render(wheel);
    auto& pages = wheel["pages"];
    auto& home = pages["home"];
    auto& overrides = home["by_scene"];
    overrides = Json::parse(R"({
        "shield":{"full_remote":{"action":"handset.open","role":"shield"},"center":"pause"},
        "roku":{"top":{"action":"scene.select","scene":"shield"},"right":"none"}
    })");
    for (Key expected : {Key::scene2, Key::scene3}) {
        const auto checked = withSection(wheel, "pages", pages.dump());
        require(checked == wheel && read(render(checked)) == wheel);
        const auto model = dial(checked);
        const auto& shield = model.byScene.at("shield");
        require(shield.center == Key::pauseOnly && shield.fullRemote == Key::shieldHandset);
        require(shield.ring.empty() && model.pages.home.fullRemote == Key::fullRemote);
        const auto* roku = model.findHome("roku");
        require(std::get<page_config::SceneLink>(model.buttonAt(0, roku)).key == expected);
        require(std::get<Key>(model.buttonAt(1, roku)) == Key::none);
        require(std::get<Key>(model.buttonAt(2, roku)) == Key::scenes);
        std::reverse(wheel["scenes"].begin(), wheel["scenes"].end());
    }
    auto scenes = wheel.at("scenes");
    scenes.erase(2);
    reject(render(wheel), 1, scenes.dump(), "pages.home.by_scene.roku");

    for (const auto& bad : Json::parse(R"([
        null, {"gone":{}}, {"shield":[]}, {"shield":{"bottom":"none"}},
        {"shield":{"regions":{}}}, {"shield":{"center":"mute"}},
        {"shield":{"full_remote":"pause"}}, {"shield":{"right":{"action":"scene.select","scene":"gone"}}},
        {"shield":{"left":{"device":"home_assistant","action":"switch","target":"sub_a","value":"off"}}}
    ])")) {
        overrides = bad;
        rejectPages(original, pages.dump(), "pages.home.by_scene");
    }
    overrides = Json::parse(
        R"({"shield":{"top":{"label":"Private","ir":{"carrier_hz":38000,"timings_us":[1,-2,3]}}}})");
    rejectPages(original, pages.dump(), "private IR");
    // Only the override activates the second overlapping wedge.
    home["right"] = "none";
    home["regions"]["right"] = home["regions"]["top"];
    overrides = {{"shield", {{"right", "next"}}}};
    rejectPages(original, pages.dump(), "pages.home.by_scene.shield.regions.right");
}

void homeRegions(Json wheel) {
    const auto files = render(wheel);
    auto& pages = wheel["pages"];
    auto& regions = pages["home"]["regions"];
    const auto defaults = regions;
    regions = {{"top", {{"angle", {320, 30}}}}};
    auto expected = defaults;
    expected["top"]["angle"] = {320, 30};
    require(page_config::write(page_config::read(pages))["home"]["regions"] == expected);

    regions = defaults;
    regions["center"]["radius"] = 145;
    for (const auto* slot : puck::homeSlots)
        regions[slot]["radius"] = {145, 218};
    require(page_config::write(page_config::read(pages)) == pages);
    require(dial(read(render(wheel))).pages.home.regions.center == 145);

    for (const auto& bad : Json::parse(R"([
        null, {"side":{}}, {"center":{"radius":120}}, {"center":{"radius":145}},
        {"top":{"angle":[315,46]}}, {"right":{"angle":[0,100]}}, {"left":{"angle":[225,316]}},
        {"top":{"angle":[0,0]}}, {"top":{"angle":[-10,30]}}, {"top":{"angle":[315,360]}},
        {"top":{"angle":[350,10]}}, {"top":{"angle":[330,20.5]}}, {"top":{"angles":[320,30]}},
        {"top":{"radius":[137]}}, {"top":{"radius":[137,234]}}, {"top":{"radius":[200,220]}}
    ])")) {
        regions = bad;
        rejectPages(files, pages.dump(), "pages.home.regions");
    }
}

void timeoutChoices(Json wheel) {
    const auto files = render(wheel);
    auto& page = wheel["pages"]["settings"];
    const auto original = page;
    page["screen_seconds"] = {1, 90, 3600};
    page["sleep_minutes"] = {1, 4, 1440};
    require(withSection(wheel, "pages", wheel["pages"].dump()) == wheel);
    require(read(render(wheel)) == wheel);
    const auto model = dial(wheel);
    require(model.pages.content().settings.screenSeconds[1] == 90);
    require(model.pages.content().settings.sleepMinutes[1] == 4);
    require(model.settings.darkAfter == 60000 && model.settings.sleepAfter == 14400000);
    page.erase("screen_seconds");
    page.erase("sleep_minutes");
    require(read(render(wheel)).at("pages").at("settings") == original);
    for (const char* field : {"screen_seconds", "sleep_minutes"}) {
        for (const auto& bad : Json::parse(R"([[], 90, null, [0], [1.5], ["1"], [-1], [30,30], [2,1]])")) {
            page[field] = bad;
            rejectPages(files, wheel.at("pages").dump(), std::string("pages.settings.") + field);
        }
        page[field] = {std::string(field) == "screen_seconds" ? 3601 : 1441};
        rejectPages(files, wheel.at("pages").dump(), std::string("pages.settings.") + field);
        page = original;
    }
}

void menuLayouts(Json wheel) {
    using puck::Key;
    const auto files = render(wheel);
    auto& pages = wheel["pages"];
    auto trimmed = pages;
    trimmed.erase("menus");
    trimmed["settings"].erase("sections");
    require(page_config::write(page_config::read(trimmed)) == pages);

    pages["settings"]["sections"] = {"pairing.open", "display.rows", "network.open", "defaults.review"};
    pages["settings"]["captions"]["network"] = "Wi-Fi info";
    pages["menus"][1]["back"] = "menu.close";
    pages["menus"][1]["row"] = "none";
    const auto expected = pages;
    std::swap(pages["menus"][1], pages["menus"][4]);
    require(page_config::write(page_config::read(pages)) == expected);
    const auto model = dial(read(render(wheel)));
    const auto& ir = model.pages.menus[static_cast<size_t>(puck::MenuSource::ir)];
    require(!ir.select && ir.back == Key::closeMenu);
    require(model.pages.settings.sections[0] == Key::pairEquipment &&
            model.pages.settings.sections[2] == Key::networkInfo &&
            model.pages.settings.sections[4] == Key::none);

    for (const char* section : {"pairing.open", "volume ring", "unknown"}) {
        auto bad = pages;
        bad["settings"]["sections"][1] = section;
        rejectPages(files, bad.dump(), "pages.settings.sections[1]");
    }
    const auto invalid = [&](const char* field, const char* action) {
        auto bad = pages;
        bad["menus"][2][field] = action;
        rejectPages(files, bad.dump(), std::string("pages.menus[2].") + field);
    };
    invalid("source", "switches");
    invalid("source", "unknown");
    invalid("row", "display.save");
    invalid("row", "approve");
    rejectPages(files, R"({"maintenance":{"review":[]}})", "Unknown page");
    rejectPages(files, R"({"shortcuts":[{"mods":["ctrl"],"key":"a","bind":"approve"}]})");
    invalid("back", "none");
}

void fixedPages(Json wheel) {
    const auto files = render(wheel);
    auto& pages = wheel["pages"];
    auto& tiles = pages["scenes"]["regions"];
    tiles["top_left"] = {{"radius", {88, 220}}, {"angle", {255, 313}}};
    tiles["bottom_left"]["angle"] = {196, 250};
    tiles["bottom"]["size"] = {160, 54};
    pages["scenes"]["retry"] = "none";
    pages["scenes"]["cancel"] = "none";
    auto& receiver = pages["receiver"];
    std::swap(receiver["left"], receiver["bottom"]);
    receiver["regions"]["right"]["angle"] = {50, 120};
    std::swap(pages["remote"]["left"], pages["remote"]["right"]);
    pages["remote"]["active"] = "none";
    pages["step"]["arm"] = "none";
    pages["observer"]["regions"]["bottom"]["center"] = {0, 172};
    pages["observer"]["bottom"] = "none";
    require(page_config::write(page_config::read(pages)) == pages);
    const auto roundTrip = read(render(wheel));
    require(roundTrip == wheel && withSection(wheel, "pages", pages.dump()) == wheel);
    const auto b = dial(roundTrip).pages;
    using puck::Key;
    require(b.scenes.retry == Key::none && b.scenes.cancel == Key::none &&
            b.scenes.regions.sectors[0].start == 255 && b.scenes.bottomBar.width == 160);
    require(b.receiver.ring[3] == Key::screenOff && b.receiver.regions.sectors[1].end == 120);
    require(b.remote.left == Key::next && b.remote.active == Key::none && b.step.arm == Key::none);
    require(b.observer.bar.y == 172 && b.observer.bottom == Key::none);

    auto invalid = [&](const char* page, const Json& change) {
        auto candidate = pages;
        candidate[page].merge_patch(change);
        rejectPages(files, candidate.dump(), std::string("pages.") + page);
    };
    invalid("scenes", {{"retry", "all off"}});
    invalid("scenes", {{"cancel", "all off"}});
    invalid("scenes", {{"regions", {{"center", {{"radius", 75}}}}}});
    invalid("scenes", {{"regions", {{"top", {{"center", {0, -90}}}}}}});
    invalid("scenes", {{"regions", {{"top_right", {{"angle", {312, 90}}}}}}});
    invalid("scenes", {{"regions", {{"top_right", {{"angle", {315, 45}}}}}}});
    invalid("receiver", {{"left", "none"}});
    invalid("receiver", {{"top", "louder"}});
    invalid("remote", {{"left", "previous"}});
    invalid("remote", {{"exit", "none"}});
    invalid("remote", {{"active", "use remote"}});
    invalid("step", {{"bottom", "louder"}});
    invalid("step", {{"cancel", "arm step"}});
    invalid("step", {{"regions", {{"right", Json::object()}}}});
    invalid("observer", {{"bottom", "mute"}});
    invalid("observer", {{"regions", {{"bottom", {{"center", {0, 0}}}}}}});
    invalid("playback", {{"buttons", Json::array({"mute"})}});
    // Keep a heavily customized wheel editable without changing the 8 KiB file limit.
    for (char c = 'a'; c <= 'z'; ++c)
        pages["shortcuts"].push_back({{"mods", {"ctrl"}},
                                      {"key", std::string(1, c)},
                                      {"bind", {{"action", "scene.select"}, {"scene", "shield"}}}});
    // Webmin compacts large drafts when indentation alone exceeds its request limit.
    auto draft = pages.dump();
    require(draft.size() > maxFile && draft.size() <= maxRecord);
    draft.resize(maxRecord, ' ');
    require(withSection(wheel, "pages", draft) == wheel);
    rejectPages(files, draft + " ", "too large");
    require(read(render(wheel)) == wheel);
}

void hiddenButtons(Json wheel) {
    using puck::Key;
    auto& pages = wheel["pages"];
    auto& scenes = pages["scenes"];
    scenes["top_left"] = scenes["bottom_right"] = "none";
    scenes["regions"]["bottom_left"]["angle"] = {180, 0};
    scenes["regions"]["top_right"]["angle"] = {0, 180};
    pages["home"]["top"] = "none";
    pages["home"]["regions"]["right"]["angle"] = {315, 135};
    auto& pad = pages["keypad"];
    pad["top_left"] = "none";
    pad["regions"]["up"]["center"] = {-112, -94};
    const auto files = render(wheel);
    const auto saved = read(files);
    require(saved == wheel && withSection(wheel, "pages", pages.dump()) == wheel);
    const auto b = dial(saved).pages;

    // Earlier hidden slots must not intercept the active shape, even after export.
    puck::ui::TapMap taps;
    taps.layout = puck::ui::TapMap::Layout::tiles;
    taps.ring = b.scenes.regions;
    taps.tiles = b.scenes.tiles;
    taps.top = b.scenes.top;
    taps.bottom = b.scenes.bottom;
    taps.center = b.scenes.center;
    require(taps.at(130, 130) == Key::scene3 && taps.at(130, 336) == Key::scene3);
    require(taps.at(336, 130) == Key::scene2 && taps.at(336, 336) == Key::scene2);
    require(taps.at(233, 55) == Key::home && taps.at(233, 411) == Key::settings);
    require(taps.at(233, 233) == Key::off);
    taps = {};
    taps.ring = b.home.regions;
    taps.right = b.home.ring[1];
    require(taps.at(233, 55) == Key::next);
    taps.layout = puck::ui::TapMap::Layout::keypad;
    taps.keypad = b.keypad;
    require(taps.at(121, 139) == Key::none); // Navigation unavailable.
    taps.navigation = true;
    require(taps.at(121, 139) == Key::navUp && taps.at(233, 139) == Key::none);

    auto rejectOverlap = [&](const char* page, const char* slot, const Json& action) {
        auto candidate = pages;
        candidate[page][slot] = action;
        rejectPages(files, candidate.dump(), std::string("pages.") + page + ".regions");
    };
    rejectOverlap("scenes", "top_left", "select scene 1");
    rejectOverlap("scenes", "bottom_right", "select scene 4");
    rejectOverlap("home", "top", "mute");
    rejectOverlap("keypad", "top_left", {{"action", "player.back"}});
}

void contentLayout(Json wheel) {
    using namespace puck;
    auto& pages = wheel["pages"];
    const auto files = render(wheel);
    pages["playback"]["readouts"]["source"] = {-25, -86, 272};
    pages["playback"]["readouts"]["video"] = false;
    pages["playback"]["captions"]["status"] = "Listening";
    auto& list = pages["settings"]["list"];
    list["height"] = 54;
    list["width"] = 320;
    list["y"] = -8;
    list["exit"] = {{"center", {-48, 148}}, {"size", {144, 44}}};
    auto& pairing = pages["menus"].at(static_cast<size_t>(MenuSource::pairing));
    pairing["list"] = list;
    pairing["list"]["exit_label"] = "Leave";
    const auto saved = read(render(wheel));
    require(saved == wheel);
    const auto restored = dial(saved);
    const auto& playback = restored.pages.content().playback;
    require(playback.source.x == -25 && !playback.video.width && playback.status == "Listening");

    Face face;
    face.pages = restored.pages;
    face.view = View::pairing;
    face.choices.rows.resize(6);
    for (auto& row : face.choices.rows)
        row.opens = true;
    face.list = {0, 6, 30};
    const auto taps = ui::menuTaps(face);
    require(face.listLayout().exitLabel == "Leave");
    require(taps.at(233, 411) == Key::none && taps.at(185, 381) == Key::back);
    require(taps.at(233, 116) == Key::none && taps.at(233, 117) == Key::row1);
    require(taps.at(233, 143) == Key::row1 && taps.at(233, 144) == Key::row2);
    require(taps.at(233, 332) == Key::row5 && taps.at(233, 333) == Key::none);
    require(taps.at(393, 190) == Key::none && taps.at(392, 190) == Key::row2);
    require(face.pages.content().menus.front().geometry.height == 60);

    rejectPages(files, R"({"home":{"readouts":{"bad":[0,0,100]}}})", "pages.home.readouts");
    rejectPages(files, R"({"playback":{"readouts":{"source":[0,244,120]}}})", "pages.playback.readouts");
    rejectPages(files, R"({"home":{"readouts":{"audio":[0,0.1,120]}}})", "pages.home.readouts");
    rejectPages(files, R"({"home":{"readouts":{"volume":true}}})", "pages.home.readouts");
    rejectPages(files, R"({"settings":{"captions":{"screen":""}}})", "pages.settings.captions");
    rejectPages(files, R"({"settings":{"list":{"height":53}}})", "pages.settings");
    rejectPages(files, R"({"settings":{"list":{"exit":{"center":[0,122]}}}})", "pages.settings");
    rejectPages(files, R"({"settings":{"list":{"exit":{"center":[100,180]}}}})", "pages.settings");
    rejectPages(files, R"({"settings":{"list":{"typo":0}}})", "pages.settings");
    require(withSection(wheel, "pages", pages.dump(1)) == wheel);
    rejectPages(files, std::string(maxRecord + 1, ' '), "too large");
}

void favoritesLayout(Json wheel) {
    using namespace puck;
    auto& pages = wheel["pages"];
    const Json open = {{"action", "page.open"}, {"page", "favorites"}};
    pages["home"]["right"] = open;
    pages["shortcuts"] = Json::array({{{"mods", {"ctrl"}}, {"key", "f"}, {"bind", open}}});
    auto& panel = pages["favorites"];
    panel["captions"]["title"] = "Movie controls";
    panel["top"] = {{"device", "denon"}, {"action", "compression"}, {"choose", true}};
    panel["right"] = {{"action", "handset.press"}, {"role", "tv"}, {"button", "home"}};
    panel["bottom"] = "none";
    panel["left"] = {{"action", "scene.select"}, {"scene", "shield"}};
    panel["regions"]["left"]["angle"] = {160, 315};
    const auto files = render(wheel);
    const auto checked = read(files);
    require(checked == wheel && withSection(wheel, "pages", pages.dump()) == wheel);
    const auto model = dial(checked);
    require(model.pages.home.ring[1] == Key::favorites);
    require(std::get<Key>(model.shortcuts.front().bind) == Key::favorites);
    require(model.pages.content().favorites.title == "Movie controls");
    require(model.pages.favorites.ring ==
            ButtonSet{Key::equipmentTop, Key::equipmentRight, Key::none, Key::scene2});
    require(model.pages.favorites.center == Key::pageBack);
    require(model.pages.favorites.regions.sectors[3].start == 160);
    require(std::get<page_config::HandsetPress>(model.favorites.at(1)).role == "tv");
    for (const auto& bad : Json::parse(R"([
        {"center":null}, {"center":"none"}, {"center":{"action":"player.back"}},
        {"top":{"action":"page.open","page":"favorites"}}, {"right":{"action":"page.open","page":"missing"}},
        {"top":{"device":"home_assistant","action":"activate_scene","target":"unknown"}},
        {"left":{"device":"home_assistant","action":"switch","target":"sub_a","value":"on"}},
        {"left":{"label":"Raw","ir":{"carrier_hz":38000,"timings_us":[500,-500,500]}}},
        {"regions":{"top":{"angle":[315,90]}}}, {"regions":{"center":{"radius":60}}}
    ])")) {
        auto draft = pages;
        draft["favorites"].merge_patch(bad);
        rejectPages(files, draft.dump(), "pages.favorites");
    }
    rejectPages(files, R"({"home":{"right":{"action":"page.open","page":"missing"}}})", "pages.home");
}

void networkLayout(Json wheel) {
    using namespace puck;
    const auto files = render(wheel);
    auto& page = wheel["pages"]["network"];
    page["regions"]["back"] = {{"center", {48, 148}}, {"size", {144, 44}}};
    page["readouts"]["signal"] = {65, -125, 26};
    page["readouts"]["ip"] = false;
    page["captions"]["title"] = "Connection";
    const auto saved = read(render(wheel));
    require(saved == wheel);
    const auto model = dial(saved);
    const auto& nav = model.pages.network;
    const auto& layout = model.pages.content().network;
    require(nav.back == Key::pageBack && nav.bar.x == 48 && nav.bar.y == 148 && nav.bar.width == 144);
    require(layout.signal.x == 65 && !layout.ip.width && layout.title == "Connection");
    require(model.pages.content().settings.geometry.exit.x == 0);

    rejectPages(files, R"({"network":{"back":"none"}})", "pages.network");
    rejectPages(files, R"({"network":{"back":{"action":"network.open"}}})", "pages.network");
    rejectPages(files, R"({"network":{"regions":{"back":{"center":[130,178]}}}})", "pages.network");
    rejectPages(files, R"({"network":{"readouts":{"signal":[0,0,6]}}})", "pages.network");
    rejectPages(files, R"({"network":{"captions":{"ssid":"Fake"}}})", "pages.network");
    rejectPages(files, R"({"network":{"webmin":"https://example.com"}})", "pages.network");
}

void keypadRegions(Json wheel) {
    const auto files = render(wheel);
    auto& pages = wheel["pages"];
    auto& pad = pages["keypad"];
    auto& regions = pad["regions"];
    std::swap(pad["up"], pad["left"]);
    regions["top_right"] = {{"radius", 35}, {"center", {159, -94}}};
    regions["done"]["size"] = {160, 50};
    pad["transport"] = "pause";
    require(page_config::write(page_config::read(pages)) == pages);
    const auto saved = dial(read(render(wheel))).pages.keypad;
    require(saved.regions.done.width == 160 && saved.regions.circles[2].x == 159);
    require(saved.keys[1] == puck::Key::navLeft && saved.transport == puck::Key::pauseOnly);
    for (const auto& bad : Json::parse(R"([
        {"up":{"center":[0,0]}}, {"up":{"center":[0,-130]}}, {"top_right":{"center":[205,-120]}},
        {"top_left":{"radius":20}}, {"up":{"size":[32,50]}}, {"done":{"center":[0,178]}},
        {"done":{"size":[155,50]}}, {"transport":{"center":[0,210]}},{"typo":{}}
    ])")) {
        regions = bad;
        rejectPages(files, pages.dump(), "pages.keypad.regions");
    }
}

void pageLinks(Json wheel) {
    using puck::Key;
    auto& pages = wheel["pages"];
    const Json shield = {{"action", "scene.select"}, {"scene", "shield"}};
    pages["home"]["top"] = shield;
    auto& tiles = pages["scenes"];
    tiles["top_right"] = shield;
    tiles["bottom_left"] = {{"action", "scene.select"}, {"scene", "roku"}};
    pages["settings"]["bottom"] = {{"action", "page.back"}};
    pages["keypad"]["done"] = {{"action", "page.back"}};
    pages["shortcuts"] = Json::array({{{"mods", {"ctrl"}}, {"key", "1"}, {"bind", shield}}});
    for (Key expected : {Key::scene2, Key::scene3}) {
        const auto saved = read(render(wheel));
        const auto model = dial(saved);
        require(saved.at("pages") == pages);
        require(model.pages.home.ring[0] == expected);
        require(model.pages.scenes.tiles[1] == expected);
        require(model.pages.scenes.tiles[0] == Key::scene1); // A numbered tile still follows list order.
        require(std::get<page_config::SceneLink>(model.shortcuts.front().bind).key == expected);
        require(model.pages.keypad.done == Key::pageBack && model.pages.settings.bottom == Key::pageBack);
        std::reverse(wheel["scenes"].begin(), wheel["scenes"].end());
    }
    const auto files = render(wheel);
    const auto choices = page_config::choices(sim::sceneIds(wheel.at("scenes")));
    for (const auto* name : puck::ui::tileSlots) {
        const auto& options = choices.at("scenes").at(name);
        require(std::count(options.begin(), options.end(), shield) == 1);
    }
    const auto original = tiles;
    tiles["top_right"]["scene"] = "gone";
    rejectPages(files, pages.dump(), "pages.scenes.top_right.scene");
    tiles["top_right"] = {{"action", "page.open"}, {"page", "settings"}};
    rejectPages(files, pages.dump(), "pages.scenes.top_right.action");
    tiles["top_right"] = {{"action", "scene.select"}, {"scene", "shield"}, {"extra", 1}};
    rejectPages(files, pages.dump(), "pages.scenes.top_right.scene");
    tiles["top_right"] = shield;
    tiles["bottom_left"] = shield;
    rejectPages(files, pages.dump(), "pages.scenes.bottom_left and pages.scenes.top_right");
    tiles["bottom_left"] = "select scene 2";
    rejectPages(files, pages.dump(), "pages.scenes.bottom_left and pages.scenes.top_right");
    tiles = original;
    pages["home"]["top"]["scene"] = "gone";
    rejectPages(files, pages.dump(), "pages.home.top.scene");
    pages["home"]["top"] = {{"action", "page.open"}, {"page", "unknown"}};
    rejectPages(files, pages.dump(), "pages.home.top.page");
    pages["home"]["top"] = "mute";
    pages["shortcuts"][0]["bind"]["scene"] = "gone";
    rejectPages(files, pages.dump(), "pages.shortcuts[0].bind.scene");
    pages["shortcuts"] = Json::array();
    pages["keypad"]["done"] = {{"action", "player.home"}};
    rejectPages(files, pages.dump(), "pages.keypad.done");
    pages["keypad"]["done"] = {{"action", "page.back"}, {"page", "home"}};
    rejectPages(files, pages.dump(), "pages.keypad.done");
}

void shortcuts(Json wheel) {
    auto& pages = wheel["pages"];
    require(pages.at("shortcuts").empty());
    pages.erase("shortcuts");
    require(page_config::read(pages).shortcuts.empty());
    auto& items = pages["shortcuts"];
    items = Json::parse(R"([
        {"mods":["ctrl"],"key":"1","bind":{"device":"denon","action":"compression","value":"medium"}},
        {"mods":["ctrl"],"key":"pad_1","bind":"play/pause"},
        {"mods":["alt","shift"],"key":"comma","bind":{"action":"page.open","page":"scenes"}}
    ])");
    const auto files = render(wheel);
    const auto saved = read(files);
    require(saved == wheel && read(render(saved)) == saved);
    const auto model = dial(saved);
    require(model.shortcuts.size() == 3);
    const auto& pad = model.shortcuts.at(1);
    require(pad.trigger == page_config::Trigger{0x59, true, false} &&
            std::get<puck::Key>(pad.bind) == model.pages.home.center);
    auto invalid = [&](const char* field, const Json& value, const std::string& path) {
        auto candidate = pages;
        candidate["shortcuts"][0][field] = value;
        rejectPages(files, candidate.dump(), "pages.shortcuts[0]" + path);
    };
    invalid("mods", Json::array(), ".mods");
    invalid("mods", {"shift"}, ".mods");
    invalid("mods", {"ctrl", "alt"}, ".mods");
    invalid("mods", {"ctrl", "CTRL"}, ".mods");
    invalid("mods", {"meta"}, ".mods");
    invalid("key", "ctrl", ".key");
    invalid("key", "ctrl+1", ".key");
    invalid("bind", "none", ".bind");
    invalid("bind", {{"device", "denon"}, {"action", "compression"}, {"value", "max"}}, ".bind.value");
    invalid("bind",
            {{"device", "home_assistant"}, {"action", "switch"}, {"target", "sub_a"}, {"value", "off"}},
            ".bind.target");
    items.push_back({{"mods", {"SHIFT", "Alt"}}, {"key", "Comma"}, {"bind", "mute"}});
    rejectPages(files, pages.dump(), "pages.shortcuts[2] and pages.shortcuts[3]");
}

void accessoryButtons(Json wheel) {
    wheel["switches"]["lamp"] = {{"label", "Reading lamp"}, {"via", "home_assistant"}};
    auto& button = wheel["pages"]["home"]["right"];
    button = {{"device", "home_assistant"}, {"action", "switch"}, {"target", "lamp"}, {"value", "on"}};
    const auto files = render(wheel);
    const auto model = dial(read(files));
    const auto& action = std::get<equipment_button::Accessory>(model.equipmentAt(1)->command);
    require(action.target == "lamp" && action.on && model.pages.home.labels[1] == "lamp On");
    require(page_config::write(page_config::read(wheel.at("pages"))) == wheel.at("pages"));

    button["value"] = "toggle";
    rejectPages(files, wheel.at("pages").dump(), "pages.home.right.value");
    button["value"] = "on";
    button["entity_id"] = "light.private";
    rejectPages(files, wheel.at("pages").dump(), "pages.home.right.entity_id");
    // Adding a startup delay later must invalidate an existing button, even
    // when the outlet is absent from the explicit shutdown guard.
    button.erase("entity_id");
    wheel["subscenes"]["audio_on"]["set"]["lamp"] = "on";
    reject(files, 2, render(wheel)[2], "pages.home.right.target");
}

void lightingButtons(Json wheel) {
    wheel["lighting_scenes"]["movie_lights"] = {{"label", "Movie lights"}};
    auto& button = wheel["pages"]["home"]["right"];
    button = {{"device", "home_assistant"}, {"action", "activate_scene"}, {"target", "movie_lights"}};
    const auto files = render(wheel);
    const auto model = dial(read(files));
    require(std::get<equipment_button::LightingScene>(model.equipmentAt(1)->command).target ==
            "movie_lights");
    require(page_config::write(page_config::read(wheel.at("pages"))) == wheel.at("pages"));
    for (const auto value : {"off", "on"}) {
        button["value"] = value;
        rejectPages(files, wheel.at("pages").dump(), "pages.home.right.value");
    }
    button.erase("value");
    for (const auto target : {"missing", "sub_a", "scene.private"}) {
        button["target"] = target;
        rejectPages(files, wheel.at("pages").dump(), "pages.home.right.target");
    }
    wheel["lighting_scenes"]["sub_a"] = {{"label", "Alias"}};
    reject(files, 2, render(wheel)[2], "lighting_scenes.sub_a");
}

void equipmentButtons(const Json& defaults, const Json& choices) {
    const Json medium = {{"device", "denon"}, {"action", "compression"}, {"value", "medium"}};
    auto pages = defaults.at("pages");
    auto& home = pages["home"];
    home["top"] = {{"device", "denon"}, {"action", "compression"}, {"choose", true}};
    home["right"] = medium;
    home["left"] = medium;
    home["left"].update({{"value", "off"}, {"label", "Normal"}});
    const auto definition = page_config::read(pages);
    require(page_config::homeLabel(definition, 1) == "Medium");
    require(page_config::homeLabel(definition, 3) == "Normal");
    require(page_config::write(definition) == pages);

    for (const auto* position : puck::homeSlots) {
        const auto& options = choices.at("home").at(position);
        size_t count = 0;
        for (const auto& option : options) {
            if (!option.contains("device"))
                continue;
            ++count;
            auto layout = pages;
            layout["home"]["top"] = {{"action", "page.open"}, {"page", "scenes"}};
            layout["home"][position] = option;
            require(page_config::write(page_config::read(layout)) == layout);
        }
        require(count == 6);
    }

    const auto saved = withSection(defaults, "pages", "// No paired receiver required\n" + pages.dump());
    const auto files = render(saved);
    require(saved.at("pages") == pages && read(render(saved)) == saved);
    const auto model = dial(saved);
    require(std::holds_alternative<equipment_button::ChooseCompression>(model.equipmentAt(0)->command));
    require(model.pages.home.labels[0] == "DRC");
    require(std::get<denon::Compression>(model.equipmentAt(1)->command) == denon::Compression::medium);
    require(std::get<denon::Compression>(model.equipmentAt(3)->command) == denon::Compression::off);
    require(model.pages.home.labels[1] == "Medium" && model.pages.home.labels[3] == "Normal");

    auto bad = [&](const Json& fields, const char* path) {
        auto candidate = pages;
        candidate["home"]["right"].update(fields);
        rejectPages(files, candidate.dump(), std::string("pages.home.right.") + path);
    };
    bad({{"device", "receiver.example"}}, "device");
    bad({{"action", "compresson"}}, "action");
    bad({{"value", "light"}}, "value");
    bad({{"value", true}}, "value");
    bad({{"label", "  "}}, "label");
    bad({{"target", "other"}}, "target");
    bad({{"choose", true}}, "choose");
    for (const auto& invalid : {Json(false), Json("true"), Json(1)}) {
        auto candidate = pages;
        candidate["home"]["top"]["choose"] = invalid;
        rejectPages(files, candidate.dump(), "pages.home.top.choose");
    }
    for (const auto* position : {"bottom", "center"}) {
        auto candidate = pages;
        candidate["home"][position] = medium;
        rejectPages(files, candidate.dump(), "pages.home");
    }
    home["right"]["ir"] = Json::object();
    rejectPages(files, pages.dump(), "pages.home.right");
}
} // namespace

int main() try {
    const auto& defaults = sim::factorySettings();
    documentPolicy(defaults);
    assetPolicy();
    const auto choices = page_config::choices();
    equipmentButtons(defaults, choices);
    fixedPages(defaults);
    hiddenButtons(defaults);
    menuLayouts(defaults);
    timeoutChoices(defaults);
    keypadRegions(defaults);
    pageLinks(defaults);
    handsetPicker(defaults);
    handsetBindings(defaults);
    handsetViewer(defaults);
    homeRegions(defaults);
    sceneHomes(defaults);
    contentLayout(defaults);
    networkLayout(defaults);
    favoritesLayout(defaults);
    shortcuts(defaults);
    accessoryButtons(defaults);
    lightingButtons(defaults);
    require(choices.at("settings").at("rows") == defaults.at("pages").at("settings").at("rows"));
    require(choices.at("home").at("center") == Json::array({"play/pause", "play", "pause", "none"}));
    require(choices.at("scenes").at("top") ==
            Json::array({defaults["pages"]["scenes"]["top"], defaults["pages"]["scenes"]["bottom"]}));
    require(choices.at("keypad").at("keyboard") == Json::array({"follow player", "off"}));
    auto files = render(defaults);
    const auto templates = render(defaults, true);
    require(read(files) == defaults && read(templates) == defaults);
    for (size_t i = 0; i < files.size(); ++i) {
        require(files[i].find("//") == 0 && templates[i].find(pairs[i].live) != std::string::npos);
        reject(files, i, "{");
        reject(files, i, std::string(maxFile + 1, ' '));
    }
    const auto findFile = [](std::string_view name) {
        const auto it = std::find_if(std::begin(pairs), std::end(pairs),
                                     [&](const auto& pair) { return pair.live == name; });
        require(it != std::end(pairs));
        return static_cast<size_t>(it - std::begin(pairs));
    };
    const auto home = findFile("pages/home.jsonc");
    const auto picker = findFile("pages/scenes.jsonc");
    require(picker != findFile("scenes.jsonc"));
    reject(files, home, R"({"top":"dance"})", "pages.home.top");
    reject(files, findFile("pages/menu_ir.jsonc"), templates[findFile("pages/menu_pairing.jsonc")]);
    // Copy, edit and validate cross-file references together.
    auto input = defaults;
    input["pages"]["home"]["center"] = "pause";
    input["pages"]["keypad"]["keyboard"] = "off";
    require(defaults.at("display").at("remote_min_button_px") == 58);
    input["display"]["remote_min_button_px"] = 72;
    input["display"]["theme"]["colors"]["accent"] = "#FF7799";
    input["scenes"][0]["id"] = "movie";
    input["scenes"][0]["label"] = "Movie // /* A */";
    input["demo"]["initial_scene"] = "movie";
    files = render(input, true);
    files[0] = "\xef\xbb\xbf/* Edited */\r\n" + files[0];
    auto saved = read(files);
    auto model = dial(saved);
    require(model.initial == 1 && model.targets[1].label == "Movie // /* A */");
    require(model.settings.remoteMinButtonPx == 72);
    require(!model.pages.followPlayer);
    require(model.pages.home.center == puck::Key::pauseOnly && model.settings.theme.accent == 0xff7799);
    require(changes(defaults, saved) == "display, pages, scenes, room");
    const wheel_files::Edit proposal(defaults, input);
    require(proposal.value() == saved && proposal.reload());
    require(proposal.matches(defaults) && !proposal.matches(saved));
    const auto original = render(defaults), expected = render(saved);
    for (size_t i = 0; i < expected.size(); ++i) {
        const auto changed = proposal.files().find(pairs[i].live);
        if (original[i] == expected[i])
            require(changed == proposal.files().end());
        else
            require(changed != proposal.files().end() && changed->second == expected[i]);
    }
    const wheel_files::Edit same(saved, input);
    require(!same.reload() && same.files().empty());
    require(changes(saved, read(render(saved))).empty());
    files[home] = templates[home];
    auto partial = read(files);
    require(partial["pages"]["home"] == defaults["pages"]["home"]);
    require(partial["pages"]["keypad"]["keyboard"] == "off");
    require(partial["scenes"][0]["id"] == "movie");
    reject(files, 1, templates[1]); // movie no longer exists
    reject(files, 0, R"({"volume_ring":true,"volume_ring":false})");
    reject(files, 0, R"({"dark_after_seconds":60,"deep_sleep_after_minutes":2,"remote_min_button_px":0})");
    reject(files, 0, R"({"dark_after_seconds":60,"deep_sleep_after_minutes":2,"remote_min_button_px":467})");
    reject(files, 0, R"({"dark_after_seconds":500,"deep_sleep_after_minutes":2})");
    reject(files, 0, R"({"dark_after_seconds":60,"deep_sleep_after_minutes":2,"unknown":1})");
    rejectPages(files, R"({"home":{"center":"dance"}})");
    reject(files, 1,
           R"({"home":{"top":{"label":"signal","ir":{"carrier_hz":38000,"timings_us":[1,-2,3]}}}})");
    reject(files, 2, R"({"version":4,"home_assistant":{"token":"private"}})");
    reject(files, 2, R"({"version":4,"wifi":{}})");
    std::cout << "JSONC round trips, copy, combined edits and rejection passed.\n";
} catch (const std::exception& error) {
    std::cerr << error.what() << '\n';
    return 1;
}
