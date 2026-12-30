//! One continuous desktop rehearsal. Run the same command parser and
//! LVGL gestures as the serial console and keep the frame order stable.
use super::*;
use puck_dial::model::{Restore, Scene};
use puck_room::{Device, Phase, Power};

impl Trace<'_, sim::Dial> {
    fn pending(&self) -> bool {
        self.dial.pending(self.time)
    }
    fn settle(&mut self) -> bool {
        for _ in 0..120 {
            if !self.pending() {
                break;
            }
            self.command("w");
        }
        !self.pending() && self.dial.run.host.status().phase == Phase::Ready
    }

    pub(super) fn exercise(&mut self) {
        self.playback_and_volume();
        self.wake_and_lost_reply();
        self.scroll_settings();
        self.switch_sources();
        self.shield_keypad();
        self.link_outlets();
        self.restore_defaults();
        self.edit_faults_without_redraw();
        self.interrupt_shutdown();
        self.reconnect_after_remote_changes();
        self.try_scene_draft();
        self.tv_standby_and_stuck_plug();
    }

    fn playback_and_volume(&mut self) {
        assert!(self.dial.face.playing && self.dial.face.volume == "-32.0");
        self.command("t 0 0");
        assert_eq!(self.revision, 1);
        self.command("t 233 54");
        assert!(!self.dial.face.muted && self.pending());
        assert!(self.settle() && self.dial.face.muted);
        self.command("t 233 54");
        assert!(self.settle() && !self.dial.face.muted);
        self.command("d 233 233");
        self.command("d 233 233");
        self.command("u 233 233");
        assert!(!self.dial.face.muted && !self.dial.face.playing);
        self.command("k 2");
        self.command("k -2");
        assert!(!self.pending() && self.dial.face.volume == "-32.0");
        self.command("k -3");
        assert!(self.dial.face.volume == "-32.0" && self.pending());
        self.command("w");
        assert!(self.dial.face.volume == "-32.0" && self.pending());
        assert!(self.settle() && self.dial.face.volume == "-33.5");
        self.command("k 150");
        assert!(self.settle() && self.dial.face.volume == "-30.5");
        self.command("k -220");
        assert!(self.settle() && self.dial.face.volume == "-33.5");
        self.command("k 3");
        assert!(self.settle() && self.dial.face.volume == "-32.0");
    }

    fn wake_and_lost_reply(&mut self) {
        self.command("b");
        assert_eq!(self.dial.face.screen, Mode::Dark);
        self.command("t 233 233");
        assert!(self.dial.face.screen == Mode::Awake && !self.dial.face.playing);
        self.command("b");
        self.command("h"); // The handheld changed the receiver during screen off.
        assert!(self.dial.face.volume == "-32.0" && self.dial.face.screen == Mode::Dark);
        self.command("k 1");
        assert!(
            self.dial.face.screen == Mode::Awake && self.dial.face.volume == "--" && self.pending()
        );
        self.command("w");
        assert!(self.dial.face.volume == "-34.0" && self.pending());
        assert!(self.settle() && self.dial.face.volume == "-33.5");
        self.command("l"); // Lose one reply. Do not replay the queued turn.
        self.command("k -1");
        self.command("w");
        self.command("k 3");
        assert!(self.settle() && self.dial.face.volume == "-34.0");
    }

    fn scroll_settings(&mut self) {
        self.command("d 233 411");
        self.command("d 233 411");
        self.command("u 233 411");
        assert_eq!(self.dial.face.view, View::Scenes);
        self.command("t 233 411");
        assert_eq!(self.dial.face.view, View::Settings);
        self.command("d 233 320");
        self.command("c");
        assert!(
            self.dial.face.list.first == 0
                && self.dial.face.settings.volume_ring
                && self.dial.face.settings.show_audio
        );
        self.command("d 233 320");
        self.command("d 233 220");
        assert_eq!(self.dial.face.list.position(), 100);
        self.command("u 233 220");
        assert!(
            self.dial.face.list.position() == 100
                && self.dial.face.settings.volume_ring
                && self.dial.face.settings.show_audio
        );
        self.command("t 233 263");
        assert!(!self.dial.face.settings.show_audio);
        self.command("k 1");
        assert!(
            self.dial.face.list.position() == 80
                && self.dial.face.volume == "-34.0"
                && !self.pending()
        );
    }

    fn switch_sources(&mut self) {
        self.command("t 233 411");
        self.command("t 336 336");
        assert!(self.pending() && !self.dial.face.controls.playback);
        assert!(self.settle());
        assert!(
            self.dial.face.active == Scene::Phone
                && self.dial.face.view == View::Home
                && self.dial.face.video.is_empty()
        );
        assert!(self.dial.face.audio == "Stereo" && self.dial.face.detail == "Night Train");
        self.command("t 411 233");
        assert!(self.dial.face.percentage() == Some(48) && self.dial.face.detail == "Blue Hour");
        self.command("t 55 233");
        assert!(self.dial.face.percentage() == Some(38) && self.dial.face.detail == "Night Train");
        self.command("t 233 411");
        self.command("t 233 233");
        assert!(
            self.dial.face.active == Scene::Off
                && !self.dial.face.can_turn_off
                && self.dial.face.detail != "Night Train"
        );
        assert!(self.settle());
        assert!(
            self.dial.face.source == "Room"
                && self.dial.face.audio == "Room off"
                && self.dial.face.detail.is_empty()
        );
        self.command("t 130 130");
        assert!(self.settle());
        assert!(
            self.dial.face.active == Scene::Disc
                && self.dial.face.controls.playback
                && !self.dial.face.video.is_empty()
        );
    }

    fn shield_keypad(&mut self) {
        self.command("t 233 411");
        self.command("t 336 130");
        assert!(self.settle());
        assert_eq!(self.dial.face.active, Scene::Shield);
        self.command("r");
        assert!(self.dial.face.view == View::Keypad && self.dial.face.controls.navigation);
        self.command("t 345 233");
        assert_eq!(self.dial.face.highlight, Key::NavRight);
        self.command("t 233 233");
        assert!(self.dial.face.highlight == Key::Select && self.dial.face.playing);
        self.command("d 233 411");
        self.command("d 233 411");
        self.command("u 233 411");
        assert!(!self.dial.face.playing && self.dial.face.highlight == Key::Play);
        self.command("t 121 139");
        assert!(self.dial.face.highlight == Key::NavBack && self.dial.face.view == View::Keypad);
        self.command("t 345 139");
        assert!(self.dial.face.highlight == Key::NavHome && self.dial.face.view == View::Keypad);
        self.command("t 233 55");
        assert!(
            self.dial.face.view == View::Home
                && self.dial.face.controls.navigation
                && self.dial.face.highlight == Key::None
        );
    }

    fn link_outlets(&mut self) {
        self.command("t 233 411");
        self.command("t 233 411");
        self.command("k -15");
        assert_eq!(self.dial.face.list.first, 4);
        self.command("t 233 263");
        assert!(self.dial.face.view == View::Switches && self.dial.face.menu.title == "Switches");
        self.command("t 233 203");
        assert!(
            self.dial.face.menu.title == "Plug B" && self.dial.face.menu.rows[2].title == "All off"
        );
        self.command("t 233 143");
        self.command("k -1");
        self.command("t 233 263");
        assert!(
            self.dial.face.menu.title == "Link outlet?"
                && self.dial.face.menu.rows[1].title == "#4  Side table"
        );
        self.command("t 233 263");
        assert_eq!(self.dial.face.menu.title, "Link outlet?");
        self.command("t 233 323");
        assert!(
            self.dial.face.menu.title == "Plug B"
                && self.dial.face.menu.rows[0].title == "#4  Side table"
        );
        self.command("t 233 143");
        self.command("t 233 143");
        self.command("t 233 263");
        assert_eq!(self.dial.face.menu.rows[0].title, "Link outlet");
        self.command("k -2");
        self.command("t 233 263");
        assert!(
            self.dial.face.menu.title == "Shield"
                && self.dial.face.menu.rows[1].title == "Audio on"
        );
        self.command("t 233 411");
        assert!(self.dial.face.menu.title == "Plug B" && self.dial.face.list.first == 2);
        self.command("t 233 411");
        self.command("t 233 411");
        assert!(
            self.dial.face.view == View::Settings
                && self.dial.face.list.first == 4
                && self.dial.face.volume == "-34.0"
        );
    }

    fn restore_defaults(&mut self) {
        self.command("t 233 323");
        assert_eq!(self.dial.face.restore, Restore::Confirm);
        self.command("t 233 411"); // Cancel keeps the current preferences.
        assert!(self.dial.face.restore == Restore::Ready && !self.dial.face.settings.show_audio);
        self.command("t 233 323");
        self.command("t 233 263");
        assert!(
            self.dial.face.view == View::Home
                && self.dial.face.active == Scene::Shield
                && self.dial.face.settings.show_audio
        );
        assert!(
            self.dial.face.list.first == 0
                && !self.dial.face.playing
                && self.dial.face.volume == "-34.0"
                && !self.dial.face.scene_tiles[1].selected
        );
    }

    fn edit_faults_without_redraw(&mut self) {
        self.command("t 233 233");
        let before_trial = self.revision;
        for command in [
            "f",
            "f 0 normal",
            "f 1 slow",
            "f 0 lost",
            "f 1 stale",
            "f 0 stuck",
            "f 99 lost",
            "f 1 invalid",
            "f x stuck",
        ] {
            self.command(command);
            // Changing a simulated fault must leave the frame unchanged.
            assert!(
                self.revision == before_trial
                    && !self.pending()
                    && self.dial.face.active == Scene::Shield
            );
        }
        assert!(
            self.dial.face.view == View::Home
                && self.dial.face.playing
                && self.dial.face.volume == "-34.0"
        );
    }

    fn interrupt_shutdown(&mut self) {
        // Replace shutdown while the second plug request is outstanding.
        self.command("t 233 411");
        self.command("t 233 233");
        self.command("f 1 lost"); // Do not borrow a pending scene's write.
        self.command("w");
        assert!(
            self.dial
                .run
                .host
                .status()
                .command
                .outlet()
                .is_some_and(|o| o.slot == 1)
        );
        self.command("t 130 336");
        assert!(
            self.dial.run.host.status().phase == Phase::Finishing
                && !self.dial.face.controls.playback
        );
        assert!(self.dial.face.audio == "Switching to Roku" && self.dial.face.video.is_empty());
        assert!(self.settle() && self.dial.face.active == Scene::Roku);

        // Replace another shutdown during the off lead. Keep the receiver on.
        self.command("t 233 411");
        self.command("t 233 233");
        self.command("w");
        self.command("w");
        assert!(
            self.dial.run.host.status().phase == Phase::Lead
                && self.dial.face.notice == "Denon off"
        );
        let countdown_frame = self.revision;
        let delay = self.dial.run.host.status().remaining;
        for _ in (125..delay).step_by(125) {
            self.command("w");
        }
        assert!(
            self.dial.run.host.status().phase == Phase::Lead && self.dial.face.detail == "in 1 s"
        );
        assert_eq!(self.revision, countdown_frame + 2);
        self.command("t 336 130");
        assert!(
            self.settle()
                && self.dial.face.active == Scene::Shield
                && self.dial.face.controls.playback
        );
        assert!(self.dial.face.scene_tiles[1].selected && self.dial.face.preset == "Shield");
    }

    fn reconnect_after_remote_changes(&mut self) {
        self.command("r");
        self.command("n");
        assert!(self.dial.face.preset.is_empty());
        assert!(
            self.dial.face.view == View::Home
                && self.dial.face.source == "Unknown"
                && self.dial.face.audio == "Disconnected"
        );
        assert!(
            self.dial.face.time().is_empty()
                && self.dial.face.video.is_empty()
                && self.dial.face.progress.is_none()
                && !self.dial.face.controls.volume
        );
        self.command("i");
        self.command("i");
        self.command("i"); // Shield -> Roku -> Phone -> Blu-ray on the remote.
        assert!(
            self.dial.face.active == Scene::Off
                && !self.dial.face.controls.playback
                && !self.pending()
        );
        self.command("n");
        assert!(
            self.dial.face.source == "Blu-ray"
                && self.dial.face.time().is_empty()
                && !self.dial.face.controls.playback
        );
        assert!(
            self.settle()
                && self.dial.face.active == Scene::Disc
                && !self.dial.face.scene_tiles[0].selected
        );
        let disc_time = self.dial.face.time().to_owned();
        self.command("n");
        self.command("i"); // Disc -> Shield while disconnected.
        self.command("n");
        assert!(
            self.dial.face.source == "Media Player"
                && self.dial.face.time().is_empty()
                && self.dial.face.video.is_empty()
        );
        assert!(
            self.settle()
                && self.dial.face.active == Scene::Shield
                && !self.dial.face.scene_tiles[1].selected
        );
        assert!(!self.dial.face.time().is_empty() && self.dial.face.time() != disc_time);
    }

    fn try_scene_draft(&mut self) {
        self.command("t 233 411");
        self.command("t 233 411");
        self.command("k -12");
        self.command("t 233 263");
        self.command("t 233 263"); // New scene
        self.command("t 233 203"); // Shield
        assert!(
            self.dial.face.menu.title == "Scene draft"
                && self.dial.face.menu.rows[2].note == "Audio on"
        );
        self.command("t 233 263");
        self.command("t 233 203");
        self.command("t 233 411");
        self.command("t 233 203");
        self.command("t 233 143");
        self.command("t 233 411");
        self.command("t 233 411");
        self.command("t 233 263");
        assert!(
            self.dial.face.menu.rows[1].note == "Audio off"
                && self.dial.face.menu.rows[2].note == "None"
        );
        self.command("t 233 323");
        self.command("t 233 143");
        assert!(
            self.settle()
                && self.dial.face.active == Scene::Shield
                && !self.dial.face.scene_tiles[1].selected
        );
        assert!(
            self.dial.face.source == "Shield"
                && self.dial.face.preset == "Shield draft"
                && self.dial.face.notice.is_empty()
        );
    }

    fn tv_standby_and_stuck_plug(&mut self) {
        // Re-enable both plugs before rehearsing TV standby. Changing the
        // mock wiring must not start a scene or erase a confirmed choice.
        self.command("t 233 411");
        self.command("t 336 130");
        assert!(self.settle() && self.dial.face.scene_tiles[1].selected);
        self.command("cec standby");
        assert!(!self.pending() && self.dial.face.scene_tiles[1].selected);
        self.command("s 1 stuck");
        self.command("t 233 411");
        self.command("t 336 336");
        self.command("w");
        self.command("w 4100");
        self.command("w 4100");
        self.command("w 4100");
        assert!(
            self.dial.run.host.status().phase == Phase::Failed
                && self.dial.face.notice == "Plug B timed out"
        );
        self.command("cec independent");
        assert_eq!(self.dial.run.host.status().phase, Phase::Failed);
        self.command("s 1 normal");
        self.command("t 233 411");
        self.command("t 336 336");
        self.command("w");
        assert_eq!(self.dial.face.notice, "TV off in 3 s");
        self.command("w 3000");
        assert!(
            self.dial.run.host.status().command.device() == Device::Tv
                && !self.dial.face.controls.volume
        );
        self.command("cec independent"); // Cannot detach while TV standby is in flight.
        self.command("w");
        assert_eq!(
            self.dial.run.host.status().command.device(),
            Device::Receiver
        );
        assert_eq!(self.dial.run.host.status().command.power(), Power::On);
        assert!(
            self.settle()
                && self.dial.face.active == Scene::Phone
                && self.dial.face.scene_tiles[3].selected
        );
        self.command("cec independent");
        assert!(self.dial.face.scene_tiles[3].selected);
    }
}
