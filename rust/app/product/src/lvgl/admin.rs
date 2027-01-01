//! A panel and its LVGL event mailbox stay on the serialized display
//! owner. No worker receives an LVGL pointer.
#[cfg(any(feature = "board", feature = "live"))]
mod card;
mod password;
use super::sdk::*;
use crate::{
    device::{maintenance::*, update::Esp},
    platform::controls::{BoardDisplay, DisplayLock},
    prelude::*,
};
#[cfg(any(feature = "board", feature = "live"))]
pub use card::Card;
pub use password::PasswordCard;
use puck_config::setup::{Action, Layout};
use puck_update::{Boot, Identity, Target};
use puck_webmin::Style;
use std::{
    cell::Cell,
    ffi::CString,
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
};

static REFRESHED: AtomicBool = AtomicBool::new(false);
pub(super) fn refreshed() {
    REFRESHED.store(true, Ordering::Release);
}
/// All access is serialized by the display lock. The callback borrows
/// the cell only. Its stable address survives moves of the panel owner.
#[derive(Default)]
struct Clicks(Rc<Cell<Option<usize>>>);

impl Clicks {
    fn handle(&self) -> Handle {
        Rc::as_ptr(&self.0).cast_mut().cast()
    }
    fn take(&self) -> Option<usize> {
        self.0.take()
    }
    fn pending(&self) -> bool {
        self.0.get().is_some()
    }
}

pub(super) unsafe fn click(owner: Handle, id: usize) {
    // SAFETY: the panel and password card delete their roots under the
    // same lock before releasing the mailbox. No Rc operations run here.
    let Some(inbox) = (unsafe { owner.cast::<Cell<Option<usize>>>().as_ref() }) else {
        return;
    };
    inbox.set(Some(id));
    crate::platform::controls::from_display();
}
fn text(value: &str) -> CString {
    CString::new(value).unwrap_or_default()
}
pub struct Startup {
    pub current: Identity,
    started: Option<u64>,
    loaded: bool,
}
impl Startup {
    pub fn watch(display: &BoardDisplay, _guard: &DisplayLock, loaded: bool) -> Result<Self> {
        let app = Esp::default();
        let current = app.current()?;
        let pending = app.pending();
        println!(
            "OTA boot {} {} {} pending={}",
            current.version,
            current.build,
            Esp::slot(),
            u8::from(pending)
        );
        if pending {
            REFRESHED.store(false, Ordering::Release);
            // SAFETY: registration runs on the locked board display. The
            // callback accesses only the static completion flag.
            unsafe {
                media_lv_boot(display.raw());
            }
        }
        Ok(Self {
            current,
            started: pending.then(now),
            loaded,
        })
    }
    pub fn checking(&self) -> bool {
        self.started.is_some()
    }
    pub(crate) fn tick(&mut self, _guard: &DisplayLock, ms: u64) -> Option<Command> {
        let waiting = ms.saturating_sub(self.started?);
        match puck_update::check_boot(
            waiting,
            REFRESHED.load(Ordering::Acquire),
            self.loaded,
            // SAFETY: the display lock protects LVGL's input list.
            unsafe { media_lv_input() },
        ) {
            Boot::Checking => None,
            Boot::Confirm if Esp::confirm() => {
                self.started = None;
                println!("OTA confirmed {}", Esp::slot());
                None
            }
            _ => Some(Command::Restart),
        }
    }
}
/// Child handles expire together whenever the maintenance page changes.
#[derive(Default)]
struct Dynamic {
    percent: Handle,
    time: Handle,
    prompt: Handle,
    displayed: LoginProgress,
    last_percent: u32,
}
impl Dynamic {
    fn bind(&mut self, field: Field, label: Handle) {
        match field {
            Field::Text => {}
            Field::Percent => self.percent = label,
            Field::Countdown => self.time = label,
            Field::Prompt => self.prompt = label,
        }
    }

    fn needs_repaint(&self, login: LoginProgress) -> bool {
        !self.prompt.is_null() && self.displayed.warning() != login.warning()
    }

