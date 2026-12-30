use super::*;
use puck_policy::model::{Restore, Screen as Backlight, View};
use puck_product::sim::Fault;

#[derive(Debug, Default, Clone, Copy)]
pub struct Tap {
    pub key: Key,
    pub tool: Tool,
    pub count: usize,
}
impl Tap {
    pub fn key(key: Key) -> Self {
        Self {
            key,
            count: 1,
            ..Default::default()
        }
    }
    pub fn tool(tool: Tool) -> Self {
        Self {
            tool,
            count: 1,
            ..Default::default()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stroke {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Escape,
    Home,
    Space,
    Letter(char),
}
impl Stroke {
    fn usage(self) -> Option<u32> {
        use Stroke::*;
        Some(match self {
            Up => 0x52,
            Down => 0x51,
            Left => 0x50,
            Right => 0x4f,
            Enter => 0x28,
            Escape => 0x29,
            Home => 0x4a,
            _ => return None,
        })
    }
}

fn room(dial: &mut Dial, tap: Tap, now: u64) {
    use Tool::*;
    match tap.tool {
        ScrollUp => dial.press(Key::ScrollUp, now),
        ScrollDown => dial.press(Key::ScrollDown, now),
        PlugTest => dial.open_picker(),
        PrevSwitch | NextSwitch => dial.move_picker(tap.tool == NextSwitch),
        ClosePicker => dial.selection = Option::None,
        Normal => dial.apply_test(Fault::Normal, now),
        Slow => dial.apply_test(Fault::Slow, now),
        Lost => dial.apply_test(Fault::Offline, now),
        Stale => dial.apply_test(Fault::Stale, now),
        Stuck => dial.apply_test(Fault::Stuck, now),
        Retry => {
            dial.run.retry(now);
        }
        Motion => dial.press(Key::Motion, now),
        Power => dial.press(Key::Power, now),
        Dark => dial.power.screen = Backlight::Dark,
        _ if tap.key != Key::None => {
            for _ in 0..tap.count.max(1) {
                dial.press(tap.key, now);
            }
        }
        _ => (),
    }
}

impl<P: Pipe> App<P> {
    pub fn wheel(&mut self, delta: i32, t: u64) {
        if !self.has_dial() {
            return;
        }
        self.wheel += delta;
        let steps = self.wheel / 120;
        self.wheel %= 120;
        if steps != 0 {
            self.turn(steps, t);
        }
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
                self.monitor = r.snapshot(now, settings);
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
        let Tap { key, tool, .. } = tap;
        if matches!(self.screen, Screen::Room(_) | Screen::Denon(_)) {
            if tool == Tool::Quieter {
                return self.turn(-1, time);
            }
            if tool == Tool::Louder {
                return self.turn(1, time);
            }
        }
        match &mut self.screen {
            Screen::Hid(p) => {
                views::hid::press(p, key, tool, now);
                p.tick(now);
            }
            Screen::Monitor(m) => {
                if let Some(shield) = m.shield() {
                    if let Some(line) = shield.press(key, tool, now)
                        && !self.pipe.write(&line)
                    {
                        shield.finish();
                    }
                    self.monitor = shield.snapshot(now);
                }
            }
            Screen::Step(s) => {
                if tool == Tool::ArmStep || s.rehearsal() && key == Key::ArmStep {
                    self.wheel = 0;
                    s.dial.arm(now);
                    s.dial.refresh(now);
                } else if tool == Tool::CancelStep || s.rehearsal() && key == Key::CancelStep {
                    s.cancel(now);
                } else if key == Key::Quieter {
                    self.turn(-1, time);
                }
            }
            Screen::Observe(observer) if self.monitor.retry && tool == Tool::Retry => {
                observer.retry();
                self.tick(time);
            }
            Screen::Denon(model) => {
                match key {
                    Key::Quieter => return self.turn(-1, time),
                    Key::Louder => return self.turn(1, time),
                    Key::Mute | Key::ScreenOff | Key::Wake | Key::Power => model.press(key, now),
                    _ => model.tool(tool, now),
                }
                model.update(now);
            }
            Screen::Room(dial) => {
                if tool == Tool::Advance {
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
        let f = &mut frame.face;
        if frame.switch_picker.is_some() {
            if stroke == Stroke::Escape {
                self.tap(Tap::tool(Tool::ClosePicker), now);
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
                self.tap(Tap::key(key), now);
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
                self.tap(Tap::key(Key::Play), time);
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
            self.tap(Tap::tool(Tool::Retry), time);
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
            Space => self.tap(Tap::key(Key::Play), time),
            Letter('M') => self.tap(Tap::key(Key::Mute), time),
            Letter('S') => self.tap(Tap::key(Key::Scenes), time),
            Letter('W') => self.tap(Tap::key(Key::Power), time),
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
