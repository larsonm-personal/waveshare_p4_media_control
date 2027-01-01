//! Signed simulator. The only host inputs are an SD card, keyboard/PC
//! reports on UART and the physical panel drivers. The display task owns
//! the dial, and only the dial can dispatch an installation approval.
mod assistant;
mod console;
mod discovery;
mod drive;
mod host;
mod input;
mod memory;
mod player;
mod portal;
mod room;
mod sdk;
mod usb;

use crate::{
    demo::Console,
    device::maintenance::{
        Available, Command, Screen, Session,
        worker::{Controller, Work},
    },
    lvgl::{
        Display,
        admin::{PanelView, Startup},
    },
    platform::{
        controls::{self, BoardDisplay, DisplayLock, Doorbell, Refresh},
        store::Nvs,
    },
    prelude::*,
};
use puck_config::setup::Action;
use puck_update::Source;
use std::sync::{Arc, Mutex};

struct Trial {
    controller: Controller,
    panel: PanelView,
    screen: Display,
    refresh: Refresh,
    room: room::Room,
    pc: console::Pc,
    console: Console,
    web: portal::Ui,
}
impl Trial {
    fn start(display: BoardDisplay) -> Result<Self> {
        let (room, controller) = room::Room::load();
        let store = controller.data.lock().unwrap().storage.clone();
        let wheel = store.lock().unwrap();
        let display_lock = DisplayLock::take();
        let refresh = Refresh::setup(&display, &display_lock);
        let mut screen = Display::new(display.widget(&display_lock, |_| controls::from_display()));
        screen.show(&room.dial.face);
        let startup = Startup::watch(&display, &display_lock, wheel.valid())?;
        controller.session.show(if startup.checking() {
            Screen::Boot
        } else {
            Screen::Menu
        });
        let enabled = Available {
            lan: true,
            usb: true,
            drive: true,
        };
        let panel = PanelView::new(
            &display,
            &display_lock,
            startup,
            room.dial.face.settings.theme.into(),
            wheel.setup.clone(),
            enabled,
        );
        println!("OTA theme {}", panel.style.css());
        let web = portal::Ui::new(&room.dial, panel.style)?;
        Ok(Self {
            controller,
            panel,
            screen,
            refresh,
            room,
            web,
            pc: Default::default(),
            console: Default::default(),
        })
    }
    fn action(&mut self, command: Command) {
        match command {
            Command::Start(source) => self.pc.start(&self.controller, source),
            Command::Lan(Action::Lan) => {
                self.pc = Default::default();
                if !self.room.online {
                    self.room.change("online", now());
                }
                self.web
                    .open(&self.controller, &self.room.dial, self.pc.preview.clone());
            }
            Command::Lan(a) => self.web.action(a, &self.room.dial, &mut self.screen),
            other => self.controller.command(other),
        }
    }
    fn read(&mut self, screen: Screen, time: u64) -> bool {
        if screen == Screen::Receiving && self.pc.cable {
            return false;
        }
        let mut dirty = false;
        // Drain a complete keyboard chord in one turn. Do not let a
        // continuous stream of test commands displace physical input.
        for _ in 0..8 {
            let Some(line) = self.console.poll() else {
                break;
            };
            if matches!(screen, Screen::Room | Screen::Live)
                && let Some(packet) = line.strip_prefix("kbd ")
            {
                dirty |= self.room.keyboard(packet, time);
                continue;
            }
            if screen == Screen::Room {
                self.room.event(&line, time);
            } else if self.controller.session.owns(Source::Lan)
                && matches!(
                    screen,
                    Screen::Login | Screen::Armed | Screen::LoadingSettings | Screen::Live
                )
            {
                self.web.command(&line, &mut self.room, time);
            } else {
                let source = self.controller.session.state().source;
                self.pc
                    .command(&self.controller, screen, source, &line, &self.room);
            }
            break;
        }
        dirty
    }
    fn cycle(&mut self, time: u64, due: bool) {
        let session = self.controller.session.clone();
        let power = controls::power();
        let steps = controls::steps();
        let display_lock = DisplayLock::take();
        let command = self.panel.tick(&display_lock, &session, true, |s| {
            self.pc.show(s, &mut self.room)
        });
        let screen = session.screen();
        let room = matches!(screen, Screen::Room | Screen::Live);
        let mut changed = room && self.screen.collect(&mut *self.room.dial, time);
        if power && screen == Screen::Room {
            self.room.power(time);
            changed = true;
        }
        if steps != 0 {
            if room {
                changed |= self.screen.turn(&mut *self.room.dial, steps, time);
            } else {
                self.panel.turn(steps);
            }
        }
        drop(display_lock);
        if let Some(command) = command {
            self.action(command);
        }
        if due {
            changed |= self.read(screen, time);
        }
        if !room {
            return;
        }
        let dial = &self.room.dial;
        let prior = (
            dial.face.screen,
            dial.face.view,
            dial.face.choices.title.clone(),
        );
        let dirty = due && self.room.tick(time);
        let dial = &mut self.room.dial;
        if changed || dirty {
            let display_lock = DisplayLock::take();
            self.screen.show(&dial.face);
            self.refresh.ready(&display_lock);
            if screen == Screen::Live {
                let invalidate = changed
                    || prior.0 != dial.face.screen
                    || prior.1 != dial.face.view
                    || prior.2 != dial.face.choices.title;
                self.web.publish(&mut self.screen, display_lock, invalidate);
            }
        }
        if screen == Screen::Live
            && self
                .web
                .input(&session, dial, &mut self.screen, &self.refresh, time)
        {
            changed = true;
        }
        if changed || due {
            self.room.report();
        }
    }
}

pub fn run(display: BoardDisplay) -> Result<()> {
    let mut trial = Trial::start(display)?;
    let mut next = 0;
    loop {
        let time = now();
        let due = time >= next;
        if due {
            next = time + 125;
        }
        trial.cycle(time, due);
        Doorbell.wait(next.saturating_sub(now()).min(35) as u32);
    }
}
