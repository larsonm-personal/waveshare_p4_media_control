#include "puck.h"
#include "ui/touch.h"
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

void playback() {
    Playback sample{2000, 236000, 100, true};
    Face face;
    CHECK(face.playbackLabel(Key::play) == Key::play);
    CHECK(face.playbackLabel(Key::pauseOnly) == Key::pauseOnly);
    face.showPlayback(sample, 1100);
    CHECK(face.playbackLabel(Key::play) == Key::pauseOnly);
    CHECK(face.playbackLabel(Key::playOnly) == Key::playOnly);
    CHECK(face.playing && face.time == "-3:53" && face.progress == 1);
    face.settings.elapsed = true;
    face.refreshPlaybackTime();
    CHECK(face.time == "0:03" && face.progress == 1);
    face.settings.elapsed = false;
    sample.toggle(1100);
    face.showPlayback(sample, 12000);
    CHECK(face.playbackLabel(Key::play) == Key::playOnly);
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
    face.openPage(View::settings);
    face.displayKey(Key::timeDisplay);
    face.showPlayback({61000, 120000, 1000, false}, 5000);
    CHECK(face.time == "1:01" && face.progress == 50);
    face.displayKey(Key::screenTimeout);
    CHECK(face.settings.darkAfter == 120000);
    face.displayKey(Key::sleepTimeout);
    CHECK(face.settings.sleepAfter == 28800000);
    face.settings.sleepAfter = face.settings.darkAfter;
    face.displayKey(Key::screenTimeout);
    CHECK(face.settings.darkAfter == 15000);
    face.settings.darkAfter = 3600000;
    face.settings.sleepAfter = 28800000;
    face.displayKey(Key::sleepTimeout);
    CHECK(face.settings.sleepAfter == 3600000);
    face.list.scroll(20);
    CHECK(face.list.first == face.list.last());
    face.list.scroll(-20);
    CHECK(face.list.first == 0);
}

void timeoutChoices() {
    Face face;
    auto content = std::make_shared<PageContent>();
    content->settings.screenSeconds = {30, 90, 180};
    content->settings.sleepMinutes = {1, 2, 4};
    face.pages.layout = content;
    face.settings.darkAfter = 75000;
    face.settings.sleepAfter = 120000;
    face.openPage(View::settings);
    // The visit includes 75. Sleep at two minutes rules out 180.
    for (int seconds : {90, 30, 75, 90}) {
        CHECK(face.displayKey(Key::screenTimeout));
        CHECK(face.settings.darkAfter == Millis(seconds) * 1000);
    }
    CHECK(face.displayKey(Key::sleepTimeout));
    CHECK(face.settings.sleepAfter == 240000);
    CHECK(face.displayKey(Key::screenTimeout));
    CHECK(face.settings.darkAfter == 180000);
    face.displaySave = DisplaySave::saved;
    face.displayKey(Key::sleepTimeout); // No other valid choice.
    CHECK(face.settings.sleepAfter == 240000 && face.displaySave == DisplaySave::saved);

    face.openPage(View::scenes);
    face.openPage(View::settings);
    for (int seconds : {30, 90}) {
        face.displayKey(Key::screenTimeout);
        CHECK(face.settings.darkAfter == Millis(seconds) * 1000);
    }
    face.displayKey(Key::sleepTimeout);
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
        playback();
        preferences();
        timeoutChoices();
    } catch (const std::exception& error) {
        std::cerr << error.what() << '\n';
        return 1;
    }
}
