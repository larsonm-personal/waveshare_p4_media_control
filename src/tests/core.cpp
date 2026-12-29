#include "puck.h"
#include <puck_menu.inc>
#include "tap_reference.h"
#include <iostream>
#include <stdexcept>

namespace {
using namespace puck;
#define CHECK(expr)                                                                                          \
    do {                                                                                                     \
        if (!(expr))                                                                                         \
            throw std::runtime_error(#expr);                                                                 \
    } while (false)

void timing() {
    const Settings policy;
    Power p;
    p.update(59999, false, policy);
    CHECK(p.screen == Screen::awake);
    p.update(60000, false, policy);
    CHECK(p.screen == Screen::dark);
    CHECK(!p.accept(60001, Key::play));
    CHECK(p.screen == Screen::awake);
    p.update(15000000, true, policy);
    CHECK(p.screen == Screen::dark);
    p.update(29400000, false, policy);
    CHECK(p.screen == Screen::asleep);
    CHECK(!p.accept(29400001, Key::motion));
    CHECK(!p.accept(29400002, Key::none, true));
    CHECK(p.screen == Screen::asleep);
    p.accept(29400003, Key::power);
    CHECK(p.screen == Screen::awake);
    p.allowSleep = false;
    p.update(29400003 + policy.sleepAfter, false, policy);
    CHECK(p.screen == Screen::dark);
    CHECK(!p.accept(29400004 + policy.sleepAfter, Key::wake) && p.screen == Screen::awake);
}

void homePermissions() {
    Face face;
    abi::Session owner(PK_MODE_DEMO);
    const auto offered = [&](Key key) { return abi::homeKey(owner, face, key) == key; };
    face.controls = {};
    face.controls.playback = false;
    face.controls.navigation = false;
    face.controls.volume = false;
    CHECK(offered(Key::settings) && !offered(Key::play) && !offered(Key::mute));
    CHECK(!offered(Key::navHome) && !offered(Key::playerKeypad));
    face.controls.volume = face.controls.navigation = face.controls.playback = true;
    face.playerFilter.block(Key::navBack);
    face.playerFilter.block(Key::playOnly);
    CHECK(offered(Key::mute) && offered(Key::navHome) && offered(Key::playerKeypad));
    CHECK(!offered(Key::navBack) && !offered(Key::playOnly) && offered(Key::pauseOnly));
    face.handsets[1] = true;
    CHECK(offered(Key::tvHandset) && offered(Key::fullRemote) && !offered(Key::discHandset));
    face.sceneTiles[2].label = "Music";
    face.pages.home.labels[3] = "Menu";
    face.equipmentBlock[2] = nullptr;
    CHECK(offered(Key::scene3) && !offered(Key::scene4) && offered(Key::irLeft));
    CHECK(offered(Key::equipmentBottom) && !offered(Key::equipmentRight));
    face.view = View::favorites;
    CHECK(!offered(Key::irLeft));
}
void playback() {
    Playback sample{2000, 236000, 100, true};
    Face face;
    face.showPlayback(sample, 1100);
    CHECK(face.playing && face.time == "-3:53" && face.progress == 1);
    face.settings.elapsed = true;
    face.refreshPlaybackTime();
    CHECK(face.time == "0:03" && face.progress == 1);
    face.settings.elapsed = false;
    sample.toggle(1100);
    face.showPlayback(sample, 12000);
    CHECK(!face.playing && face.time == "-3:53");
    sample = {118000, 236000, 13000, true}; // New position after a seek.
    face.showPlayback(sample, 13000);
    CHECK(face.time == "-1:58" && face.progress == 50);
    face.showPlayback(sample, 140000);
    CHECK(!face.playing && face.time == "-0:00" && face.progress == 100);
    sample.toggle(140000);
    CHECK(sample.playing && sample.positionAt(140500) == 500);
    face.showPlayback({0, 0, 0, true}, 200000);
    CHECK(face.playing && face.time.empty() && face.progress == -1);
}

void preferences() {
    Face face;
    abi::Session owner(PK_MODE_DOCUMENTS);
    auto press = [&](Key key) { return abi::navigate(owner, face, PK_MENU_PRESS, key).consumed; };
    abi::navigate(owner, face, PK_MENU_OPEN, Key::none, View::settings);
    press(Key::timeDisplay);
    face.showPlayback({61000, 120000, 1000, false}, 5000);
    CHECK(face.time == "1:01" && face.progress == 50);
    press(Key::screenTimeout);
    CHECK(face.settings.darkAfter == 120000);
    press(Key::sleepTimeout);
    CHECK(face.settings.sleepAfter == 28800000);
    face.settings.sleepAfter = face.settings.darkAfter;
    press(Key::screenTimeout);
    CHECK(face.settings.darkAfter == 15000);
    face.settings.darkAfter = 3600000;
    face.settings.sleepAfter = 28800000;
    press(Key::sleepTimeout);
    CHECK(face.settings.sleepAfter == 3600000);
    face.list.scroll(20);
    CHECK(face.list.first == face.list.last());
    face.list.scroll(-20);
    CHECK(face.list.first == 0);
}

void timeoutChoices() {
    Face face;
    abi::Session owner(PK_MODE_DOCUMENTS);
    auto press = [&](Key key) { return abi::navigate(owner, face, PK_MENU_PRESS, key).consumed; };
    auto content = std::make_shared<PageContent>();
    content->settings.screenSeconds = {30, 90, 180};
    content->settings.sleepMinutes = {1, 2, 4};
    face.pages.layout = content;
    face.settings.darkAfter = 75000;
    face.settings.sleepAfter = 120000;
    abi::navigate(owner, face, PK_MENU_OPEN, Key::none, View::settings);
    // The visit includes 75. Sleep at two minutes rules out 180.
    for (int seconds : {90, 30, 75, 90}) {
        CHECK(press(Key::screenTimeout));
        CHECK(face.settings.darkAfter == Millis(seconds) * 1000);
    }
    CHECK(press(Key::sleepTimeout));
    CHECK(face.settings.sleepAfter == 240000);
    CHECK(press(Key::screenTimeout));
    CHECK(face.settings.darkAfter == 180000);
    face.displaySave = DisplaySave::saved;
    press(Key::sleepTimeout); // No other valid choice.
    CHECK(face.settings.sleepAfter == 240000 && face.displaySave == DisplaySave::saved);

    abi::navigate(owner, face, PK_MENU_OPEN, Key::none, View::scenes);
    abi::navigate(owner, face, PK_MENU_OPEN, Key::none, View::settings);
    for (int seconds : {30, 90}) {
        press(Key::screenTimeout);
        CHECK(face.settings.darkAfter == Millis(seconds) * 1000);
    }
    press(Key::sleepTimeout);
    CHECK(face.settings.sleepAfter == 120000);
}

void geometry() {
    using namespace puck::ui;
    TapMap ring;
    CHECK(ring.at(233, 233) == Key::none && ring.at(55, 233) == Key::none);
    ring.center = Key::play;
    ring.top = Key::mute;
    ring.bottom = Key::scenes;
    ring.left = Key::previous;
    ring.right = Key::next;
    CHECK(ring.at(233, 233) == Key::play);
    CHECK(ring.at(0, 0) == Key::none);
    CHECK(ring.at(233, 55) == Key::mute && ring.at(233, 410) == Key::scenes);
    CHECK(ring.at(55, 233) == Key::previous && ring.at(410, 233) == Key::next);
    CHECK(ring.at(-1, 233) == Key::none && ring.at(diameter, 233) == Key::none);
    CHECK(ring.at(radius + hub - 1, radius) == Key::play);
    CHECK(ring.at(radius + hub, radius) == Key::next);
    CHECK(ring.at(0, radius) == Key::none && ring.at(1, radius) == Key::previous);

    // The top sector crosses zero. Shared edges belong to the clockwise neighbor.
    CHECK(ring.at(123, 123) == Key::mute && ring.at(343, 123) == Key::next);
    ring.ring.sectors[0].end = 30;
    ring.ring.sectors[1] = {150, 200, 60, 135};
    CHECK(ring.at(232, 60) == Key::mute && ring.at(234, 60) == Key::mute);
    CHECK(ring.at(343, 123) == Key::none);
    CHECK(ring.at(382, 233) == Key::none && ring.at(383, 233) == Key::next);
    CHECK(ring.at(432, 233) == Key::next && ring.at(433, 233) == Key::none);

    TapMap menu;
    menu.layout = TapMap::Layout::tiles;
    menu.ring = tileRegions;
    menu.tiles = puck::sceneKeys;
    CHECK(menu.at(233, 233) == Key::none);
    menu.center = Key::off;
    CHECK(menu.at(233, 233) == Key::off);
    CHECK(menu.at(130, 130) == Key::scene1 && menu.at(330, 130) == Key::scene2);
    CHECK(menu.at(130, 330) == Key::scene3 && menu.at(330, 330) == Key::scene4);
    CHECK(menu.at(radius + menuHub, radius) == Key::scene4);
}
} // namespace

int main() {
    try {
        timing();
        geometry();
        homePermissions();
        playback();
        preferences();
        timeoutChoices();
    } catch (const std::exception& error) {
        std::cerr << error.what() << '\n';
        return 1;
    }
}
