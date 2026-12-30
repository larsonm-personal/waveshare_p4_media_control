//! Native RGB565 references for the board test scripts. Use LVGL
//! itself for pointer delivery, text metrics, clipping and scan-out.
#[cfg(not(target_os = "espidf"))]
mod adapters;
#[cfg(any(not(target_os = "espidf"), feature = "ram-receiver"))]
mod monitor;
#[cfg(any(not(target_os = "espidf"), feature = "ram-room"))]
mod room;
#[cfg(target_os = "espidf")]
mod sdk;
#[cfg(any(not(target_os = "espidf"), feature = "ram-receiver"))]
use crate::receiver;
#[cfg(any(not(target_os = "espidf"), feature = "ram-room"))]
use crate::{config::files::factory, sim};
use crate::{
    display::Area,
    lvgl::{
        Runtime, Screen, Widget,
        trial::{Dial, Display},
    },
};
#[cfg(not(target_os = "espidf"))]
pub use adapters::{hid, one_step};
#[cfg(not(target_os = "espidf"))]
pub use monitor::receiver;
use puck_policy::model::Screen as Mode;
#[cfg(any(not(target_os = "espidf"), feature = "ram-room"))]
use puck_policy::model::{Key, View};
#[cfg(not(target_os = "espidf"))]
pub use room::room;
#[cfg(not(target_os = "espidf"))]
use std::{
    env,
    fs::File,
    io::{BufWriter, Write},
};

#[cfg(not(target_os = "espidf"))]
type Frames = Option<BufWriter<File>>;
#[cfg(target_os = "espidf")]
type Frames = usize;

struct Trace<'a, D> {
    dial: D,
    view: Display,
    screen: Screen<'a>,
    time: u64,
    revision: u32,
    x: i32,
    y: i32,
    frames: Frames,
}
#[cfg(not(target_os = "espidf"))]
fn capture(mut run: impl FnMut(&Runtime, Option<BufWriter<File>>, &[String])) {
    let runtime = Runtime::init();
    let mut args = env::args().skip(1);
    let frames = args
        .next()
        .map(|p| BufWriter::new(File::create(p).expect("open frame output")));
    run(&runtime, frames, &args.collect::<Vec<_>>());
}
impl<'a, D: Dial> Trace<'a, D> {
    #[cfg(not(target_os = "espidf"))]
    fn start(runtime: &'a Runtime, dial: D, frames: Option<BufWriter<File>>) -> Self {
        Self::new(dial, Screen::panel(runtime, 466), frames)
    }
    fn new(dial: D, screen: Screen<'a>, frames: Frames) -> Self {
        Widget::background(0);
        // SAFETY: This thread owns the graphics session. Fields drop in
        // declaration order, so the widget is deleted before the display.
        let view = unsafe { Display::new(Area::FULL, None) };
        Self {
            dial,
            view,
            screen,
            time: 0,
            revision: 0,
            x: 0,
            y: 0,
            frames,
        }
    }
    fn draw(&mut self) {
        self.view.show(self.dial.face());
        self.screen.refresh();
        self.revision += 1;
    }
    #[cfg(not(target_os = "espidf"))]
    fn save(&mut self) {
        if let Some(f) = &mut self.frames {
            f.write_all(&self.screen.pixels()).expect("write frame");
        }
    }
    #[cfg(not(target_os = "espidf"))]
    fn finish(&mut self) {
        if let Some(f) = &mut self.frames {
            f.flush().expect("finish frames");
        }
    }
    fn touch(&mut self, line: &str) -> bool {
        let mut args = line.split_ascii_whitespace();
        let code = args.next().unwrap_or_default();
        match code {
            "c" => {
                self.view.widget.cancel();
                self.screen.send(self.x, self.y, false);
            }
            "d" | "u" | "t" => {
                let mut coordinate = || {
                    args.next()?
                        .parse::<i32>()
                        .ok()
                        .filter(|n| n.unsigned_abs() <= 8192)
                };
                let (Some(x), Some(y)) = (coordinate(), coordinate()) else {
                    return false;
                };
                self.x = x;
                self.y = y;
                if code != "u" {
                    self.screen.send(self.x, self.y, true);
                }
                if code != "d" {
                    self.screen.send(self.x, self.y, false);
                }
            }
            _ => return false,
        }
        self.view.collect(&mut self.dial, self.time)
    }
}

fn amount(line: &str) -> i32 {
    line[1..]
        .trim()
        .parse::<i32>()
        .unwrap_or_default()
        .clamp(-240, 240)
}
