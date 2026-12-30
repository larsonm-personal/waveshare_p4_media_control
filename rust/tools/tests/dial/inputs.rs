//! A continuous sequence. Earlier playback, volume and restore decisions
//! form the initial conditions for the interrupted scene and shutdown.
use super::*;
use puck_dial::model::{Restore, Scene};

#[test]
fn room_inputs_and_interrupts() {
    Trace::new(cfg()).exercise();
}

impl Trace {
    fn exercise(&mut self) {
        self.player_keys();
        self.volume_and_reconnect();
        self.edit_outlets_and_restore();
        self.replace_shutdown();
        self.try_quiet_preset();
        self.lose_outlet_feedback();
    }

    fn player_keys(&mut self) {
        assert!(
            self.dial.run.host.log.lines.is_empty()
                && self.dial.face.playing
                && !self.dial.face.scene_tiles[1].selected
        );
        self.press(Key::PlayerKeypad);
        assert_eq!(self.dial.face.view, View::Keypad);
        self.turn(1); // Lose the connection before the volume batch can go out.
        self.event("n");
        assert!(self.dial.face.view == View::Home && !self.dial.face.controls.navigation);
        assert!(
            !self.dial.pending(self.now)
                && self.dial.face.time().is_empty()
                && !self.dial.face.controls.volume
        );
        self.tap(Key::Play, 233, 233);
        self.event("i");
        assert!(
            self.dial.run.host.seen.receiver.at(self.now) == Power::Unknown
                && self.dial.face.source == "Unknown"
        );
        self.event("n");
        assert!(self.dial.face.source == "CBL/SAT" && self.dial.face.time().is_empty());
        assert!(!self.dial.face.controls.playback && self.dial.face.controls.volume);
        self.settle();
        assert_eq!(self.dial.face.active, Scene::Roku);
        self.event("i");
        self.settle();
        assert_eq!(self.dial.face.active, Scene::Phone);
        assert!(self.dial.face.audio == "Stereo" && self.dial.face.detail == "Night Train");
        self.event("i");
        assert!(self.dial.face.detail.is_empty() && self.dial.face.video.is_empty());
        self.settle();
        assert_eq!(self.dial.face.active, Scene::Disc);
        let disc_time = self.dial.face.time().to_owned();
        self.event("n");
        self.event("i");
        self.event("n");
        assert!(self.dial.face.time().is_empty() && !self.dial.face.controls.playback);
        self.settle();
        assert!(self.dial.face.active == Scene::Shield && self.dial.face.time() != disc_time);
        assert!(
            self.count("Sent ") == 0 && self.count("Selected ") == 0 && self.count("retry") == 0
        );
        self.press(Key::PlayerKeypad);
        self.tap(Key::NavRight, 345, 233);
        assert!(
            self.dial.face.highlight == Key::NavRight
                && self.count("Sent Right to Shield via Android TV Remote model") == 1
        );
        self.tap(Key::NavBack, 121, 139);
        self.tap(Key::NavHome, 345, 139);
        assert!(
            self.dial.face.view == View::Keypad
                && self.count("Sent Back to Shield") == 1
                && self.count("Sent Home to Shield") == 1
        );
        self.tap(Key::Home, 233, 55);
        assert!(self.dial.face.view == View::Home && self.count("Sent Home to Shield") == 1);
        self.tap(Key::Play, 233, 233);
        assert!(!self.dial.face.playing);
        self.tap(Key::Play, 233, 233);
        assert!(self.dial.face.playing && self.count("Sent Play/Pause to Shield") == 2);
    }

