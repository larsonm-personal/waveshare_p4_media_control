#include "config/config_store.h"
#include "page_config.h"
#include "panel/display.h"
#include "simulator/room.h"
#include "theme_config.h"
#include <chrono>
#include <iostream>
#include <stdexcept>
#include <nlohmann/json.hpp>

namespace {
using namespace sim;
#define CHECK(expr)                                                                                          \
    do {                                                                                                     \
        if (!(expr))                                                                                         \
            throw std::runtime_error(#expr);                                                                 \
    } while (false)

void exercise(Display& display, Json doc) {
    // A sparse page definition keeps defaults for the other positions.
    doc["pages"] = {{"home",
                     {{"top", {{"action", "scene.select"}, {"scene", "disc"}}},
                      {"left", "pause"},
                      {"right", "play"},
                      {"center", "none"}}},
                    {"scenes",
                     {{"top", "settings"},
                      {"bottom", "home"},
                      {"top_left", {{"action", "scene.select"}, {"scene", "shield"}}},
                      {"top_right", "select scene 1"}}},
                    {"settings", {{"rows", {"video format", "deep sleep"}}, {"bottom", "home"}}}};
    doc["scenes"].erase(3);
    const auto config = parseConfig(doc);
    const auto exported = page_config::write(config.pages);
    CHECK(exported["home"]["bottom"]["page"] == "scenes");
    CHECK(page_config::write(page_config::read(exported, sceneIds(doc.at("scenes")))) == exported);

    int saves = 0;
    Room room(config, [&](const Settings&) { ++saves; });
    Millis now = 1;
    auto tap = [&](int x, int y, Key expected) {
        display.render(room.snapshot(now));
        const auto key = display.tap(cx + x, cy + y).key;
        CHECK(key == expected);
        room.press(key, ++now);
    };
    tap(0, 0, Key::none);
    tap(-178, 0, Key::pauseOnly);
    tap(-178, 0, Key::pauseOnly);
    CHECK(!room.snapshot(now).face.playing);
    tap(178, 0, Key::playOnly);
    tap(178, 0, Key::playOnly);
    CHECK(room.snapshot(now).face.playing);

    tap(0, 178, Key::scenes);
    tap(103, 103, Key::none); // The fourth scene was removed.
    tap(0, -178, Key::settings);
    CHECK(room.snapshot(now).face.list.count == 4); // Two configured rows, Switches and Save.
    tap(0, -90, Key::videoInfo);
    CHECK(!room.snapshot(now).face.settings.showVideo);
    tap(0, -30, Key::sleepTimeout);
    tap(0, 30, Key::switches);
    CHECK(room.snapshot(now).face.menu.title == "Switches");
    tap(0, 178, Key::back);
    tap(0, 90, Key::saveDisplay);
    CHECK(saves == 1);
    tap(0, 178, Key::home);
    tap(0, -178, Key::scene1); // Home shortcut still refers to the first array item.
    tap(-178, 0, Key::none);   // No transport while the route changes.
    for (int i = 0; i < 4; ++i)
        room.update(now += 125);
    CHECK(room.confirmedPlayer(now) == Scene::disc);
    tap(0, 178, Key::scenes);
    tap(-103, -103, Key::scene2);
    for (int i = 0; i < 4; ++i)
        room.update(now += 125);
    CHECK(room.confirmedPlayer(now) == Scene::shield);
}

void themedDial(Display& display, Json doc) {
    doc["display"]["theme"] = {{"colors",
                                {{"accent", "#ffbb65"},
                                 {"background", "#160F12"},
                                 {"button", "#2D2225"},
                                 {"highlight", "#482B22"},
                                 {"track", "#59464B"},
                                 {"border", "#000000"}}},
                               {"fonts", {{"label", 20}, {"scene", 24}, {"readout", 36}}},
                               {"button_radius", 0},
                               {"progress_height", 10}};
    const auto options = displayOptions({{"display", doc["display"]}});
    const auto normalized = page_config::writeTheme(options.theme);
    CHECK(normalized == sceneSettings(doc)["display"]["theme"]);
    CHECK(normalized["colors"]["accent"] == "#FFBB65" && normalized["colors"]["text"] == "#F0F5F9");
    const puck::Paint paint{nullptr, 0, 0, options.theme};
    CHECK(&paint.labelFont() == &lv_font_montserrat_20);
    CHECK(&paint.sceneFont() == &lv_font_montserrat_24);
    CHECK(&paint.readoutFont() == &lv_font_montserrat_36);

    Room room(parseConfig(doc));
    const auto* frame = display.render(room.snapshot(0));
    auto pixel = [&](int x, int y) { return frame[(cy + y) * width + cx + x] & 0xffffff; };
    CHECK(pixel(-62, -18) == 0x482b22); // Square corner of the Play button.
    CHECK(pixel(-60, 82) == 0xffbb65 && pixel(60, 82) == 0x59464b);
    CHECK(display.tap(cx, cy).key == Key::play);
    room.press(Key::scenes, 1);
    frame = display.render(room.snapshot(1));
    CHECK(pixel(-160, -100) == 0x2d2225 && pixel(160, -100) == 0x2d2225);
    room.press(display.tap(cx + 103, cy - 103).key, 2); // Explicitly choose Shield.
    room.press(Key::scenes, 3);
    frame = display.render(room.snapshot(3));
    CHECK(pixel(-160, -100) == 0x2d2225 && pixel(160, -100) == 0x482b22);
    CHECK(display.tap(cx, cy + 178).key == Key::settings);
    room.press(Key::settings, 4);
    frame = display.render(room.snapshot(4));
    CHECK(pixel(0, -133) == 0x160f12);
    CHECK(pixel(0, -60) == 0); // Black is also a valid divider color.
    room.blank();
    frame = display.render(room.snapshot(5));
    CHECK(pixel(0, 0) == 0); // A theme cannot light the blank display.
}

void irButtons(Display& display, Json doc) {
    namespace fs = std::filesystem;
    const auto folder =
        fs::temp_directory_path() /
        ("puck-pages-" + std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()));
    CHECK(fs::create_directory(folder));
    const auto local = folder / "config.local.json";
    const auto previous = folder / "config.previous.local.json";
    doc["pages"]["home"]["left"] = {{"label", "Custom"},
                                    {"ir", {{"carrier_hz", 38000}, {"timings_us", {560, -560, 560, -5000}}}}};
    writeSettings(folder, doc, nullptr);
    auto config = parseConfig(doc);
    std::vector<std::string> log;
    Room room(config, {}, TvLink::independent, {},
              puck::OutputLog([&](const auto& line) { log.push_back(line); }));
    const auto revision = std::string(40, 'a');
    const Json candidate{{"title", "Info"},
                         {"button", "INFO / OSD"},
                         {"profile", "DVD/Test/One"},
                         {"items", Json::array({Json{{"title", "Unverified"}}})}};
    auto menu = std::make_unique<IrBrowser>(Json{{"version", 1},
                                                 {"source", "OpenInfrared"},
                                                 {"revision", revision},
                                                 {"title", "Remotes"},
                                                 {"items", Json::array({candidate})}});
    menu->enableLinking(config.pages, [&](size_t slot, const ir_button::Button& button) {
        saveHomeButton(local, slot, button);
        room.linkedButton(slot, button);
    });
    room.browseRemotes(std::move(menu));
    Millis now = 0;
    auto tap = [&](int x, int y, Key expected) {
        display.render(room.snapshot(now));
        const auto key = display.tap(cx + x, cy + y).key;
        CHECK(key == expected);
        room.press(key, ++now);
    };
    tap(0, -90, Key::row1);
    tap(0, -30, Key::row2); // Link to Home
    CHECK(room.snapshot(now).face.menu.title == "Save to Home");
    tap(0, 30, Key::none); // Scenes
    tap(0, 178, Key::back);
    CHECK(!fs::exists(previous) && readSettings(local) == doc);
    tap(0, -30, Key::row2);
    tap(0, -30, Key::row2); // Save to right
    const auto saved = readSettings(local);
    const auto& home = saved.at("pages").at("home");
    CHECK(home.at("right").at("label") == "Info");
    const Json reference{{"database", "OpenInfrared"},
                         {"revision", revision},
                         {"profile", "DVD/Test/One"},
                         {"button", "INFO / OSD"}};
    CHECK(home.at("right").at("ir") == reference);
    CHECK(home.at("left") == doc.at("pages").at("home").at("left"));
    CHECK(readSettings(previous) == sceneSettings(doc));
    CHECK(saved["denon"] == doc["denon"]);
    CHECK(sceneSettings(saved).at("pages").at("home").at("right") == home.at("right"));
    CHECK(room.snapshot(now).face.view == View::home);
    tap(178, 0, Key::irRight);
    CHECK(room.snapshot(now).note == "INFO / OSD");
    CHECK(room.snapshot(now).hint.find("DVD/Test/One") != std::string::npos);
    CHECK(room.snapshot(now).face.notice == "IR preview  /  Info");
    CHECK(log.size() == 1 &&
          log.back().find("IR preview (right)  OpenInfrared aaaaaaaa") != std::string::npos);
    CHECK(log.back().find("DVD/Test/One  /  INFO / OSD  /  No signal sent") != std::string::npos);
    CHECK(!room.snapshot(now + 3499).face.notice.empty() && room.snapshot(now + 3500).face.notice.empty());
    room.update(now += 4000);
    CHECK(room.snapshot(now).face.notice.empty());
    tap(-178, 0, Key::irLeft);
    CHECK(room.snapshot(now).note == "38000 Hz  /  3 timings");
    CHECK(log.size() == 2 &&
          log.back() ==
              "[" + std::to_string(now) + " ms] SIM  IR preview (left)  Private frame  /  No signal sent");
    CHECK(room.snapshot(now).face.playing && room.confirmedPlayer(now) == Scene::shield);
    room.turn(-1, ++now);
    CHECK(room.snapshot(now).face.notice.compare(0, 6, "Target") == 0);
    room.update(now += 125);
    room.update(now += 125);
    CHECK(room.snapshot(now).face.notice.empty());
    // Open a library explicitly. Only the learned key is eligible to embed.
    const Json learned{{"carrier_hz", 40000}, {"timings_us", {510, -620, 510, -8200}}};
    auto imported = learned;
    imported["origin"] = reference;
    auto library = std::make_unique<IrBrowser>(
        Json{{"version", 1}, {"commands", {{"disc.local", learned}, {"disc.catalog", imported}}}});
    library->enableLinking(parseConfig(saved).pages, [&](size_t slot, const ir_button::Button& button) {
        saveHomeButton(local, slot, button);
        room.linkedButton(slot, button);
    });
    room.browseRemotes(std::move(library));
    CHECK(room.snapshot(now).face.list.count == 1);
    tap(0, -90, Key::row1);
    tap(0, 30, Key::row3); // Link to Home
    tap(0, -90, Key::row1);
    const auto top = readSettings(local).at("pages").at("home").at("top");
    CHECK(top.at("label") == "local" && top.at("ir").at("carrier_hz") == 40000);
    CHECK(top.at("ir").at("timings_us") == Json::array({510, -620, 510}));
    tap(0, -178, Key::irTop);
    CHECK(room.snapshot(now).note == "40000 Hz  /  3 timings");
    tap(0, 178, Key::scenes);
    tap(0, -178, Key::home);
    CHECK(room.snapshot(now).face.notice.empty());
    // Saving a dial switch must preserve a separately edited, sparse theme.
    auto edited = readSettings(local);
    const Json custom = {{"colors", {{"text", "#abcdee"}}}};
    edited["display"]["theme"] = custom;
    writeSettings(folder, edited, nullptr);
    auto options = config.policy;
    options.elapsed = !options.elapsed;
    saveDisplaySettings(local, options);
    CHECK(readSettings(local)["display"]["theme"] == custom);
    CHECK(readSettings(previous)["display"]["theme"]["colors"]["text"] == "#ABCDEE");
    fs::remove(local);
    fs::remove(previous);
    fs::remove(folder);
}

void resetDial(Display& display, Json doc) {
    namespace fs = std::filesystem;
    const auto folder =
        fs::temp_directory_path() /
        ("puck-defaults-" + std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()));
    CHECK(fs::create_directory(folder));
    const auto local = folder / "config.local.json";
    doc["display"]["theme"]["colors"]["accent"] = "#123456";
    doc["pages"]["home"]["center"] = "none";
    doc["demo"]["initial_scene"] = "disc";
    doc["home_assistant"]["switches"]["sub_b"]["entity_id"] = "switch.private_outlet";
    writeSettings(folder, doc, nullptr);
    int attempts = 0;
    Room room(
        parseConfig(doc), [](const Settings&) {}, TvLink::independent,
        [&] {
            if (++attempts == 1)
                throw std::runtime_error("Locked");
            return restoreDefaults(local);
        });
    Millis now = 4 * 3600000; // The disc has finished by the time we restore.
    auto tap = [&](int y, Key expected) {
        display.render(room.snapshot(now));
        const auto key = display.tap(cx, cy + y).key;
        CHECK(key == expected);
        room.press(key, ++now);
    };
    room.press(Key::settings, now);
    room.turn(-20, ++now);
    tap(90, Key::restoreDefaults);
    tap(90, Key::none); // A double-tap on the last row cannot confirm.
    tap(178, Key::cancelDefaults);
    CHECK(attempts == 0 && readSettings(local) == doc);
    tap(90, Key::restoreDefaults);
    tap(30, Key::confirmDefaults);
    CHECK(room.snapshot(now).face.restore == puck::Restore::failed && readSettings(local) == doc);
    tap(90, Key::restoreDefaults);
    tap(30, Key::confirmDefaults);
    const auto fresh = room.snapshot(now).face;
    const auto factory = Room(parseConfig(factorySettings())).snapshot(0).face;
    CHECK(fresh.view == factory.view && fresh.screen == Screen::awake && fresh.active == Scene::disc);
    CHECK(fresh.progress == 100 && !fresh.playing && !fresh.sceneTiles[0].selected);
    CHECK(fresh.settings.theme.accent == factory.settings.theme.accent &&
          fresh.pages.home.center == factory.pages.home.center);
    CHECK(sceneSettings(readSettings(local)) == factorySettings());
    CHECK(readSettings(local)["denon"] == doc["denon"]);
    CHECK(readSettings(local)["home_assistant"] == doc["home_assistant"]);
    room.press(Key::settings, ++now);
    room.press(Key::switches, ++now);
    CHECK(room.snapshot(now).face.menu.rows[1].note == "sub_b  /  Link saved");
    const auto backup = folder / "config.previous.local.json";
    CHECK(readSettings(backup) == sceneSettings(doc));
    // With one option plus Switches, Reset occupies the usual confirmation row.
    doc["pages"]["settings"]["rows"] = {"audio format"};
    room = Room(parseConfig(doc), {}, TvLink::independent, [&] {
        ++attempts;
        return parseConfig(factorySettings());
    });
    now = 0;
    room.press(Key::settings, now);
    tap(30, Key::restoreDefaults);
    tap(30, Key::none);
    CHECK(attempts == 2);
    tap(90, Key::confirmDefaults);
    CHECK(attempts == 3);
    fs::remove(local);
    fs::remove(backup);
    fs::remove(folder);
}

