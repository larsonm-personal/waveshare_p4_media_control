#include "simulator_checks.h"
#include "ir/picker_menu.h"
#include "simulator/room.h"
#include <filesystem>
#include <fstream>

namespace desktop_tests {
using namespace sim;
using namespace puck;
namespace {
void browserNavigation(Display& display, const Config& cfg) {
    Room room(cfg);
    Json catalog = {{"version", 1}, {"source", "OpenInfrared"}, {"title", "IR remotes"}};
    for (int i = 1; i <= 6; ++i) {
        const auto title = "Family " + std::to_string(i);
        catalog["items"].push_back(
            {{"title", title}, {"items", Json::array({Json{{"title", "Details for " + title}}})}});
    }
    catalog["items"][0] = {{"title", "Missing index"}, {"offset", 0}};
    room.browseRemotes(std::make_unique<IrBrowser>(catalog));
    const auto before = room.snapshot(0).face;
    CHECK(before.view == View::browser && before.list.last() == 2);
    room.press(Key::row1, 0);
    CHECK(room.snapshot(0).face.menu.rows[0].title == "Index unavailable");
    room.press(Key::back, 0);
    display.render(room.snapshot(0));
    CHECK(display.touch(cx, cy - 90, true).key == Key::none);
    room.turn(-1, 1);
    display.render(room.snapshot(1));
    CHECK(display.touch(cx, cy - 90, false).key == Key::none); // Wheel moved the row under a finger.
    room.turn(-10, 2);
    display.render(room.snapshot(2));
    room.press(display.tap(cx, cy + 90).key, 3);
    const auto detail = room.snapshot(3).face;
    CHECK(detail.menu.rows[0].title == "Details for Family 6" && detail.list.first == 0);
    display.render(room.snapshot(3));
    CHECK(display.tap(cx, cy - 90).key == Key::none && display.tap(cx, cy + 30).key == Key::none);
    room.press(display.tap(cx, cy + ui::navY).key, 4);
    CHECK(room.snapshot(4).face.list.first == 2 && room.snapshot(4).face.volume == before.volume);
    room.press(Key::back, 5);
    CHECK(room.snapshot(5).face.view == View::settings);
    display.render(room.snapshot(5));
    room.press(display.tap(cx, cy + 90).key, 6);
    CHECK(room.snapshot(6).face.view == View::browser && room.snapshot(6).face.active == before.active);

    auto custom = cfg;
    auto& bindings = custom.pages.bindings;
    bindings.settings.sections = {Key::remotes, Key::displayRows};
    auto& ir = bindings.menus[static_cast<std::size_t>(MenuSource::ir)];
    ir.back = Key::closeMenu;
    Room nested(custom);
    nested.browseRemotes(std::make_unique<IrBrowser>(catalog));
    nested.press(Key::row2, 1);
    display.render(nested.snapshot(1));
    const auto exit = display.tap(cx, cy + ui::navY).key;
    CHECK(exit == Key::closeMenu);
    nested.press(exit, 2);
    display.render(nested.snapshot(2));
    const auto open = display.tap(cx, cy - 90).key;
    CHECK(open == Key::remotes);
    nested.press(open, 3);
    CHECK(nested.snapshot(3).face.menu.title == before.menu.title);

    ir.select = false;
    Room labels(custom);
    labels.browseRemotes(std::make_unique<IrBrowser>(catalog));
    display.render(labels.snapshot(0));
    CHECK(display.tap(cx, cy - 30).key == Key::none);
    CHECK(display.tap(cx, cy + ui::navY).key == Key::closeMenu);
}

// Optional integration check. Default tests never require the external catalog.
struct MenuDriver {
    MenuDriver(Display& panel, Room& model, Millis& clock) : display(panel), room(model), now(clock) {}
    Display& display;
    Room& room;
    Millis& now;