    fn volume_and_reconnect(&mut self) {
        assert_eq!(self.dial.face.volume, "-32.0");
        self.turn(3);
        self.turn(-3);
        assert!(!self.dial.pending(self.now) && self.count("Sent Denon volume") == 0);
        self.turn(2);
        self.turn(1);
        self.tick();
        assert!(self.dial.face.volume == "-32.0" && self.dial.devices.avr.zone.db == Some(-32.));
        assert!(self.count("Sent Denon volume +1.5 dB to -30.5") == 1);
        self.tick();
        assert!(self.dial.face.volume == "-30.5" && self.dial.devices.avr.zone.db == Some(-30.5));
        self.tap(Key::Mute, 233, 54);
        assert!(!self.dial.face.muted);
        self.tick();
        assert!(self.dial.face.muted && self.count("Sent Denon mute on") == 1);
        self.tap(Key::Mute, 233, 54);
        self.tick();
        assert!(!self.dial.face.muted && self.count("Sent Denon mute off") == 1);

        self.event("b");

        self.event("h");

        assert_eq!(self.dial.face.volume, "-30.5");
        self.turn(-1);
        assert!(self.dial.face.volume == "--" && self.count("Sent Denon volume") == 1);
        self.tick();
        assert!(
            self.dial.face.volume == "-32.5"
                && self.count("Sent Denon volume -0.5 dB to -33.0") == 1
        );
        self.settle();
        assert_eq!(self.dial.face.volume, "-33.0");

        self.event("l");
        self.turn(1);
        self.tick();
        self.turn(2);
        self.settle();
        assert!(
            self.count("Refreshing without retry") == 1 && self.count("Sent Denon volume") == 3
        );
        assert!(
            self.dial
                .run
                .host
                .log
                .lines
                .back()
                .unwrap()
                .1
                .contains("Denon reported -32.5 dB, mute off")
        );
        assert!(self.dial.face.volume == "-32.5" && self.dial.devices.avr.zone.db == Some(-32.5));
    }

    fn edit_outlets_and_restore(&mut self) {
        // The picker returns to Home to show a volume change. The Settings list
        // consumes turns even at its limit or inside the confirmation dialog.
        self.tap(Key::Scenes, 233, 411);
        self.turn(-1);
        assert_eq!(self.dial.face.view, View::Home);
        self.settle();
        assert_eq!(self.dial.face.volume, "-33.0");
        self.tap(Key::Scenes, 233, 411);
        self.tap(Key::Settings, 233, 411);
        let before_scroll = self.dial.run.host.log.lines.len();
        self.tap(Key::TimeDisplay, 233, 263);
        self.turn(-6);
        assert!(
            self.dial.face.list.first == 2
                && !self.dial.pending(self.now)
                && self.dial.run.host.log.lines.len() == before_scroll
        );
        self.tap(Key::AudioInfo, 233, 263);
        self.turn(-12);
        self.tap(Key::Switches, 233, 263);
        self.tap(Key::Row1, 233, 143);
        assert_eq!(self.dial.face.menu.title, "Plug A");
        assert!(self.dial.face.menu.rows[1].note == "Off first  /  3 s before standby");
        self.tap(Key::Row1, 233, 143); // Link outlet
        assert!(self.dial.face.menu.title == "Link outlet" && self.dial.face.list.count == 5);
        self.turn(-1);
        self.tap(Key::Row3, 233, 263); // #4
        assert!(self.dial.face.menu.rows[1].title == "#4  Side table");
        self.tap(Key::None, 233, 263); // Double tap cannot confirm.
        self.tap(Key::Back, 233, 411);
        assert!(self.dial.face.menu.title == "Link outlet" && self.dial.face.list.first == 1);
        self.tap(Key::Row1, 233, 143); // #2, same label as #1
        self.tap(Key::Row3, 233, 263);
        assert!(self.dial.face.menu.rows[0].title == "#2  Media rack");
        self.tap(Key::Back, 233, 411);
        assert!(self.dial.face.menu.rows[0].note == "sub_a  /  Demo #2");
        self.tap(Key::Row2, 233, 203); // Plug B cannot take A's choice.
        self.tap(Key::Row1, 233, 143);
        assert!(
            self.dial.face.list.count == 4
                && self.dial.face.menu.rows[1].title == "#3  Reading lamp"
        );
        self.tap(Key::Back, 233, 411);
        self.tap(Key::Back, 233, 411);
        self.tap(Key::Row1, 233, 143);
        self.tap(Key::Row1, 233, 143);
        self.tap(Key::Row2, 233, 203); // Replace #2 with #1
        assert_eq!(self.dial.face.menu.title, "Replace outlet?");
        self.tap(Key::Row3, 233, 263);
        assert!(self.dial.face.menu.rows[0].title == "#1  Media rack");
        self.tap(Key::Row1, 233, 143);
        self.tap(Key::Row1, 233, 143);
        assert_eq!(self.dial.face.menu.title, "Unlink outlet?");
        self.tap(Key::Row3, 233, 263);
        assert!(self.dial.face.menu.rows[0].title == "Link outlet");
        self.turn(-2);
        self.tap(Key::Row3, 233, 263);
        assert!(
            self.dial.face.menu.title == "Shield"
                && self.dial.face.menu.rows[1].title == "Audio on"
        );
        assert!(self.dial.face.menu.rows[2].note == "At least 3 s before switch on");
        self.tap(Key::Back, 233, 411);
        assert_eq!(self.dial.face.list.first, 2);
        self.turn(-10);
        self.tap(Key::Row4, 233, 323);
        assert_eq!(self.dial.face.menu.title, "Scene template");
        self.tap(Key::Back, 233, 411);
        self.tap(Key::Back, 233, 411);
        self.tap(Key::Back, 233, 411);
        assert!(self.dial.face.view == View::Settings && self.dial.face.volume == "-33.0");
        assert_eq!(self.dial.run.host.log.lines.len(), before_scroll);
        self.tap(Key::RestoreDefaults, 233, 323);
        self.turn(2);
        assert!(self.dial.face.restore == Restore::Confirm && self.dial.face.list.first == 4);
        self.tap(Key::CancelDefaults, 233, 411);
        assert!(
            !self.dial.face.settings.show_audio
                && self.dial.face.settings.elapsed
                && self.dial.run.host.log.lines.len() == before_scroll
        );
        self.tap(Key::RestoreDefaults, 233, 323);
        self.tap(Key::ConfirmDefaults, 233, 263);
        assert!(
            self.dial.face.view == View::Home
                && self.dial.face.settings.show_audio
                && !self.dial.face.settings.elapsed
        );
        assert!(self.dial.face.volume == "-33.0" && self.count("Restored factory defaults") == 1);
    }