void outletLinks(Display& display) {
    namespace fs = std::filesystem;
    const auto folder =
        fs::temp_directory_path() /
        ("puck-links-" + std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()));
    CHECK(fs::create_directory(folder));
    const auto local = folder / "config.local.json";
    const auto backup = folder / "config.previous.local.json";
    // A connection-only file stays sparse. Neither the observer nor old roles bind a slot.
    Json doc;
    auto& ha = doc["home_assistant"];
    ha["subwoofers"] = {"switch.observer"};
    ha["switches"]["old"]["entity_id"] = "switch.retired";
    ha["switch_options"] = Json::array({{{"label", "Rack"}, {"entity_id", "switch.private_left"}},
                                        {{"label", "Rack"}, {"entity_id", "switch.private_right"}}});
    writeSettings(folder, doc, factorySettings());
    auto load = [&] { return localConfig(readWheel(local), local); };
    CHECK(!parseConfig(readWheel(local)).outlets.save); // --config cannot save.
    Room room(load());
    Millis now = 0;
    auto face = [&] { return room.snapshot(now).face; };
    auto tap = [&](int y, Key expected) {
        display.render(room.snapshot(now));
        const auto key = display.tap(cx, cy + y).key;
        CHECK(key == expected);
        room.press(key, ++now);
    };
    room.press(Key::settings, ++now);
    room.press(Key::switches, ++now);
    tap(-90, Key::row1);
    tap(-90, Key::row1);
    CHECK(face().menu.rows[0].title == "#1  Rack" && face().menu.rows[1].title == "#2  Rack");
    tap(-30, Key::row2);
    CHECK(readSettings(local) == doc);
    tap(30, Key::row3);
    ha["switches"]["sub_a"]["entity_id"] = "switch.private_right";
    CHECK(readSettings(local) == doc && face().menu.rows[0].note == "Switch state  /  Link saved");
    CHECK(load().outlets.assigned[0] == 1);
    CHECK(!shareableSettings(readWheel(local)).contains("home_assistant"));
    tap(-90, Key::row1);
    tap(-30, Key::row2); // Replace with #1.
    auto edited = doc;
    edited["home_assistant"]["switches"]["sub_b"]["entity_id"] = "switch.private_left";
    writeSettings(folder, edited, nullptr);
    tap(30, Key::row3);
    CHECK(face().menu.rows[2].title == "Save failed. Retry" && readSettings(local) == edited);
    ha["player"] = "media_player.keep_this_edit";
    writeSettings(folder, doc, nullptr);
    tap(30, Key::row3);
    ha["switches"]["sub_a"]["entity_id"] = "switch.private_left";
    CHECK(readSettings(local) == doc && face().menu.rows[0].title == "#1  Rack");

    // Restoring the wheel preserves the link and the ability to edit it.
    room = Room(restoreDefaults(local));
    room.press(Key::settings, ++now);
    room.press(Key::switches, ++now);
    tap(-90, Key::row1);
    CHECK(face().menu.rows[0].title == "#1  Rack");
    tap(-90, Key::row1);
    tap(-90, Key::row1);
    tap(30, Key::row3);
    ha["switches"].erase("sub_a");
    CHECK(readSettings(local) == doc && readSettings(backup) == factorySettings());
    CHECK(face().menu.rows[0].title == "Link outlet");

    auto catalog = load().outlets;
    std::swap(ha["switch_options"][0], ha["switch_options"][1]);
    writeSettings(folder, doc, nullptr);
    CHECK(!catalog.save(0, std::nullopt, 0) && readSettings(local) == doc);
    ha["switch_options"][0] = ha["switch_options"][1];
    writeSettings(folder, doc, nullptr);
    CHECK(load().switchLinks[0] == SwitchLink::invalid && !load().outlets.save);
    fs::remove(local);
    fs::remove(backup);
    fs::remove(folder);
}

