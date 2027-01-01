use super::*;
#[cfg(not(target_os = "espidf"))]
mod exercise;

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
                _ if line.starts_with('k') => {
                    self.view.turn(&mut self.dial, amount(line), self.time)
                }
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
