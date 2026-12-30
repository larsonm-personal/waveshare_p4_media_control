use super::*;
use puck_desktop::views::hid;
use puck_product::sim::hid::Panel;
struct Bluetooth<'a, 'b> {
    rig: &'a mut Rig<'b>,
    panel: Panel,
    now: u64,
}
impl<'a, 'b> Bluetooth<'a, 'b> {
    fn new(rig: &'a mut Rig<'b>) -> Self {
        Self {
            rig,
            panel: Panel::new(0),
            now: 0,
        }
    }
    fn frame(&self) -> Dashboard {
        hid::snapshot(&self.panel, self.now)
    }
    fn tick(&mut self, n: usize) {
        for _ in 0..n {
            self.now += 125;
            self.panel.tick(self.now);
        }
    }
    fn press(&mut self, key: Key, tool: Tool) {
        self.now += 1;
        hid::press(&mut self.panel, key, tool, self.now);
    }
    #[track_caller]
    fn touch(&mut self, x: i32, y: i32) {
        self.rig.render(&self.frame());
        let tap = self.rig.tap(x, y);
        assert!(
            tap.key != Key::None || tap.tool != Tool::None,
            "missing control at {x},{y}"
        );
        self.press(tap.key, tap.tool);
    }
    #[track_caller]
    fn row(&mut self, n: i32) {
        self.touch(CX, CY - 90 + (n - 1) * 60);
    }
    #[track_caller]
    fn panel(&mut self, n: i32) {
        self.touch(706 + 156 * (n % 2), 425 + 54 * (n / 2));
    }
    fn pairing(&mut self) {
        self.tick(12);
        assert!(
            self.frame().face.menu.title == "Bluetooth" && self.frame().rows[0].1 == "Bluetooth"
        );
        self.rig.capture(&self.frame(), "hid-pair");
        self.row(1);
        self.panel(1); // mismatched code
        assert!(self.frame().hid_demo.unwrap().comparison == "482 160");
        self.row(3); // even an accidental accept fails the simulated exchange
        assert!(self.frame().status == "Code mismatch");
        self.row(1);
        self.panel(0);
        self.rig.capture(&self.frame(), "hid-confirm");
        self.row(4);
        assert!(self.frame().status == "Pairing canceled");
        self.row(1);
        self.panel(0);
        self.rig.render(&self.frame());
        self.rig.display.touch(CX, CY + 30, true); // hold Codes match across the timeout
        self.now += 60000;
        self.panel.tick(self.now);
        self.rig.render(&self.frame());
        assert!(self.rig.display.touch(CX, CY + 30, false).key == Key::None);
        assert!(
            self.frame().status == "Pairing timed out"
                && !self.frame().hid_demo.unwrap().player_saved
        );
        self.row(1);
        self.panel(0);
        self.row(3);
        assert!(self.frame().status == "Phone paired");
        self.row(3);
        self.row(2);
        self.rig.capture(&self.frame(), "hid-clicker");
        self.panel(3); // Volume is not a learnable playback button.
        assert!(
            self.frame().hid_demo.unwrap().testing
                && !self.frame().hid_demo.unwrap().clicker_saved
                && self.frame().status == "Try a media key"
        );
        self.panel(2); // learn Previous, initially mapped to Play / Pause
        assert!(self.frame().status == "Clicker linked" && self.frame().rows[3].1 == "None");
        self.row(4);
        assert!(self.frame().face.controls.playback && self.frame().face.playing);
        let volume = self.frame().face.volume;
        self.press(Key::None, Tool::TestNext); // a different physical button
        assert!(self.frame().note == "0 presses   /   0 releases" && self.frame().face.playing);
        self.now += 1;
        self.panel.turn(-1, self.now);
        assert!(self.frame().face.volume == volume);
        self.tick(2); // Dispatch and confirm without sending a Bluetooth media key.
        assert!(self.frame().face.volume != volume && self.frame().rows[3].1 == "None");
        self.touch(CX, CY);
        assert!(!self.frame().face.playing && self.frame().rows[3].1 == "Phone   Play / Pause");
        assert!(self.frame().note == "1 press   /   1 release");
        self.panel(4);
        assert!(self.frame().face.playing);
        self.panel(4);
        self.rig.capture(&self.frame(), "hid-phone");

        // Changing a binding affects only the clicker. A lost input releases its key.
        self.panel(0);
        self.row(3);
        assert!(self.frame().face.menu.rows[1].note == "Previous  >  Play / Pause");
        self.rig.capture(&self.frame(), "hid-binding");
        self.row(2);
        assert!(self.frame().face.menu.rows[1].note == "Previous  >  Next");
        self.row(4);
        self.row(4); // cancel choosing a replacement button
        assert!(self.frame().face.menu.rows[1].note == "Previous  >  Next");
        self.row(4);
        self.panel(0);
        assert!(self.frame().face.menu.rows[1].note == "Play / Pause  >  Next");
        self.touch(CX, CY + 175); // Back to all devices
        self.row(4);
        self.panel(5);
        assert!(self.frame().hid_demo.unwrap().held && self.frame().rows[3].1 == "Phone   Next");
        assert!(!self.frame().face.playing && self.frame().face.detail == "Blue Hour");
        self.panel(6);
        assert!(
            !self.frame().hid_demo.unwrap().held
                && self.frame().note == "4 presses   /   4 releases"
        );
        self.panel(6);
        self.panel(7);
        assert!(!self.frame().face.controls.playback);
        self.rig.render(&self.frame());
        assert!(self.rig.tap(CX, CY).key == Key::None);
        self.panel(4);
        self.panel(7);
        assert!(self.frame().face.controls.playback && !self.frame().face.playing);
        assert!(self.frame().note == "4 presses   /   4 releases");

        // Use the on-dial route back to setup. Pairing Shield does not select its scene.
        self.touch(CX, CY + 175);
        self.touch(CX, CY + 175);
        assert!(self.frame().face.menu.title == "Bluetooth");
        self.row(2);
        self.panel(0);
        self.row(3);
        self.row(4);
        assert!(self.frame().rows[2].1 == "Phone");
        self.panel(5);
        self.panel(3);
        assert!(!self.frame().face.controls.playback && self.frame().rows[2].1 == "None");
        self.tick(60);
        assert!(self.frame().rows[2].1 == "Shield" && self.frame().hid_demo.unwrap().held);
        assert!(self.frame().note == "5 presses   /   5 releases");
        self.panel(5);
        self.touch(CX, CY);
        assert!(self.frame().rows[3].1 == "Shield   Play / Pause" && !self.frame().face.playing);
        self.panel(0);
        self.row(2);
        self.row(3);
        self.row(4); // keep it
        assert!(self.frame().face.menu.title == "Shield");
        self.row(3);
        self.row(3); // forget it
        self.row(4);
        assert!(!self.frame().face.controls.playback && self.frame().hid_demo.unwrap().clicker_on);
        self.panel(2);
        self.tick(60);
        assert!(self.frame().rows[2].1 == "Phone");

        // An unplugged player cannot receive key-up. Reconnection must not
        // deliver the old key, even though the input is still physically held.
        self.panel(5);
        self.panel(7);
        assert!(self.frame().status == "Phone disconnected" && self.frame().hid_demo.unwrap().held);
        let before = self.frame().face.detail;
        self.panel(7);
        assert!(!self.frame().face.controls.playback);
        self.panel(5);
        assert!(self.frame().face.controls.playback && self.frame().face.detail == before);
        assert!(self.frame().note == "7 presses   /   6 releases");
    }