    void tap(int y) {
        display.render(room.snapshot(now));
        const auto key = display.tap(cx, cy + y).key;
        CHECK(key != Key::none);
        room.press(key, ++now);
    }
    void choose(const std::string& title) {
        for (;;) {
            auto f = room.snapshot(now).face;
            for (int i = 0; i < ListWindow::visible; ++i) {
                if (f.menu.rows[i].title == title) {
                    tap(-90 + i * 60);
                    return;
                }
            }
            if (f.list.first == f.list.last())
                throw std::runtime_error("Missing " + title + " under " + f.menu.title);
            room.turn(-1, ++now);
        }
    }
};

#ifdef PUCK_BEAMHOUND
void firstRecording(Display& display, const Config& cfg) {
    const auto root = std::filesystem::path(PUCK_CAPTURE_DIR) / "ir-refresh";
    const auto mailbox = root / "presses.json";
    std::filesystem::create_directories(root / "db/TVs/Example");
    std::ofstream(root / "db/TVs/Example/Sample.ir")
        << "Filetype: IR signals file\nVersion: 1\n"
           "#\nname: Power\ntype: raw\nfrequency: 38000\ndata: 9000 4500 560\n";
    std::ofstream(mailbox) << R"({"version":1,"commands":{}})";
    Room room(cfg);
    room.browseRemotes(guidedRemotes(root / "db", mailbox));
    Millis now = 0;
    MenuDriver menu{display, room, now};
    auto face = [&] { return room.snapshot(now).face; };
    menu.choose("Start with Power");
    CHECK(face().list.count == 1);
    std::ofstream(mailbox) << R"({"version":1,"commands":{"Press 1":{"timings_us":[9000,-4500,560]}}})";
    menu.choose("Refresh presses");
    CHECK(face().list.count == 2 && face().menu.rows[1].opens);
    menu.choose("Press 1");
    CHECK(face().menu.title != "Power press");
    menu.tap(ui::navY);
    CHECK(face().menu.title == "Power press" && face().list.count == 2);
    menu.tap(ui::navY);
    CHECK(face().menu.title == "Identify remote");
}

void guidedPicker(Display& display, const Config& cfg) {
    Room room(cfg);
    room.browseRemotes(guidedRemotes());
    Millis now = 0;
    auto face = [&] { return room.snapshot(now).face; };
    MenuDriver menu{display, room, now};
    const auto before = face();
    capture(display, room.snapshot(now), "picker-start");
    menu.choose("Start with Power");
    menu.choose("Sample Power");
    CHECK(face().menu.title == "Press Vol +");
    capture(display, room.snapshot(now), "picker-press");
    menu.choose("No such button");
    CHECK(face().menu.title != "Press Vol +");
    menu.tap(ui::navY);
    menu.choose("Sample Vol +");
    CHECK(face().menu.title == "Device type");
    capture(display, room.snapshot(now), "picker-category");
    menu.choose("TV");
    CHECK(face().menu.title == "Which brand?");
    capture(display, room.snapshot(now), "picker-brand");
    menu.choose("Aster");
    CHECK(face().menu.rows[0].title == "2 profiles  /  1 set");
    capture(display, room.snapshot(now), "picker-match");
    CHECK(display.tap(cx, cy - 90).key == Key::none);
    menu.choose("Panel 100");
    CHECK(face().menu.rows[2].title == "Panel 100S");
    capture(display, room.snapshot(now), "picker-profile");
    room.turn(-8, ++now);
    CHECK(face().list.first == face().list.last() && face().list.first > 0);
    menu.tap(ui::navY);
    menu.tap(ui::navY);
    menu.choose("Birch");
    CHECK(face().menu.rows[0].title == "1 profile  /  1 set");
    menu.choose("Start again");
    menu.choose("Choose by brand");
    menu.choose("Aster");
    menu.choose("TV");
    CHECK(face().menu.title == "Test suggested");
    capture(display, room.snapshot(now), "picker-test");
    menu.choose("See candidates");
    CHECK(face().menu.title == "Candidates");
    menu.choose("Filter by button");
    CHECK(face().menu.rows[0].note == "Listed in 2 of 3 sets");
    capture(display, room.snapshot(now), "picker-buttons");
    menu.choose("Play");
    CHECK(face().menu.rows[0].title == "Play");
    capture(display, room.snapshot(now), "picker-filter");
    menu.choose("Add a button");
    menu.choose("Menu");
    CHECK(face().menu.rows[0].title == "Play and Menu");
    CHECK(face().menu.rows[1].title == "Panel 100");
    capture(display, room.snapshot(now), "picker-pair");
    menu.tap(ui::navY);
    CHECK(face().menu.title == "Second button");
    menu.tap(ui::navY);
    CHECK(face().menu.rows[0].title == "Play");
    menu.choose("Clear filters");
    CHECK(face().menu.rows[0].title == "4 profiles  /  3 sets");
    CHECK(before.volume == face().volume && before.active == face().active);
}

// Optional rehearsal with the pinned Flipper index.
void indexedPicker(Display& display, const Config& cfg, const std::filesystem::path& path) {
    Room room(cfg);
    room.browseRemotes(guidedRemotes(path));
    Millis now = 0;
    MenuDriver menu{display, room, now};
    auto face = [&] { return room.snapshot(now).face; };
    auto browse = [&](const std::string& brand, const std::string& type) {
        menu.choose("Choose by brand");
        menu.choose(brand.substr(0, 1));
        menu.choose(brand);
        menu.choose(type);
        if (face().menu.title == "Test suggested")
            menu.choose("See candidates");
        menu.choose("Filter by button");
    };
    browse("Panasonic", "Disc player / VCR");
    menu.choose("Menu");
    CHECK(face().menu.rows[0].note == "10 of 12 sets  /  Unverified");
    menu.choose("Add a button");
    menu.choose("Next");
    CHECK(face().menu.rows[0].note == "3 of 12 sets  /  Unverified");
    capture(display, room.snapshot(now), "picker-panasonic");
    menu.tap(ui::navY);
    CHECK(face().list.first > 0);
    menu.tap(ui::navY);
    menu.choose("Start again");
    browse("Denon", "AV receiver / amp");
    menu.choose("Menu");
    menu.choose("Add a button");
    menu.choose("Info");
    CHECK(face().menu.rows[0].note == "1 of 5 sets  /  Unverified");
    CHECK(face().menu.rows[1].title == "Denon 143 kk 8 143 7979");
    capture(display, room.snapshot(now), "picker-denon");
    menu.choose("Clear filters");
    CHECK(face().menu.rows[0].title == "10 profiles");
    CHECK(face().menu.rows[1].note == "Excludes raw-only profiles");
    menu.choose("Start again");
    browse("LG", "TV");
    menu.choose("Home");
    CHECK(face().menu.rows[0].note == "14 of 29 sets  /  Unverified");
    menu.choose("Add a button");
    menu.choose("Info");
    CHECK(face().menu.rows[0].note == "5 of 29 sets  /  Unverified");
}
#endif

void generatedCatalog(Display& display, const Config& cfg, const char* path) {
    Room room(cfg);
    room.browseRemotes(std::make_unique<IrBrowser>(IrBrowser::load(path)));
    Millis now = 0;
    auto face = [&] { return room.snapshot(now).face; };
    MenuDriver menu{display, room, now};
    auto back = [&](int steps) {
        for (int i = 0; i < steps; ++i)
            menu.tap(ui::navY);
    };
    capture(display, room.snapshot(now), "ir-remotes");
    menu.choose("Denon AVR");
    capture(display, room.snapshot(now), "ir-profiles");
    menu.choose("DNK-04-01");
    capture(display, room.snapshot(now), "ir-groups");
    menu.choose("Power");
    menu.choose("POWER ON");
    CHECK(face().menu.rows[1].title == "Check 44-bit frame");
    capture(display, room.snapshot(now), "ir-denon");
    back(3);
    menu.choose("Find by function");
    capture(display, room.snapshot(now), "ir-functions");
    menu.choose("Inputs and presets");
    menu.choose("INPUT...");
    menu.choose("INPUT B...");
    capture(display, room.snapshot(now), "ir-inputs");
    menu.choose("INPUT BD");
    CHECK(face().menu.rows[0].note == "DNK-04-01" && face().menu.rows[1].title == "Check 44-bit frame");
    back(6);

    menu.choose("Panasonic disc");
    menu.choose("Find by function");
    menu.choose("Info and menus");
    menu.choose("TOP MENU...");
    menu.choose("TOP MENU/DIRECT NAV");
    CHECK(face().menu.rows[0].note == "PAN-B0-00");
    back(2);
    CHECK(face().list.first > 0 && face().menu.rows[3].title == "TOP MENU...");
    back(3);

    menu.choose("LG TV");
    menu.choose("Find by function");
    menu.choose("Power on / off");
    CHECK(face().list.count == 2 && face().menu.rows[0].title == "POWER OFF");
    CHECK(face().menu.rows[1].title == "POWER ON");
    back(1);
    menu.choose("Toggle or unclear");
    menu.choose("power_on");
    CHECK(face().menu.rows[1].title == "Power toggle alias");
    CHECK(face().menu.rows[3].title == "POWER TOGGLE");
    capture(display, room.snapshot(now), "ir-alias");
    back(4);

    menu.choose("Browse by brand");
    menu.choose("AV Receiver");
    menu.choose("D");
    menu.choose("Brand missing?");
    CHECK(!face().menu.rows[0].opens);
    back(1);
    room.turn(100, ++now);
    menu.choose("Denon");
    capture(display, room.snapshot(now), "ir-brand");
    menu.choose("DNK-04-01");
    menu.choose("Power");
    menu.choose("POWER OFF");
    back(7);
    menu.choose("Recent buttons");
    capture(display, room.snapshot(now), "ir-recent");
    CHECK(face().list.count == 4 && face().menu.rows[3].title == "INPUT BD");
    menu.choose("POWER OFF"); // Retained after unloading the brand page.
    CHECK(face().menu.rows[0].note == "DNK-04-01");
    back(1);
    menu.choose("INPUT BD");
    back(2);
    menu.choose("Recent buttons");
    CHECK(face().menu.rows[0].title == "INPUT BD" && face().menu.rows[1].title == "POWER OFF");
    CHECK(face().menu.rows[3].title == "TOP MENU/DIRECT NAV");
    back(1);

    menu.choose("Match examples");
    capture(display, room.snapshot(now), "ir-examples");
    menu.choose("Denon keys");
    CHECK(face().menu.rows[0].title == "Candidate only" && !face().menu.rows[0].opens);
    menu.choose("DNK-04-01");
    CHECK(face().menu.rows[0].note == "INFO / OSD" && face().menu.rows[1].note == "RETURN / BACK");
    capture(display, room.snapshot(now), "ir-match");
    menu.choose("Button A / 8 us");
    menu.choose("INFO / OSD");
    CHECK(face().menu.rows[1].title == "Check 44-bit frame");
    back(4);
    menu.choose("Shared LG keys");
    CHECK(face().menu.rows[0].title == "Tied families");
    CHECK(face().menu.rows[1].title == "LG_32LF650V" && face().menu.rows[2].title == "NEC-04");
    capture(display, room.snapshot(now), "ir-tie");
    menu.choose("NEC-04");
    menu.choose("Button A / 8 us");
    CHECK(face().menu.rows[0].title == "INFO" && face().menu.rows[1].title == "INFORMATION");
    back(3);
    menu.choose("Mixed families");
    CHECK(face().menu.rows[0].title == "No match" && face().list.count == 2);
    capture(display, room.snapshot(now), "ir-mixed");
    menu.choose("Press details");
    CHECK(face().menu.rows[1].title == "A1   91 timings" && !face().menu.rows[1].opens);
    capture(display, room.snapshot(now), "ir-evidence");
    back(3);
    menu.choose("Trial examples");
    capture(display, room.snapshot(now), "ir-trials");
    menu.choose("3. Back");
    CHECK(face().menu.rows[0].title == "Wrong effect" && face().menu.rows[0].note == "Setup menu opened");
    CHECK(!face().menu.rows[0].opens && !face().menu.rows[2].opens);
    capture(display, room.snapshot(now), "ir-outcome");
    display.touch(cx, cy - 90, true);
    CHECK(display.touch(cx, cy - 90, false).key == Key::none);
    menu.choose("Button details");
    CHECK(face().menu.rows[2].note == "demo.back" && !face().menu.rows[2].opens);
    back(3);
    menu.choose("Update examples");
    CHECK(face().menu.rows[0].note == "New alias" && face().menu.rows[3].note == "Unchanged");
    capture(display, room.snapshot(now), "ir-updates");
    menu.choose("demo.power");
    CHECK(face().menu.rows[0].note == "POWER TOGGLE" && !face().menu.rows[0].opens);
    CHECK(face().menu.rows[1].title == "Same signal");
    capture(display, room.snapshot(now), "ir-update-alias");
    back(1);
    menu.choose("demo.menu");
    CHECK(face().menu.rows[0].note == "Timings");
    back(1);
    menu.choose("demo.info");
    CHECK(face().menu.rows[0].title == "Old signal now" && face().menu.rows[0].note == "DISPLAY");
    back(3);
    capture(display, room.snapshot(now), "ir-settings");
    CHECK(face().view == View::settings);
    CHECK(face().volume == "-32.0" && face().active == Scene::shield);
}
} // namespace

void checkIr(Display& display, const Config& cfg, std::string_view option, const char* path) {
    browserNavigation(display, cfg);
#ifdef PUCK_BEAMHOUND
    guidedPicker(display, cfg);
    firstRecording(display, cfg);
    if (option == "--ir-picker")
        indexedPicker(display, cfg, path);
#endif
    if (option == "--ir-catalog")
        generatedCatalog(display, cfg, path);
}
} // namespace desktop_tests
