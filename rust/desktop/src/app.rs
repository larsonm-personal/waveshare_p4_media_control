//! The window owns one mode. Only modes with an explicit equipment
//! connection can create a worker, and only Step can create an AVR write.
use super::*;
use device::{assistant::Observer, denon::Model, monitor::Monitor, step::Trial};
use puck_config::{Pages, files::factory, settings};
use puck_dial::model::Bindings;
use puck_room::Log;
use puck_sim::{Dial, hid::Panel};
use recording::Replay;
use std::{fs::File, io::BufReader, path::Path, rc::Rc, sync::Arc};
mod input;
#[cfg(test)]
mod tests;
pub use crate::controls::{Stroke, Tap};
pub use input::hid_press;

enum Screen {
    Room(Box<Dial>),
    Hid(Box<Panel>),
    Denon(Box<Model>),
    Step(Box<Trial>),
    Replay(Replay),
    Tv(Box<views::TvDemo>),
    RoomDemo(Box<views::RoomDemo>),
    Observe(Observer),
    Monitor(Box<Monitor>),
}
struct Viewer {
    settings: Settings,
    pages: Arc<Bindings>,
}
impl Viewer {
    fn read(doc: &Json) -> Result<Self> {
        let settings = match doc.get("display") {
            Some(v) => settings::display(v, false)?,
            None => Settings::default(),
        };
        let pages = if let Some(pages) = doc.get("pages") {
            let source = doc.get("scenes").unwrap_or(&factory().wheel["scenes"]);
            let ids = source
                .entries()
                .iter()
                .map(|item| item["id"].text())
                .collect::<Vec<_>>();
            Pages::read(pages, &ids, None)?.bindings
        } else {
            factory().model.pages.bindings.clone()
        };
        Ok(Self { settings, pages })
    }
}

pub struct App<P> {
    screen: Screen,
    viewer: Option<Viewer>,
    monitor: Rc<Dashboard>,
    pipe: P,
    tag: &'static str,
    offset: u64,
    rotation: i32,
    wheel: i32,
}

impl<P: Pipe> App<P> {
    pub fn new(launch: &Launch, path: &Path, pipe: P, now: u64) -> Result<Self> {
        let doc = launch.read(path)?;
        let mode = &launch.mode;
        let viewer = if matches!(
            mode,
            Mode::Room(_) | Mode::Catalog(_) | Mode::Picker { .. } | Mode::Hid
        ) {
            None
        } else {
            Some(Viewer::read(&doc)?)
        };
        let screen = match mode {
            Mode::Room(_) | Mode::Catalog(_) | Mode::Picker { .. } => {
                Screen::Room(Box::new(room::dial(launch, &doc, path, now)?))
            }
            Mode::Hid => Screen::Hid(Box::new(Panel::new(now))),
            Mode::DenonDemo => Screen::Denon(Box::default()),
            Mode::StepDemo => Screen::Step(Box::new(Trial::demo())),
            Mode::Step(db) => Screen::Step(Box::new(Trial::live(&doc, *db)?)),
            Mode::TvDemo => Screen::Tv(Box::default()),
            Mode::RoomDemo => Screen::RoomDemo(Box::default()),
            Mode::Replay(path) => {
                let file = File::open(path).map_err(|_| "Cannot open the Denon recording.")?;
                Screen::Replay(Replay::read(BufReader::new(file))?)
            }
            Mode::Observe => Screen::Observe(Observer::new(&doc)?),
            Mode::Player(_)
            | Mode::Panasonic { .. }
            | Mode::Watch { .. }
            | Mode::Follow { .. }
            | Mode::Tv
            | Mode::Shield(_)
            | Mode::ShieldDemo
            | Mode::Denon(_) => Screen::Monitor(Box::new(Monitor::new(mode, &doc)?)),
        };
        let tag = match mode {
            Mode::Step(_) => "LIVE",
            Mode::Shield(_) => "CLIENT",
            _ => "SIM",
        };
        let mut app = Self {
            screen,
            viewer,
            tag,
            pipe,
            offset: 0,
            rotation: 0,
            wheel: 0,
            monitor: Default::default(),
        };
        app.tick(now);
        Ok(app)
    }
    pub fn rotation(&self) -> i32 {
        self.rotation
    }
    pub fn has_dial(&self) -> bool {
        matches!(
            self.screen,
            Screen::Room(_)
                | Screen::Hid(_)
                | Screen::Denon(_)
                | Screen::Step(_)
                | Screen::Replay(_)
        )
    }
    fn remote(&self) -> bool {
        matches!(&self.screen, Screen::Monitor(m) if m.remote())
    }
    pub fn interactive(&self) -> bool {
        self.has_dial() || self.remote() || self.monitor.retry
    }
    pub fn has_log(&self) -> bool {
        matches!(
            self.screen,
            Screen::Room(_) | Screen::Hid(_) | Screen::Denon(_) | Screen::Step(_)
        ) || self.remote()
    }
    pub fn output(&mut self, mut append: impl FnMut(String)) {
        let log: Option<&mut Log> = match &mut self.screen {
            Screen::Room(d) => Some(&mut d.run.host.log),
            Screen::Hid(p) => Some(&mut p.room.run.host.log),
            Screen::Denon(d) => Some(&mut d.log),
            Screen::Step(s) => Some(&mut s.dial.log),
            Screen::Monitor(m) => m.shield().map(|s| &mut s.log),
            _ => None,
        };
        if let Some(log) = log {
            for (at, line) in log.drain() {
                append(format!("[{at} ms] {}  {line}", self.tag));
            }
        }
    }
    fn settings(&self) -> Settings {
        self.viewer.as_ref().map(|v| v.settings).unwrap_or_default()
    }
    pub fn tick(&mut self, time: u64) -> bool {
        let now = time + self.offset;
        let settings = self.settings();
        let frame = match &mut self.screen {
            Screen::Room(d) => {
                d.tick(now);
                return true;
            }
            Screen::Denon(model) => return model.update(now),
            Screen::Hid(panel) => {
                panel.tick(now);
                return true;
            }
            Screen::Step(trial) => {
                trial.tick(now);
                return true;
            }
            Screen::Replay(replay) => replay.snapshot(now, settings),
            Screen::Tv(tv) => tv.snapshot(now, settings),
            Screen::RoomDemo(room) => room.snapshot(now, settings),
            Screen::Observe(observer) => observer.tick(now, settings),
            Screen::Monitor(view) => view.tick(now, settings, &mut self.pipe),
        };
        self.monitor = self.displayed(frame);
        true
    }

    pub fn snapshot(&self, time: u64) -> Rc<Dashboard> {
        let now = time + self.offset;
        let frame = match &self.screen {
            Screen::Room(d) => d.snapshot(now),
            Screen::Hid(p) => views::hid::snapshot(p, now),
            Screen::Denon(model) => model.snapshot(),
            Screen::Step(trial) => trial.snapshot(now),
            _ => return Rc::clone(&self.monitor),
        };
        self.displayed(frame)
    }

    fn displayed(&self, mut frame: Dashboard) -> Rc<Dashboard> {
        if let Some(viewer) = &self.viewer {
            if matches!(self.screen, Screen::Denon(_) | Screen::Step(_)) || self.remote() {
                frame.face.settings.theme = viewer.settings.theme;
            }
            frame.face.pages = viewer.pages.clone();
        }
        Rc::new(frame)
    }

    pub fn presented(&mut self, frame: &Dashboard) {
        if let Screen::Monitor(m) = &mut self.screen
            && let Some(remote) = m.shield()
        {
            remote.presented(frame);
        }
    }
}