    fn replace_shutdown(&mut self) {
        self.shutdown();
        self.tap(Key::Scene3, 130, 336);
        assert!(self.dial.run.host.status().phase == Phase::Finishing);
        assert!(
            self.dial.face.source == "Media Player" && self.dial.face.audio == "Switching to Roku"
        );
        assert!(!self.dial.face.controls.playback);
        self.settle();
        assert_eq!(self.dial.face.active, Scene::Roku);

        self.shutdown();
        self.tick();
        assert!(self.dial.run.host.status().phase == Phase::Lead);
        // Change course on the last tick before the receiver would turn off.
        let delay = self.dial.run.host.status().remaining;
        for _ in (125..delay).step_by(125) {
            self.tick();
        }
        assert!(
            self.dial.run.host.status().phase == Phase::Lead
                && self.dial.run.host.status().remaining <= 125
        );
        self.tap(Key::Scene2, 336, 130);
        self.settle();
        assert_eq!(self.dial.face.active, Scene::Shield);
        assert_eq!(self.dial.face.preset, "Shield");
        self.event("i");
        assert!(self.dial.face.preset.is_empty());
        self.settle();
        self.event("i");
        self.settle();
        self.tap(Key::Play, 233, 233);
        self.tap(Key::Next, 411, 233);
        assert!(!self.dial.face.playing && self.dial.face.detail == "Blue Hour");
        assert!(self.dial.snapshot(self.now).note == "Up next   Old Town");
        self.event("n");
        assert!(self.dial.face.audio == "Disconnected" && self.dial.face.detail.is_empty());
        self.event("n");
        assert!(!self.dial.face.playing && self.dial.face.detail == "Blue Hour");
        assert!(self.count("Sent Denon off") == 0);

        self.shutdown();
        self.settle();
        assert!(self.count("Sent Denon off") == 1);
        assert!(self.dial.run.host.seen.receiver.at(self.now) == Power::Off);
        assert!(self.dial.face.source == "Room" && self.dial.face.audio == "Room off");
        assert!(
            self.dial.face.detail.is_empty()
                && self.dial.face.time().is_empty()
                && !self.dial.face.warning
        );
        let after_shutdown = self.dial.run.host.log.lines.len();
        self.turn(1);
        assert!(
            self.dial.face.view == View::Scenes
                && !self.dial.pending(self.now)
                && self.dial.run.host.log.lines.len() == after_shutdown
        );
        self.event("n");
        self.tap(Key::Home, 233, 54);
        assert!(self.dial.face.view == View::Home && self.dial.face.source == "Unknown");
        self.event("n");
        assert!(self.dial.face.view == View::Scenes && !self.dial.face.can_turn_off);
    }

