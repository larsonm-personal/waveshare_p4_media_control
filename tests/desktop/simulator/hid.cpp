#include "simulator_checks.h"
#include "hid/hid_demo.h"

namespace desktop_tests {
using namespace sim;
using namespace puck;
namespace {
struct HidTrial {
    Display& display;
    HidDemo demo;
    Millis now = 0;

    Dashboard frame() const { return demo.snapshot(now); }
    void tick(int count) {
        for (int i = 0; i < count; ++i)
            demo.update(now += 125);
    }
    void touch(int x, int y) {
        display.render(frame());
        const auto tap = display.tap(x, y);
        CHECK(tap.key != Key::none || tap.tool != Tool::none);
        demo.press(tap.key, tap.tool, ++now);
    }
    void row(int number) { touch(cx, cy - 90 + (number - 1) * 60); }
    void panel(int slot) { touch(706 + 156 * (slot % 2), 425 + 54 * (slot / 2)); }
    void pairing();
    void outage();
};

void HidTrial::pairing() {
    tick(12);
    CHECK(frame().face.menu.title == "Bluetooth" && frame().rows[0].value == "Bluetooth");
    capture(display, frame(), "hid-pair");
    row(1);
    panel(1); // mismatched code
    CHECK(frame().hidDemo->comparison == "482 160");
    row(3); // even an accidental accept fails the simulated exchange
    CHECK(frame().status == "Code mismatch");
    row(1);
    panel(0);
    capture(display, frame(), "hid-confirm");
    row(4);
    CHECK(frame().status == "Pairing canceled");
    row(1);
    panel(0);
    display.render(frame());
    display.touch(cx, cy + 30, true); // hold Codes match across the timeout
    demo.update(now += 60000);
    display.render(frame());
    CHECK(display.touch(cx, cy + 30, false).key == Key::none);
    CHECK(frame().status == "Pairing timed out" && !frame().hidDemo->playerSaved);
    row(1);
    panel(0);
    row(3);
    CHECK(frame().status == "Phone paired");
    row(3);
    row(2);
    capture(display, frame(), "hid-clicker");
    panel(3); // Volume is not a learnable playback button.
    CHECK(frame().hidDemo->testing && !frame().hidDemo->clickerSaved && frame().status == "Try a media key");
    panel(2); // learn Previous, initially mapped to Play / Pause
    CHECK(frame().status == "Clicker linked" && frame().rows[3].value == "None");
    row(4);
    CHECK(frame().face.controls.playback && frame().face.playing);
    const auto volume = frame().face.volume;
    demo.press(Key::none, Tool::testNext, ++now); // a different physical button
    CHECK(frame().note == "0 presses   /   0 releases" && frame().face.playing);
    demo.turn(-1, ++now);
    CHECK(frame().face.volume == volume);
    tick(2); // Dispatch and confirm without sending a Bluetooth media key.
    CHECK(frame().face.volume != volume && frame().rows[3].value == "None");
    touch(cx, cy);
    CHECK(!frame().face.playing && frame().rows[3].value == "Phone   Play / Pause");
    CHECK(frame().note == "1 press   /   1 release");
    panel(4);
    CHECK(frame().face.playing);
    panel(4);
    capture(display, frame(), "hid-phone");

    // Changing a binding affects only the clicker. A lost input releases its key.
    panel(0);
    row(3);
    CHECK(frame().face.menu.rows[1].note == "Previous  >  Play / Pause");
    capture(display, frame(), "hid-binding");
    row(2);
    CHECK(frame().face.menu.rows[1].note == "Previous  >  Next");
    row(4);
    row(4); // cancel choosing a replacement button
    CHECK(frame().face.menu.rows[1].note == "Previous  >  Next");
    row(4);
    panel(0);
    CHECK(frame().face.menu.rows[1].note == "Play / Pause  >  Next");
    touch(cx, cy + 175); // Back to all devices
    row(4);
    panel(5);
    CHECK(frame().hidDemo->held && frame().rows[3].value == "Phone   Next");
    CHECK(!frame().face.playing && frame().face.detail == "Blue Hour");
    panel(6);
    CHECK(!frame().hidDemo->held && frame().note == "4 presses   /   4 releases");
    panel(6);
    panel(7);
    CHECK(!frame().face.controls.playback);
    display.render(frame());
    CHECK(display.tap(cx, cy).key == Key::none);
    panel(4);
    panel(7);
    CHECK(frame().face.controls.playback && !frame().face.playing);
    CHECK(frame().note == "4 presses   /   4 releases");

    // Use the on-dial route back to setup. Pairing Shield does not select its scene.
    touch(cx, cy + 175);
    touch(cx, cy + 175);
    CHECK(frame().face.menu.title == "Bluetooth");
    row(2);
    panel(0);
    row(3);
    row(4);
    CHECK(frame().rows[2].value == "Phone");
    panel(5);
    panel(3);
    CHECK(!frame().face.controls.playback && frame().rows[2].value == "None");
    tick(60);
    CHECK(frame().rows[2].value == "Shield" && frame().hidDemo->held);
    CHECK(frame().note == "5 presses   /   5 releases");
    panel(5);
    touch(cx, cy);
    CHECK(frame().rows[3].value == "Shield   Play / Pause" && !frame().face.playing);
    panel(0);
    row(2);
    row(3);
    row(4); // keep it
    CHECK(frame().face.menu.title == "Shield");
    row(3);
    row(3); // forget it
    row(4);
    CHECK(!frame().face.controls.playback && frame().hidDemo->clickerOn);
    panel(2);
    tick(60);
    CHECK(frame().rows[2].value == "Phone");

    // An unplugged player cannot receive key-up. Reconnection must not
    // deliver the old key, even though the input is still physically held.
    panel(5);
    panel(7);
    CHECK(frame().status == "Phone disconnected" && frame().hidDemo->held);
    const auto before = frame().face.detail;
    panel(7);
    CHECK(!frame().face.controls.playback);
    panel(5);
    CHECK(frame().face.controls.playback && frame().face.detail == before);
    CHECK(frame().note == "7 presses   /   6 releases");
}

void HidTrial::outage() {
    tick(12);
    row(4);
    panel(1); // lose the LAN before any pairing
    CHECK(frame().face.remote == RemoteState::unpaired);
    touch(cx, cy);
    CHECK(frame().face.menu.title == "Bluetooth");
    row(1);
    panel(0);
    row(3);
    row(3);
    row(2);
    panel(0);
    row(4);
    CHECK(frame().face.remote == RemoteState::saved);
    touch(cx, cy); // establish the BLE connection without routing
    CHECK(frame().face.remote == RemoteState::ready && frame().rows[2].value == "None");
    panel(1);
    const auto phone = frame().face;
    CHECK(phone.active == Scene::phone && phone.playing);
    // A short LAN outage between a turn and dispatch cancels the batch.
    demo.turn(1, ++now);
    panel(1);
    panel(1);
    tick(2);
    CHECK(frame().face.volume == phone.volume);
    // Rendering can run before the next poll, such as after a suspended PC wakes.
    const auto stale = demo.snapshot(now + av::maxAge);
    CHECK(!stale.face.controls.playback && stale.rows[2].value == "None");

    panel(1); // cut an active Phone scene
    panel(4);
    demo.press(Key::play, Tool::none, ++now);
    demo.press(Key::mute, Tool::none, ++now);
    demo.press(Key::scene2, Tool::none, ++now);
    demo.turn(6, ++now);
    CHECK(frame().note == "0 presses   /   0 releases");
    tick(40);
    const auto offline = frame();
    CHECK(offline.rows[0].value == "Reading expired" && offline.rows[2].value == "None");
    CHECK(offline.face.view == View::remote && offline.face.remote == RemoteState::ready);
    CHECK(!offline.face.controls.volume && !offline.face.controls.playback && offline.face.volume == "--");
    CHECK(offline.face.progress == -1 && offline.face.time.empty() && offline.face.active == Scene::off);
    CHECK(offline.face.audio.empty() && offline.face.video.empty() && !offline.face.playing);
    capture(display, offline, "hid-offline");

    // A held tap selects the destination on release. Only a fresh tap
    // may trigger Play/Pause in the same place.
    CHECK(display.touch(cx, cy, true).key == Key::none);
    display.render(frame());
    CHECK(display.touch(cx, cy, true).key == Key::none);
    const auto pick = display.touch(cx, cy, false);
    CHECK(pick.key == Key::useRemote);
    demo.press(pick.key, pick.tool, ++now);
    display.render(frame());
    CHECK(frame().face.remote == RemoteState::active && frame().rows[3].value == "None");
    touch(cx, cy);
    CHECK(frame().face.notice == "Play / Pause sent" && frame().rows[2].value == "Phone");
    CHECK(frame().rows[0].value == "Reading expired" && frame().face.time.empty());
    capture(display, frame(), "hid-direct");
    tick(12);
    CHECK(frame().face.notice.empty() && frame().face.detail == "Playback unknown");
    touch(cx + 178, cy);
    CHECK(frame().rows[3].value == "Phone   Next");
    touch(cx - 178, cy);
    touch(cx, cy + 178); // exit
    panel(4);
    CHECK(frame().rows[2].value == "None" && frame().note == "3 presses   /   3 releases");
    touch(cx, cy);
    panel(7); // disconnect the phone
    panel(7);
    CHECK(frame().face.remote == RemoteState::ready && frame().rows[2].value == "None");
    panel(1);
    const auto restored = frame().face;
    CHECK(restored.active == Scene::phone && !restored.playing && restored.detail == phone.detail);
    CHECK(restored.volume == phone.volume && restored.muted == phone.muted);

    // A brief outage during a held key must also release the old route
    // when the destination before and after the interruption is identical.
    panel(5);
    panel(1);
    touch(cx, cy);
    CHECK(frame().hidDemo->held && !frame().face.controls.playback);
    panel(1);
    panel(5);
    CHECK(frame().note == "4 presses   /   4 releases" && frame().face.playing);

    // Phone and Shield can both be saved. A Phone key must never toggle
    // the simulated Shield, even as the original route comes back.
    panel(0);
    row(2);
    panel(0);
    row(3);
    row(4);
    panel(3);
    tick(60);
    CHECK(frame().face.playing && frame().rows[2].value == "Shield");
    panel(1);
    CHECK(frame().face.remote == RemoteState::saved);
    touch(cx, cy);
    CHECK(frame().face.remote == RemoteState::ready);
    touch(cx, cy);
    panel(5);
    CHECK(frame().hidDemo->held && frame().rows[3].value == "Phone   Play / Pause");
    panel(1);
    CHECK(frame().rows[2].value == "Shield" && frame().face.playing);
    CHECK(frame().note == "5 presses   /   5 releases");
    panel(5);
    CHECK(frame().face.playing && frame().face.controls.playback);
    panel(4);
    CHECK(frame().rows[3].value == "Shield   Play / Pause" && !frame().face.playing);

    // With no receiver, the top choice is the Shield. Selecting it cannot
    // play anything. The remote stays visible until Done or a route change.
    panel(1);
    CHECK(frame().face.view == View::remote && frame().rows[2].value == "None");
    touch(cx, cy - 178);
    CHECK(frame().face.view == View::keypad && frame().status == "Direct Shield");
    CHECK(frame().face.controls.navigation && !frame().face.controls.playback);
    CHECK(!frame().face.controls.volume && frame().rows[2].value == "None");
    touch(cx, cy); // Select
    demo.press(Key::scene1, Tool::none, ++now);
    CHECK(frame().face.view == View::remote && frame().status == "Routing paused");
    touch(cx, cy - 178);
    touch(cx, cy - 178); // Done
    CHECK(frame().face.view == View::remote);
    panel(1);
    CHECK(frame().face.view == View::home && !frame().face.playing);
}
} // namespace

void checkHid(Display& display) {
    HidTrial{display, HidDemo{}}.pairing();
    HidTrial{display, HidDemo{}}.outage();
}
} // namespace desktop_tests
