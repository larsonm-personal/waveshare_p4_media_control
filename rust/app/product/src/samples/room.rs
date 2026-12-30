use super::*;
#[cfg(not(target_os = "espidf"))]
use crate::room::{Device, Phase, Power};
#[cfg(not(target_os = "espidf"))]
use puck_policy::model::{Restore, Scene};

fn build(board: bool, elapsed: bool) -> sim::Dial {
    let mut options = sim::Options {
        fixed: !elapsed,
        restore: Some(Box::new(|| Some(factory().model.clone().into()))),
        ..Default::default()
    };
    if board {
        options.display = Some(Box::new(|_| true));
        options.save_draft = Some(Box::new(|scene| {
            if !scene.is_object() {
                sim::switches::Saved::Failed
            } else {
                sim::switches::Saved::Exported
            }
        }));
    }
    let mut d = sim::Dial::create(factory().model.clone(), 0, options, None);
    d.power.allow_sleep = false;
    if board {
        d.face.network = Some(Default::default());
        d.face.sync_settings();
    }
    d
}

#[cfg(target_os = "espidf")]
pub(super) fn run(runtime: &Runtime) -> ! {
    let mut trace = Trace::on_device(runtime, build(false, false));
    trace.dial.report_switches();
    trace.command("");
    let mut console = crate::platform::console::Console::default();
    loop {
        if let Some(line) = console.poll() {
            trace.command(&line);
        } else {
            crate::platform::task::pause(1);
        }
    }
}