void playerKeypad(Display& display, const Json& doc) {
    const auto config = parseConfig(doc);
    const auto pages = page_config::write(config.pages);
    CHECK(pages["keypad"] == doc["pages"]["keypad"]);
    Room room(config);
    Millis now = 0;
    auto tap = [&](int x, int y, Key expected) {
        display.render(room.snapshot(now));
        const auto key = display.tap(cx + x, cy + y).key;
        CHECK(key == expected);
        if (key != Key::none)
            room.press(key, ++now);
    };
    tap(0, -178, Key::playerKeypad);
    CHECK(room.keypadOpen());
    tap(112, -94, Key::next);
    tap(-112, -94, Key::previous);
    tap(0, 178, Key::play);
    CHECK(!room.playing(now));
    tap(-112, 94, Key::navBack);
    tap(112, 94, Key::navHome);
    CHECK(room.keypadOpen());
    tap(0, -178, Key::home);
    CHECK(!room.keypadOpen() && !room.playing(now));

    tap(0, -178, Key::playerKeypad);
    room.remoteInput(++now);
    CHECK(!room.keypadOpen());
    tap(0, -178, Key::none);
    for (int i = 0; i < 4; ++i)
        room.update(now += 125);
    CHECK(room.confirmedPlayer(now) == Scene::disc);
    tap(0, -178, Key::none); // Valid Blu-ray playback cannot enable a Shield control.
    room.press(Key::playerKeypad, ++now);
    CHECK(!room.keypadOpen());

    auto frame = room.snapshot(now);
    frame.face.view = View::keypad;
    frame.face.controls.navigation = true;
    frame.face.controls.playback = false;
    display.render(frame);
    CHECK(display.tap(cx + 112, cy - 94).key == Key::none);
    CHECK(display.tap(cx - 112, cy + 94).key == Key::navBack);

    // This layout moved both chapter keys to the top row. Availability
    // follows the assigned action even when the player has no toggle.
    frame.face.controls.playback = true;
    frame.face.playerFilter.block(Key::next);
    frame.face.playerFilter.block(Key::play);
    display.render(frame);
    CHECK(display.tap(cx + 112, cy - 94).key == Key::none);
    CHECK(display.tap(cx - 112, cy - 94).key == Key::previous);
    CHECK(display.tap(cx, cy + 178).key == Key::none);
    frame.face.pages.keypad.transport = Key::pauseOnly;
    display.render(frame);
    CHECK(display.tap(cx, cy + 178).key == Key::pauseOnly);
}

