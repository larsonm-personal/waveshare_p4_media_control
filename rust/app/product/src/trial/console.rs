use super::*;
use crate::device::maintenance::{Changes, State};
use host::{Card, Selection};

#[derive(Default)]
pub struct Pc {
    pub cable: bool,
    changed: bool,
    pub preview: Arc<Mutex<String>>,
}
impl Pc {
    pub fn show(&self, s: &State, room: &mut room::Room) {
        let name = s.screen.name();
        if matches!(s.screen, Screen::Menu | Screen::Boot | Screen::Room) {
            println!("OTA state {name}");
        } else {
            println!("OTA state {name} {} {}", s.source as u8, s.source.name());
        }
        match s.screen {
            Screen::Room => {
                if !room.dial.cfg.switch_links.is_empty() {
                    println!("OTA linked available");
                }
                room.dial
                    .power
                    .accept(now(), puck_dial::model::Key::Wake, false);
            }
            Screen::Review => {
                if let Some(review) = s.review.as_ref() {
                    let f = &review.file;
                    println!(
                        "OTA offer {} {} {} {}",
                        f.kind.name(),
                        f.image.version,
                        f.image.build,
                        f.length
                    );
                    if s.source == Source::Drive {
                        println!("OTA monitor {}", review.describe());
                    } else {
                        let preview = self.preview.lock().unwrap();
                        if !preview.is_empty() {
                            println!("OTA preview {preview}");
                        }
                    }
                }
            }
            Screen::WheelReview => {
                let changed = match s.edits.as_deref() {
                    Some(Changes::Settings(summary)) => summary.as_str(),
                    _ => "ha",
                };
                println!("OTA wheel review {changed}");
            }
            Screen::Failed => println!("OTA error {}", s.failure),
            _ => {}
        }
    }
    pub fn start(&mut self, c: &Controller, source: Source) {
        *self = Self::default();
        if c.session.enter(source).is_ok() && source == Source::Drive {
            c.run(Screen::Mounting, |work, _| {
                work.prepare()?;
                Ok(Screen::Armed)
            });
        }
    }
    pub fn command(
        &mut self,
        c: &Controller,
        screen: Screen,
        source: Source,
        line: &str,
        room: &room::Room,
    ) {
        if screen == Screen::Menu
            && let Some(test) = line.strip_prefix("hid-profile ")
        {
            match input::check(test) {
                Ok(()) => println!("OTA input profile {test} passed"),
                Err(_) => println!("OTA error checking input profile"),
            }
            return;
        }
        if line == "unplug" {
            if matches!(screen, Screen::WifiReview | Screen::WheelReview)
                || source != Source::Usb && matches!(screen, Screen::Review | Screen::Reading)
            {
                println!("OTA data link closed, review stays local");
            } else if screen != Screen::Failed {
                c.command(Command::Stop(Some("Disconnected")));
            }
            return;
        }
        if line == "eject" && source == Source::Drive {
            // The board sees a clean eject even if the host copied nothing.
            // A previous session can have left a complete or partial image.
            if matches!(screen, Screen::Armed | Screen::Copied) {
                let changed = self.changed;
                c.run(Screen::Reading, move |work, session| {
                    let outcome = work.eject(session)?;
                    if outcome == Screen::Review && changed {
                        drive::change_sector()?;
                    }
                    Ok(outcome)
                });
            }
            return;
        }
        if screen != Screen::Armed {
            println!("OTA busy");
            return;
        }
        match (source, line) {
            (Source::Drive, "handsets" | "edit-handsets") => {
                let edit = line == "edit-handsets";
                c.run(Screen::Reading, move |_, _| drive::handsets(edit));
            }
            (Source::Drive, "layouts") => {
                let _guard = DisplayLock::take();
                let result = puck_controller::view::exercise::layouts(room.dial.face.pages.clone());
                if let Err(e) = &result {
                    println!("{e}");
                }
                println!(
                    "OTA factory layouts {}",
                    if result.is_ok() { "passed" } else { "failed" }
                );
            }
            (Source::Usb, "cable") => {
                self.cable = true;
                c.run(Screen::Receiving, usb::cable);
            }
            _ => {
                let Some(file) = Selection::parse(line, source) else {
                    println!("OTA busy");
                    return;
                };
                self.changed = file.fault == "changed";
                let preview = self.preview.clone();
                c.run(Screen::Receiving, move |work, session| {
                    let mut card = Card::open(file.size)?;
                    if source == Source::Drive {
                        drive::copy(&file, &mut card, session)
                    } else {
                        usb::send(
                            work,
                            session,
                            &mut card,
                            &file,
                            &mut preview.lock().unwrap(),
                        )
                    }
                });
            }
        }
    }
}
