#include "puck.h"
#include <iostream>
#include <stdexcept>

namespace {
using namespace puck;
#define CHECK(expr) do { if (!(expr)) throw std::runtime_error(#expr); } while(false)

void timing() {
    const Settings policy;
    Power p;
    p.update(59999,false,policy);
    CHECK(p.screen == Screen::awake);
    p.update(60000,false,policy);
    CHECK(p.screen == Screen::dark);
    CHECK(!p.accept(60001,Key::play));
    CHECK(p.screen == Screen::awake);
    p.update(15000000,true,policy);
    CHECK(p.screen == Screen::dark);
    p.update(29400000,false,policy);
    CHECK(p.screen == Screen::asleep);
    CHECK(!p.accept(29400001,Key::motion));
    CHECK(!p.accept(29400002,Key::none,true));
    CHECK(p.screen == Screen::asleep);
    p.accept(29400003,Key::power);
    CHECK(p.screen == Screen::awake);
}

void playback() {
    Playback sample{2000, 236000, 100, true};
    Face face;
    face.showPlayback(sample, 1100);
    CHECK(face.playing && face.time == "-3:53" && face.progress == 1);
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

void geometry() {
    CHECK(hit(233,233,false,true) == Key::scenes);
    CHECK(hit(233,233,true,true) == Key::off);
    CHECK(hit(233,233,true,false) == Key::none);
    CHECK(hit(0,0,false,true) == Key::none);
    CHECK(hit(130,130,true,false) == Key::disc);
    CHECK(hit(330,130,true,false) == Key::shield);
    CHECK(hit(130,330,true,false) == Key::roku);
    CHECK(hit(330,330,true,false) == Key::phone);
    CHECK(hit(233,55,false,true) == Key::mute);
    CHECK(hit(233,410,false,true) == Key::play);
    CHECK(hit(55,233,false,true) == Key::previous);
    CHECK(hit(410,233,false,true) == Key::next);
    CHECK(hit(-1,233,false,true) == Key::none);
    CHECK(hit(diameter,233,false,true) == Key::none);
    CHECK(hit(radius+hub,radius,false,true) == Key::next);

    Face f;
    CHECK(hit(233,233,f) == Key::scenes && hit(233,55,f) == Key::none);
    CHECK(hit(55,233,f) == Key::none && hit(233,410,f) == Key::none);
    f.controls.volume = true;
    CHECK(hit(233,55,f) == Key::mute && hit(410,233,f) == Key::none);
    f.controls.playback = true;
    CHECK(hit(233,410,f) == Key::play && hit(410,233,f) == Key::next);
    f.volumeOnly = true;
    CHECK(hit(233,233,f) == Key::none && hit(233,410,f) == Key::none);
    CHECK(hit(55,233,f) == Key::previous);
    f.observer = "Read only";
    CHECK(hit(55,233,f) == Key::none && hit(233,55,f) == Key::none);
}
} // namespace

int main() {
    try {
        timing();
        geometry();
        playback();
    } catch (const std::exception& error) {
        std::cerr << error.what() << '\n';
        return 1;
    }
}
