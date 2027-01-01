//! Apply input to the current window. Only the rehearsal accepts an arm
//! or cancel key from the round display. Live steps use the side controls.
use super::*;
use puck_dial::model::{Restore, Screen as Backlight, View};

pub fn hid_press(panel: &mut Panel, tap: Tap, now: u64) {
    match tap {
        Tap::Tool(Tool::Hid(event)) => panel.simulate(event, now),
        Tap::Key(_) | Tap::Scroll(_) => panel.press(tap.dial_key(), now),
        _ => (),
    }
}

fn room(dial: &mut Dial, tap: Tap, now: u64) {
    use Tool::*;
    match tap {
        Tap::None => (),
        Tap::Key(key) => dial.press(key, now),
        Tap::Scroll(rows) => {
            let key = tap.dial_key();
            for _ in 0..rows.get().unsigned_abs() {
                dial.press(key, now);
            }
        }
        Tap::Tool(tool) => match tool {
            ScrollUp => dial.press(Key::ScrollUp, now),
            ScrollDown => dial.press(Key::ScrollDown, now),
            PlugTest => dial.open_picker(),
            PrevSwitch | NextSwitch => dial.move_picker(tool == NextSwitch),
            ClosePicker => dial.selection = None,
            SwitchFault(fault) => dial.apply_test(fault, now),
            Retry => {
                dial.run.retry(now);
            }
            Motion => dial.press(Key::Motion, now),
            Power => dial.press(Key::Power, now),
            Dark => dial.power.screen = Backlight::Dark,
            _ => (),
        },
    }
}

