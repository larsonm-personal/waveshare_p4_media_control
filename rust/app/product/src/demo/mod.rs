//! Standalone display exercises for ESP-EMU or a display board.
//! Synthetic inputs never send equipment commands on a household network.
#[cfg(not(feature = "ota"))]
use crate::{
    display::Area,
    lvgl::{
        Widget,
        trial::{Dial, Display},
    },
    platform::controls::{DisplayLock, Doorbell, Refresh},
    room::Log,
};
use crate::{platform::controls, prelude::*};

#[cfg(feature = "hid-demo")]
mod hid;
#[cfg(any(feature = "loopback", feature = "step"))]
mod receiver;
#[cfg(feature = "demo")]
mod room;

pub use crate::platform::console::Console;
#[cfg(not(feature = "ota"))]
fn report(log: &mut Log) {
    let label = if cfg!(any(feature = "loopback", feature = "step")) {
        "LOOPBACK"
    } else {
        "SIM"
    };
    for (at, line) in log.drain() {
        println!("OUTPUT [{at} ms] {label}  {line}");
    }
}
#[cfg(not(feature = "ota"))]
trait Exercise: Dial {
    fn poll(&mut self, line: Option<&str>, now: u64) -> bool;
    fn report(&mut self);
    fn ready(&mut self) {}
}

fn run() -> Result<()> {
    let display = controls::start(cfg!(feature = "ota"))?;
    controls::configure()?;
    #[cfg(feature = "demo")]
    let mut exercise = room::Room::new()?;
    #[cfg(feature = "hid-demo")]
    let mut exercise = hid::Hid::new();
    #[cfg(feature = "loopback")]
    let mut exercise = receiver::ReadOnly::new()?;
    #[cfg(feature = "step")]
    let mut exercise = receiver::OneStep::new()?;
    #[cfg(feature = "ota")]
    return crate::trial::run(display);
    #[cfg(not(feature = "ota"))]
    {
        let mut console = Console::default();
        let guard = DisplayLock::take();
        // SAFETY: The default screen remains mounted for the life of the
        // firmware. Only access LVGL and the view under the display lock.
        let timer = unsafe { Refresh::setup(display) };
        Widget::background(0);
        let mut view =
            unsafe { Display::new(Area::FULL, Some(Box::new(|_| controls::from_display()))) };
        view.show(exercise.face());
        drop(guard);
        exercise.report();
        exercise.ready();
        let mut next = 0;
        loop {
            let time = now();
            let mut dirty = {
                let _guard = DisplayLock::take();
                view.collect(&mut exercise, time)
            };
            let steps = controls::steps();
            if steps != 0 {
                dirty |= exercise.turn(steps, time);
            }
            let due = time >= next;
            if due {
                dirty |= exercise.poll(console.poll().as_deref(), time);
                next = time + 125;
            }
            if dirty {
                let _guard = DisplayLock::take();
                view.show(exercise.face());
                timer.ready();
            }
            if dirty || due {
                exercise.report();
            }
            Doorbell.wait(next.saturating_sub(now()).min(125) as u32);
        }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn app_main() {
    if let Err(error) = run() {
        crate::platform::startup_failed(&error);
    }
}