void equipmentButtons(Display& display, Json doc) {
    doc.erase("denon");
    auto& home = doc["pages"]["home"];
    home["right"] = {{"device", "denon"}, {"action", "compression"}, {"value", "medium"}};
    home["left"] = home.at("right");
    home["left"]["value"] = "off";
    home["left"]["label"] = "Movie";
    Room room(parseConfig(doc));
    const auto frame = room.snapshot(0);
    CHECK(frame.face.pages.home.labels[1] == "Medium");
    CHECK(frame.face.pages.home.labels[3] == "Movie");
    display.render(frame);
    CHECK(display.tap(cx + 178, cy).key == Key::equipmentRight);
    CHECK(display.tap(cx - 178, cy).key == Key::equipmentLeft);
    CHECK(display.tap(cx, cy + 178).key == Key::scenes);
    room.toggleConnection(1);
    display.render(room.snapshot(1));
    CHECK(display.tap(cx + 178, cy).key == Key::none);
    CHECK(display.tap(cx - 178, cy).key == Key::none);
}

void centerButton(Display& display, Json doc) {
    doc["pages"] = {{"home", {{"center", "pause"}}}, {"scenes", {{"center", "none"}}}};
    Room room(parseConfig(doc));
    display.render(room.snapshot(0));
    for (Millis now : {1, 2}) {
        const auto key = display.tap(cx, cy).key;
        CHECK(key == Key::pauseOnly);
        room.press(key, now);
    }
    CHECK(!room.snapshot(2).face.playing);
    room.press(Key::scenes, 3);
    display.render(room.snapshot(3));
    CHECK(display.tap(cx, cy).key == Key::none);
}
} // namespace

int main(int argc, char** argv) {
    try {
        if (argc != 3)
            return 2;
        const auto example = sim::readSettings(argv[1]);
        sim::Display display;
        exercise(display, example);
        themedDial(display, example);
        resetDial(display, example);
        outletLinks(display);
        centerButton(display, example);
        equipmentButtons(display, example);
        playerKeypad(display, sim::readSettings(argv[2]));
        irButtons(display, example);
    } catch (const std::exception& e) {
        std::cerr << e.what() << '\n';
        return 1;
    }
}