impl<P: Pipe> App<P> {
    /// Report whether the accumulated wheel input completed a detent.
    pub fn wheel(&mut self, delta: i32, t: u64) -> bool {
        if !self.has_dial() {
            return false;
        }
        self.wheel += delta;
        let steps = self.wheel / 120;
        self.wheel %= 120;
        self.turn(steps, t);
        steps != 0
    }
    pub fn turn(&mut self, steps: i32, time: u64) {
        if steps == 0 || !self.has_dial() {
            return;
        }
        let now = time + self.offset;
        self.rotation = (self.rotation + (steps % 60) * 6).rem_euclid(360);
        let settings = self.settings();
        match &mut self.screen {
            Screen::Replay(r) => {
                r.step(steps, now);
                let frame = r.snapshot(now, settings);
                self.monitor = self.displayed(frame);
            }
            Screen::Step(s) => {
                s.dial.turn(steps, now);
                s.tick(now);
            }
            Screen::Denon(m) => {
                m.turn(steps, now);
                m.update(now);
            }
            Screen::Hid(p) => {
                p.turn(steps, now);
                p.tick(now);
            }
            Screen::Room(d) => {
                d.turn(steps, now);
                d.tick(now);
            }
            _ => (),
        }
    }
    pub fn cancel(&mut self, now: u64) {
        if let Screen::Step(s) = &mut self.screen {
            s.cancel(now);
        }
    }
    pub fn tap(&mut self, tap: Tap, time: u64) {
        let now = time + self.offset;
        if matches!(self.screen, Screen::Room(_) | Screen::Denon(_)) {
            match tap {
                Tap::Tool(Tool::Quieter) => return self.turn(-1, time),
                Tap::Tool(Tool::Louder) => return self.turn(1, time),
                _ => (),
            }
        }
        match &mut self.screen {
            Screen::Hid(p) => {
                hid_press(p, tap, now);
                p.tick(now);
            }
            Screen::Monitor(m) => {
                if let Some(shield) = m.shield() {
                    if let Some(line) = shield.press(tap, now)
                        && !self.pipe.write(&line)
                    {
                        shield.finish();
                    }
                    let frame = shield.snapshot(now);
                    self.monitor = self.displayed(frame);
                }
            }
            Screen::Step(s) => match tap {
                Tap::Key(Key::ArmStep | Key::CancelStep) if !s.rehearsal() => (),
                Tap::Tool(Tool::ArmStep) | Tap::Key(Key::ArmStep) => {
                    self.wheel = 0;
                    s.dial.arm(now);
                    s.dial.refresh(now);
                }
                Tap::Tool(Tool::CancelStep) | Tap::Key(Key::CancelStep) => s.cancel(now),
                Tap::Key(Key::Quieter) => self.turn(-1, time),
                _ => (),
            },
            Screen::Observe(observer) if self.monitor.retry && tap == Tap::Tool(Tool::Retry) => {
                observer.retry();
                self.tick(time);
            }
            Screen::Denon(model) => {
                match tap {
                    Tap::Key(Key::Quieter) => return self.turn(-1, time),
                    Tap::Key(Key::Louder) => return self.turn(1, time),
                    Tap::Key(key @ (Key::Mute | Key::ScreenOff | Key::Wake | Key::Power)) => {
                        model.press(key, now)
                    }
                    Tap::Tool(tool) => model.tool(tool, now),
                    _ => (),
                }
                model.update(now);
            }
            Screen::Room(dial) => {
                if tap == Tap::Tool(Tool::Advance) {
                    self.offset += 4 * 60 * 60 * 1000;
                } else {
                    room(dial, tap, now);
                }
                dial.tick(time + self.offset);
            }
            _ => (),
        }
    }
    fn navigate(&mut self, stroke: Stroke, usage: u32, repeated: bool, now: u64) {
        let mut frame = self.snapshot(now);
        let frame = Rc::make_mut(&mut frame);
        let f = &mut frame.face;
        if frame.switch_picker.is_some() {
            if stroke == Stroke::Escape {
                self.tap(Tap::Tool(Tool::ClosePicker), now);
            }
        } else if f.scrolling() && matches!(stroke, Stroke::Up | Stroke::Down) {
            self.turn(if stroke == Stroke::Up { 1 } else { -1 }, now);
        } else if !repeated {
            let mut key = f.keyboard(usage);
            if stroke == Stroke::Escape {
                if f.restore == Restore::Confirm || f.view == View::Remote {
                    key = Key::Back;
                }
                if matches!(f.view, View::Browser | View::Switches) {
                    key = f.menu_bindings().back;
                }
            }
            if self.remote() {
                key = match key {
                    Key::NavBack => Key::Back,
                    Key::NavHome => Key::Home,
                    _ => key,
                };
            }
            if key != Key::None {
                self.tap(Tap::Key(key), now);
            }
        }
    }
    pub fn key(&mut self, stroke: Stroke, repeated: bool, modified: bool, time: u64) -> bool {
        use Stroke::*;
        if repeated && !matches!(stroke, Up | Down) {
            return false;
        }
        if let Some(usage) = stroke.usage()
            && (self.remote() || matches!(self.screen, Screen::Room(_) | Screen::Hid(_)))
        {
            if modified {
                return false;
            }
            self.navigate(stroke, usage, repeated, time);
            return true;
        }
        if self.remote() {
            if stroke == Space {
                self.tap(Tap::Key(Key::Play), time);
            }
            return true;
        }
        if let Screen::Replay(r) = &mut self.screen {
            match stroke {
                Space => r.toggle(time),
                Left => r.step(-1, time),
                Right => r.step(1, time),
                Home => r.restart(time),
                _ => return false,
            }
            self.tick(time);
            return true;
        }
        if matches!(self.screen, Screen::Step(_)) {
            if stroke == Escape {
                self.cancel(time);
            }
            return true;
        }
        if matches!(self.screen, Screen::Observe(_)) && self.monitor.retry && stroke == Letter('R')
        {
            self.tap(Tap::Tool(Tool::Retry), time);
            return true;
        }
        if !self.has_dial() {
            return false;
        }
        if matches!(self.screen, Screen::Denon(_))
            && !matches!(stroke, Up | Down | Letter('M' | 'W'))
        {
            return false;
        }
        match stroke {
            Up => self.turn(1, time),
            Down => self.turn(-1, time),
            Space => self.tap(Tap::Key(Key::Play), time),
            Letter('M') => self.tap(Tap::Key(Key::Mute), time),
            Letter('S') => self.tap(Tap::Key(Key::Scenes), time),
            Letter('W') => self.tap(Tap::Key(Key::Power), time),
            Letter(ch @ ('H' | 'I' | 'N' | 'L')) => {
                if let Screen::Room(dial) = &mut self.screen {
                    let now = time + self.offset;
                    dial.room_event(&ch.to_ascii_lowercase().to_string(), now);
                    dial.tick(now);
                }
            }
            _ => return false,
        }
        true
    }
}