#[cfg(not(target_os = "espidf"))]
pub fn room() {
    capture(|runtime, frames, commands| {
        let board = commands.first().is_some_and(|s| s == "--board");
        let elapsed = board || commands.first().is_some_and(|s| s == "--elapsed");
        let d = build(board, elapsed);
        let mut trace = Trace::start(runtime, d, frames);
        trace.command("");
        if commands.is_empty() {
            trace.exercise();
        } else {
            for line in &commands[usize::from(elapsed)..] {
                trace.command(line);
            }
        }
        trace.finish();
    })
}
impl Trace<'_, sim::Dial> {
    #[cfg(not(target_os = "espidf"))]
    fn pending(&self) -> bool {
        self.dial.pending(self.time)
    }
    #[cfg(not(target_os = "espidf"))]
    fn settle(&mut self) -> bool {
        for _ in 0..120 {
            if !self.pending() {
                break;
            }
            self.command("w");
        }
        !self.pending() && self.dial.run.host.status().phase == Phase::Ready
    }
    fn command(&mut self, line: &str) {
        let dirty = if line.is_empty() {
            true
        } else if let Some(delay) = line.strip_prefix('w') {
            self.time += delay
                .trim()
                .parse::<u64>()
                .ok()
                .filter(|&n| n > 0 && n <= 86_400_000)
                .unwrap_or(sim::Dial::TICK_MS);
            self.dial.tick(self.time)
        } else {
            self.time += 1;
            match line {
                "b" => {
                    self.dial.power.screen = Mode::Dark;
                    self.dial.refresh(self.time);
                    true
                }
                "r" => {
                    let f = &self.dial.face;
                    if f.screen == Mode::Awake && matches!(f.view, View::Home | View::Keypad) {
                        self.dial.press(
                            if f.view == View::Home {
                                Key::PlayerKeypad
                            } else {
                                Key::Home
                            },
                            self.time,
                        );
                        true
                    } else {
                        false
                    }
                }
                _ if line.starts_with('k') => self.dial.turn(amount(line), self.time),
                _ if line.starts_with('f') => self.dial.retry_test(line, &mut self.time),
                _ if self.dial.room_event(line, self.time) => self.dial.tick(self.time),
                _ => self.touch(line),
            }
        };
        if dirty {
            self.draw();
        }
        let f = &self.dial.face;
        let state = format!(
            "{} {} {} {} {} {} {} {} {}",
            self.revision,
            self.dial.page(),
            self.dial.source(self.time),
            f.volume,
            u8::from(f.playing),
            u8::from(f.muted),
            f.list.first,
            self.dial.phase(self.time),
            u8::from(f.controls.navigation)
        );
        #[cfg(not(target_os = "espidf"))]
        {
            print!("{line}|{state}");
            for (at, value) in self.dial.run.host.log.drain() {
                print!("|[{at} ms] SIM  {value}");
            }
            println!();
            self.save();
        }
        #[cfg(target_os = "espidf")]
        {
            for (at, value) in self.dial.run.host.log.drain() {
                println!("OUTPUT [{at} ms] SIM  {value}");
            }
            self.report(&state);
        }
    }
}
impl Trace<'_, sim::Dial> {
    #[cfg(not(target_os = "espidf"))]
    fn exercise(&mut self) {
        assert!(self.dial.face.playing && self.dial.face.volume == "-32.0");
        self.command("t 0 0");
        assert!(self.revision == 1);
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
        self.command("b");
        assert!(self.dial.face.screen == Mode::Dark);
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
        self.command("d 233 411");
        self.command("d 233 411");
        self.command("u 233 411");
        assert!(self.dial.face.view == View::Scenes);
        self.command("t 233 411");
        assert!(self.dial.face.view == View::Settings);
        self.command("d 233 320");
        self.command("c");
        assert!(
            self.dial.face.list.first == 0
                && self.dial.face.settings.volume_ring
                && self.dial.face.settings.show_audio
        );
        self.command("d 233 320");
        self.command("d 233 220");
        assert!(self.dial.face.list.position() == 100);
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
        assert!(self.dial.face.progress == 48 && self.dial.face.detail == "Blue Hour");
        self.command("t 55 233");
        assert!(self.dial.face.progress == 38 && self.dial.face.detail == "Night Train");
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
        self.command("t 233 411");
        self.command("t 336 130");
        assert!(self.settle());
        assert!(self.dial.face.active == Scene::Shield);
        self.command("r");
        assert!(self.dial.face.view == View::Keypad && self.dial.face.controls.navigation);
        self.command("t 345 233");
        assert!(self.dial.face.highlight == Key::NavRight);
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
        self.command("t 233 411");
        self.command("t 233 411");
        self.command("k -15");
        assert!(self.dial.face.list.first == 4);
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
        assert!(self.dial.face.menu.title == "Link outlet?");
        self.command("t 233 323");
        assert!(
            self.dial.face.menu.title == "Plug B"
                && self.dial.face.menu.rows[0].title == "#4  Side table"
        );
        self.command("t 233 143");
        self.command("t 233 143");
        self.command("t 233 263");
        assert!(self.dial.face.menu.rows[0].title == "Link outlet");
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
        self.command("t 233 323");
        assert!(self.dial.face.restore == Restore::Confirm);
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
            // step can redraw through LVGL callbacks. These commands must leave the frame unchanged.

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

        // Replace shutdown while the second plug request is outstanding.
        self.command("t 233 411");
        self.command("t 233 233");
        self.command("f 1 lost"); // Do not borrow a pending scene's write.
        self.command("w");
        assert!(
            self.dial.run.host.status().command.device == Device::Outlet
                && self.dial.run.host.status().command.slot == 1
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
        assert!(self.revision == countdown_frame + 2);
        self.command("t 336 130");
        assert!(
            self.settle()
                && self.dial.face.active == Scene::Shield
                && self.dial.face.controls.playback
        );
        assert!(self.dial.face.scene_tiles[1].selected && self.dial.face.preset == "Shield");
        self.command("r");
        self.command("n");
        assert!(self.dial.face.preset.is_empty());
        assert!(
            self.dial.face.view == View::Home
                && self.dial.face.source == "Unknown"
                && self.dial.face.audio == "Disconnected"
        );
        assert!(
            self.dial.face.time.is_empty()
                && self.dial.face.video.is_empty()
                && self.dial.face.progress == -1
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
                && self.dial.face.time.is_empty()
                && !self.dial.face.controls.playback
        );
        assert!(
            self.settle()
                && self.dial.face.active == Scene::Disc
                && !self.dial.face.scene_tiles[0].selected
        );
        let disc_time = self.dial.face.time.clone();
        self.command("n");
        self.command("i"); // Disc -> Shield while disconnected.
        self.command("n");
        assert!(
            self.dial.face.source == "Media Player"
                && self.dial.face.time.is_empty()
                && self.dial.face.video.is_empty()
        );
        assert!(
            self.settle()
                && self.dial.face.active == Scene::Shield
                && !self.dial.face.scene_tiles[1].selected
        );
        assert!(!self.dial.face.time.is_empty() && self.dial.face.time != disc_time);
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
        assert!(self.dial.run.host.status().phase == Phase::Failed);
        self.command("s 1 normal");
        self.command("t 233 411");
        self.command("t 336 336");
        self.command("w");
        assert!(self.dial.face.notice == "TV off in 3 s");
        self.command("w 3000");
        assert!(
            self.dial.run.host.status().command.device == Device::Tv
                && !self.dial.face.controls.volume
        );
        self.command("cec independent"); // Cannot detach while TV standby is in flight.
        self.command("w");
        assert!(self.dial.run.host.status().command.device == Device::Receiver);
        assert!(self.dial.run.host.status().command.power == Power::On);
        assert!(
            self.settle()
                && self.dial.face.active == Scene::Phone
                && self.dial.face.scene_tiles[3].selected
        );
        self.command("cec independent");
        assert!(self.dial.face.scene_tiles[3].selected);
    }
}