    fn outage(&mut self) {
        self.tick(12);
        self.row(4);
        self.panel(1); // lose the LAN before any pairing
        assert!(self.frame().face.remote == RemoteState::Unpaired);
        self.touch(CX, CY);
        assert!(self.frame().face.menu.title == "Bluetooth");
        self.row(1);
        self.panel(0);
        self.row(3);
        self.row(3);
        self.row(2);
        self.panel(0);
        self.row(4);
        assert!(self.frame().face.remote == RemoteState::Saved);
        self.touch(CX, CY); // establish the BLE connection without routing
        assert!(self.frame().face.remote == RemoteState::Ready && self.frame().rows[2].1 == "None");
        self.panel(1);
        let phone = self.frame().face;
        assert!(phone.active == Scene::Phone && phone.playing);
        // A short LAN outage between a turn and dispatch cancels the batch.
        self.now += 1;
        self.panel.turn(1, self.now);
        self.panel(1);
        self.panel(1);
        self.tick(2);
        assert!(self.frame().face.volume == phone.volume);
        // Rendering can run before the next poll, such as after a suspended PC wakes.
        let stale = hid::snapshot(&self.panel, self.now + puck_policy::scene::MAX_AGE);
        assert!(!stale.face.controls.playback && stale.rows[2].1 == "None");

        self.panel(1); // cut an active Phone scene
        self.panel(4);
        self.press(Key::Play, Tool::None);
        self.press(Key::Mute, Tool::None);
        self.press(Key::Scene2, Tool::None);
        self.now += 1;
        self.panel.turn(6, self.now);
        assert!(self.frame().note == "0 presses   /   0 releases");
        self.tick(40);
        let offline = self.frame();
        assert!(offline.rows[0].1 == "Reading expired" && offline.rows[2].1 == "None");
        assert!(offline.face.view == View::Remote && offline.face.remote == RemoteState::Ready);
        assert!(
            !offline.face.controls.volume
                && !offline.face.controls.playback
                && offline.face.volume == "--"
        );
        assert!(
            offline.face.progress == -1
                && offline.face.time.is_empty()
                && offline.face.active == Scene::Off
        );
        assert!(
            offline.face.audio.is_empty() && offline.face.video.is_empty() && !offline.face.playing
        );
        self.rig.capture(&offline, "hid-offline");

        // A held tap selects the destination on release. Only a fresh tap
        // may trigger Play/Pause in the same place.
        assert!(self.rig.display.touch(CX, CY, true).key == Key::None);
        self.rig.render(&self.frame());
        assert!(self.rig.display.touch(CX, CY, true).key == Key::None);
        let pick = self.rig.display.touch(CX, CY, false);
        assert!(pick.key == Key::UseRemote);
        self.press(pick.key, pick.tool);
        self.rig.render(&self.frame());
        assert!(
            self.frame().face.remote == RemoteState::Active && self.frame().rows[3].1 == "None"
        );
        self.touch(CX, CY);
        assert!(
            self.frame().face.notice == "Play / Pause sent" && self.frame().rows[2].1 == "Phone"
        );
        assert!(self.frame().rows[0].1 == "Reading expired" && self.frame().face.time.is_empty());
        self.rig.capture(&self.frame(), "hid-direct");
        self.tick(12);
        assert!(
            self.frame().face.notice.is_empty() && self.frame().face.detail == "Playback unknown"
        );
        self.touch(CX + 178, CY);
        assert!(self.frame().rows[3].1 == "Phone   Next");
        self.touch(CX - 178, CY);
        self.touch(CX, CY + 178); // exit
        self.panel(4);
        assert!(
            self.frame().rows[2].1 == "None" && self.frame().note == "3 presses   /   3 releases"
        );
        self.touch(CX, CY);
        self.panel(7); // disconnect the phone
        self.panel(7);
        assert!(self.frame().face.remote == RemoteState::Ready && self.frame().rows[2].1 == "None");
        self.panel(1);
        let restored = self.frame().face;
        assert!(
            restored.active == Scene::Phone && !restored.playing && restored.detail == phone.detail
        );
        assert!(restored.volume == phone.volume && restored.muted == phone.muted);

        // A brief outage during a held key must also release the old route
        // when the destination before and after the interruption is identical.
        self.panel(5);
        self.panel(1);
        self.touch(CX, CY);
        assert!(self.frame().hid_demo.unwrap().held && !self.frame().face.controls.playback);
        self.panel(1);
        self.panel(5);
        assert!(self.frame().note == "4 presses   /   4 releases" && self.frame().face.playing);

        // Phone and Shield can both be saved. A Phone key must never toggle
        // the simulated Shield, even as the original route comes back.
        self.panel(0);
        self.row(2);
        self.panel(0);
        self.row(3);
        self.row(4);
        self.panel(3);
        self.tick(60);
        assert!(self.frame().face.playing && self.frame().rows[2].1 == "Shield");
        self.panel(1);
        assert!(self.frame().face.remote == RemoteState::Saved);
        self.touch(CX, CY);
        assert!(self.frame().face.remote == RemoteState::Ready);
        self.touch(CX, CY);
        self.panel(5);
        assert!(
            self.frame().hid_demo.unwrap().held && self.frame().rows[3].1 == "Phone   Play / Pause"
        );
        self.panel(1);
        assert!(self.frame().rows[2].1 == "Shield" && self.frame().face.playing);
        assert!(self.frame().note == "5 presses   /   5 releases");
        self.panel(5);
        assert!(self.frame().face.playing && self.frame().face.controls.playback);
        self.panel(4);
        assert!(self.frame().rows[3].1 == "Shield   Play / Pause" && !self.frame().face.playing);

        // With no receiver, the top choice is the Shield. Selecting it cannot
        // play anything. The remote stays visible until Done or a route change.
        self.panel(1);
        assert!(self.frame().face.view == View::Remote && self.frame().rows[2].1 == "None");
        self.touch(CX, CY - 178);
        assert!(self.frame().face.view == View::Keypad && self.frame().status == "Direct Shield");
        assert!(self.frame().face.controls.navigation && !self.frame().face.controls.playback);
        assert!(!self.frame().face.controls.volume && self.frame().rows[2].1 == "None");
        self.touch(CX, CY); // Select
        self.press(Key::Scene1, Tool::None);
        assert!(self.frame().face.view == View::Remote && self.frame().status == "Routing paused");
        self.touch(CX, CY - 178);
        self.touch(CX, CY - 178); // Done
        assert!(self.frame().face.view == View::Remote);
        self.panel(1);
        assert!(self.frame().face.view == View::Home && !self.frame().face.playing);
    }
}
pub fn check(rig: &mut Rig<'_>) {
    Bluetooth::new(rig).pairing();
    Bluetooth::new(rig).outage();
}