    fn refresh(&mut self, login: LoginProgress, percent: u32) {
        // SAFETY: these labels belong to the currently mounted page.
        // The setters copy the string before the temporary is dropped.
        unsafe {
            if !self.percent.is_null() && self.last_percent != percent {
                lv_label_set_text(self.percent, text(&format!("{percent}%")).as_ptr());
                self.last_percent = percent;
            }
            if !self.time.is_null() && self.displayed.remaining != login.remaining {
                lv_label_set_text(self.time, text(&login.time()).as_ptr());
            }
            if !self.prompt.is_null()
                && (self.displayed.retry != login.retry || self.displayed.status != login.status)
            {
                lv_label_set_text(self.prompt, text(&login.prompt()).as_ptr());
            }
        }
        self.displayed = login;
    }
}
pub struct PanelView {
    panel: Handle,
    stop: Handle,
    stop_text: Handle,
    click: Clicks,
    keys: Vec<Action>,
    dynamic: Dynamic,
    pub startup: Startup,
    controls: Panel,
    pub style: Style,
    pages: Layout,
    enabled: Available,
}
impl PanelView {
    pub fn new(
        display: &BoardDisplay,
        guard: &DisplayLock,
        startup: Startup,
        style: Style,
        pages: Layout,
        enabled: Available,
    ) -> Self {
        let click = Clicks::default();
        let owner = click.handle();
        // SAFETY: mount under the display lock, with the active screen as
        // the common parent of the local controls and the setup overlay.
        let (panel, stop, stop_text) = unsafe {
            let parent = display.root(guard);
            let panel = media_lv_panel(parent, style.background);
            let stop = media_lv_button(
                parent,
                owner,
                usize::MAX,
                0,
                -210,
                138,
                30,
                14,
                style.dial.warning,
                style.dial.warning,
            );
            let label = media_lv_label(stop, c"".as_ptr(), 0, 0, 16, 0, 0, 0);
            media_lv_visible(panel, false);
            media_lv_visible(stop, false);
            (panel, stop, label)
        };
        Self {
            panel,
            stop,
            stop_text,
            click,
            keys: Vec::new(),
            dynamic: Dynamic::default(),
            startup,
            style,
            pages,
            enabled,
            controls: Panel::default(),
        }
    }
    pub fn active(&self, session: &Session) -> bool {
        self.controls.shown != Screen::Room || session.screen() != Screen::Room
    }
    pub fn open(&self, session: &Session) {
        if !self.active(session) && !self.startup.checking() {
            session.show(Screen::Menu);
        }
    }
    pub fn turn(&mut self, steps: i32) {
        self.controls.turn(steps);
    }
    fn draw(&mut self, s: &State) {
        self.controls.dirty = false;
        self.dynamic = Dynamic {
            displayed: s.login.progress,
            ..Dynamic::default()
        };
        self.keys.clear();
        self.click.take();
        // SAFETY: the children being destroyed are the old dynamic handles,
        // never used after clearing the table. Labels copy the input text.
        unsafe {
            media_lv_clear(self.panel, matches!(s.screen, Screen::Room | Screen::Live));
            media_lv_visible(self.stop, s.screen == Screen::Live);
            if s.screen == Screen::Live {
                let label = if s.login.control {
                    c"Control  /  Stop"
                } else {
                    c"Viewing  /  Stop"
                };
                lv_label_set_text(self.stop_text, label.as_ptr());
            }
        }
        let page = Page::make(
            self.style,
            &self.pages,
            &self.startup.current,
            s,
            self.controls.details,
            self.enabled,
        );
        for label in page.lines {
            let value = text(&label.value);
            // SAFETY: the parent is mounted and the lock covers this call.
            // LVGL copies the temporary C string into the new label.
            let raw = unsafe {
                media_lv_label(
                    self.panel,
                    value.as_ptr(),
                    label.x,
                    label.y - 233,
                    label.font as u32,
                    label.color,
                    label.width,
                    label.height,
                )
            };
            self.dynamic.bind(label.field, raw);
        }
        let owner = self.click.handle();
        let t = self.style.dial;
        for button in page.buttons {
            let r = button.rect;
            let (fill, pressed, ink) = if button.action == Action::Approve {
                (t.accent, t.accent, self.style.on_accent)
            } else {
                (self.style.button, self.style.highlight, t.text)
            };
            // SAFETY: all button callbacks borrow the same stable mailbox.
            unsafe {
                let widget = media_lv_button(
                    self.panel,
                    owner,
                    self.keys.len(),
                    r.x,
                    r.y,
                    r.width,
                    r.height,
                    t.button_radius.min(25),
                    fill,
                    pressed,
                );
                media_lv_label(
                    widget,
                    text(button.label).as_ptr(),
                    0,
                    0,
                    t.label_size as u32,
                    ink,
                    0,
                    0,
                );
            }
            self.keys.push(button.action);
        }
        if cfg!(feature = "ota") && s.screen == Screen::Login {
            if self.controls.details {
                println!("OTA LAN certificate {}", s.login.fingerprint);
            } else {
                println!("OTA LAN retry {}", s.login.progress.retry);
            }
        }
    }
    pub fn tick(
        &mut self,
        guard: &DisplayLock,
        session: &Session,
        connected: bool,
        changed: impl FnOnce(&State),
    ) -> Option<Command> {
        let ms = now();
        if let Some(cmd) = self.startup.tick(guard, ms) {
            return Some(cmd);
        }
        if session.screen() == Screen::Boot && !self.startup.checking() {
            session.show(Screen::Menu);
        }
        if let Some(i) = self.click.take() {
            if i == usize::MAX && session.screen() == Screen::Live {
                session.cancel();
            } else if let Some(&key) = self.keys.get(i)
                && let Some(job) = self.controls.press(session, key, ms, connected)
            {
                return Some(job);
            }
        }
        let before = self.controls.shown;
        let s = session.state();
        let event = self.controls.tick(&s, ms, connected);
        let login = s.login.progress;
        let repaint = self.controls.dirty || self.dynamic.needs_repaint(login);
        let snapshot = repaint.then(|| s.clone());
        drop(s);
        if let Some(snapshot) = snapshot {
            if before != self.controls.shown {
                changed(&snapshot);
            }
            self.draw(&snapshot);
        }
        self.dynamic.refresh(login, session.percent());
        event
    }
}
impl Drop for PanelView {
    fn drop(&mut self) {
        let _guard = DisplayLock::take();
        // SAFETY: delete both roots and their callbacks under the lock
        // before the mailbox and all child handles go out of scope.
        unsafe {
            lv_obj_delete(self.stop);
            lv_obj_delete(self.panel);
        }
    }
}
