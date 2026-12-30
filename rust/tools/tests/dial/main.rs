//! The same public wheel operates the raw panel and named input paths.
mod drafts;
mod inputs;
mod playback;
mod recovery;
mod settings_edits;

use json_values::{Json, JsonExt, json};
use puck_config::{Config, files::factory};
use puck_dial::model::{Key, Screen, View};
use puck_panel::PageProbe;
use puck_room::{Device, Log, Phase, Power};
use puck_sim::{Dial, Options};
use puck_tools::settings;
use std::{path::Path, sync::Arc};

fn cfg() -> Config {
    (*factory().model).clone()
}
fn example(name: &str) -> Json {
    settings::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(name),
    )
    .unwrap()
}
fn count(log: &Log, text: &str) -> usize {
    log.lines
        .iter()
        .filter(|(_, line)| line.contains(text))
        .count()
}
fn fixed(cfg: Config) -> Dial {
    Dial::create(
        Arc::new(cfg),
        0,
        Options {
            fixed: true,
            restore: Some(Box::new(|| Some(factory().model.clone().into()))),
            ..Default::default()
        },
        None,
    )
}
#[test]
fn home_reuse_agrees_with_a_fresh_view_across_scene_changes_and_missing_reports() {
    use puck_dial::model::Face;
    use puck_sim::Home;
    let mut dial = fixed(cfg());
    let mut face = Face::default();
    let mut home = Home::default();
    let mut saw_player = false;
    let mut saw_warning = false;
    for tick in 0..240 {
        let now = tick * Dial::TICK_MS;
        match tick {
            12 => dial.select(1, now),
            27 | 44 => {
                assert!(dial.room_event("n", now));
            }
            60 => dial.select(0, now),
            110 => dial.select(3, now),
            168 => dial.select(2, now),
            _ => {}
        }
        dial.tick(now);
        let mut fresh_face = Face::default();
        let mut fresh = Home::default();
        face.view = if (27..44).contains(&tick) {
            View::Scenes
        } else {
            View::Home
        };
        fresh_face.view = face.view;
        home.show(&mut face, &dial.run, &dial.devices.avr, now);
        fresh.show(&mut fresh_face, &dial.run, &dial.devices.avr, now);
        assert_eq!(home, fresh, "monitor readings at tick {tick}");
        assert_eq!(face, fresh_face, "display at tick {tick}");
        saw_player |= face.controls.playback;
        saw_warning |= face.warning;
    }
    assert!(saw_player && saw_warning);
}

struct Trace {
    dial: Dial,
    now: u64,
}
impl Trace {
    fn new(cfg: Config) -> Self {
        Self {
            dial: fixed(cfg),
            now: 0,
        }
    }
    fn count(&self, text: &str) -> usize {
        count(&self.dial.run.host.log, text)
    }
    fn press(&mut self, k: Key) {
        self.now += 1;
        self.dial.press(k, self.now);
    }
    #[track_caller]
    fn tap(&mut self, expected: Key, x: i32, y: i32) {
        let k = PageProbe::new(&self.dial.face).unwrap().at(x, y);
        if !(expected == Key::Play && !self.dial.face.controls.playback && k == Key::None) {
            assert_eq!(
                k, expected,
                "({x},{y}) in {:?} {}",
                self.dial.face.view, self.dial.face.menu.title
            );
        }
        self.press(k);
    }
    fn tick(&mut self) {
        self.now += 125;
        self.dial.tick(self.now);
    }
    fn event(&mut self, text: &str) {
        self.now += 1;
        if text == "b" {
            self.dial.power.screen = Screen::Dark;
        } else {
            assert!(self.dial.room_event(text, self.now));
        }
        self.dial.tick(self.now);
    }
    fn turn(&mut self, steps: i32) {
        self.now += 1;
        self.dial.turn(steps, self.now);
    }
    fn settle(&mut self) {
        for _ in 0..120 {
            if !self.dial.pending(self.now) {
                break;
            }
            self.tick();
        }
        assert!(!self.dial.pending(self.now));
        assert_eq!(self.dial.run.host.status().phase, Phase::Ready);
    }
    fn shutdown(&mut self) {
        self.tap(Key::Scenes, 233, 411);
        self.tap(Key::Off, 233, 233);
        self.tick();
        let cmd = self.dial.run.host.status().command;
        assert_eq!(cmd.outlet().unwrap().slot, 1);
    }
}