    fn try_quiet_preset(&mut self) {
        // A quiet Shield preset can be tried even with all four tiles occupied.
        // Neither scrolling, changing source nor returning to the draft runs it.
        let before_draft = self.dial.run.host.log.lines.len();
        self.tap(Key::Settings, 233, 411);
        self.turn(-12);
        self.tap(Key::Switches, 233, 263);
        self.tap(Key::Row3, 233, 263);
        assert_eq!(self.dial.face.menu.title, "Choose source");
        self.tap(Key::Row2, 233, 203);
        assert!(
            self.dial.face.menu.rows[0].note == "Shield"
                && self.dial.face.menu.rows[2].note == "Audio on"
        );
        self.tap(Key::Row3, 233, 263);
        assert!(!self.dial.face.menu.rows[0].opens && self.dial.face.menu.rows[1].opens);
        self.tap(Key::Row2, 233, 203); // Remove Audio on.
        self.tap(Key::Back, 233, 411);
        self.tap(Key::Row2, 233, 203);
        self.tap(Key::None, 233, 203); // Audio on is never valid in Before.
        self.tap(Key::Row1, 233, 143);
        self.tap(Key::Back, 233, 411);
        self.tap(Key::Row1, 233, 143);
        self.tap(Key::Row1, 233, 143);
        assert!(
            self.dial.face.menu.rows[0].note == "Blu-ray"
                && self.dial.face.menu.rows[1].note == "Audio off"
                && self.dial.face.menu.rows[2].note == "None"
        );
        self.tap(Key::Row1, 233, 143);
        self.tap(Key::Row2, 233, 203);
        self.tap(Key::Back, 233, 411);
        assert!(self.dial.face.menu.rows[2].title == "Resume draft");
        self.tap(Key::Row3, 233, 263);
        assert!(
            self.dial.face.menu.rows[1].note == "Audio off"
                && self.dial.face.menu.rows[2].note == "None"
        );
        self.tap(Key::Row4, 233, 323);
        assert!(
            self.dial.face.menu.rows[1].title == "Plug A  /  Unlinked"
                && self.dial.face.menu.rows[2].note == "Before  /  Off  /  Required"
        );
        assert!(self.dial.run.host.log.lines.len() == (before_draft));
        self.tap(Key::Row1, 233, 143);
        self.settle();
        assert!(self.count("Selected Shield draft") == 1 && self.count("Shield draft ready") == 1);
        assert!(self.dial.face.active == Scene::Shield && !self.dial.face.scene_tiles[1].selected);
        assert!(self.dial.face.source == "Shield" && self.dial.face.preset == "Shield draft");
        assert!(
            self.dial
                .run
                .host
                .seen
                .switches
                .iter()
                .all(|o| o.at(self.now) == Power::Off)
        );
        self.tap(Key::Scenes, 233, 411);
        self.tap(Key::Scene2, 336, 130); // Original Shield still requests both plugs on.
        assert!(self.dial.face.preset.is_empty());
        self.settle();
        assert!(self.dial.face.scene_tiles[1].selected && self.dial.face.preset == "Shield");
        assert!(
            self.dial
                .run
                .host
                .seen
                .switches
                .iter()
                .all(|o| o.at(self.now) == Power::On)
        );
    }

    fn lose_outlet_feedback(&mut self) {
        // A fault on the running room follows the real worker clock. No
        // fast-forward or extra scene selection comes from the monitor.
        let stopped = self.count("Stopped. Plug B timed out");
        let standby = self.count("Sent Denon off");
        let plug_b = self.count("Sent Plug B off");
        self.event("s 1 stuck");

        self.shutdown();
        for _ in 0..110 {
            if !self.dial.pending(self.now) {
                break;
            }
            self.tick();
        }
        assert!(!self.dial.pending(self.now) && self.dial.run.host.status().phase == Phase::Failed);
        assert!(
            self.count("Sent Plug B off") == plug_b + 3
                && self.count("Stopped. Plug B timed out") == stopped + 1
        );
        self.event("s 1 normal");

        self.tick();
        assert!(
            self.count("Sent Denon off") == standby && self.count("Sent Plug B off") == plug_b + 3
        );
        assert!(self.dial.face.can_retry_off);
        self.tap(Key::RetryOff, 233, 233);
        assert!(!self.dial.face.can_retry_off);
        self.settle();
        assert!(
            self.count("Sent Denon off") == standby + 1
                && self.count("Sent Plug B off") == plug_b + 4
        );
    }
}
