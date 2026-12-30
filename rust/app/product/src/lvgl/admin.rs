//! A panel and its LVGL event mailbox stay on the serialized display
//! owner. No worker receives an LVGL pointer.
use super::sdk::*;
use crate::{
    admin::Style,
    config::setup::{Action, Layout},
    device::{
        maintenance::*,
        update::{self, Identity, Target},
    },
    prelude::*,
};
use std::{
    cell::Cell,
    ffi::CString,
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

static REFRESHED: AtomicBool = AtomicBool::new(false);
pub(super) fn refreshed() {
    REFRESHED.store(true, Ordering::Release);
}
pub(super) unsafe fn click(owner: Handle, id: usize) {
    // SAFETY: PanelView pins this cell until both LVGL roots are deleted.
    unsafe { &*owner.cast::<Cell<Option<usize>>>() }.set(Some(id));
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
    /// # Safety
    /// The display is live and the caller holds the LVGL lock.
    pub unsafe fn watch(display: Handle, loaded: bool) -> Result<Self> {
        let app = update::Esp::default();
        let current = app.current()?;
        let pending = app.pending();
        println!(
            "OTA boot {} {} {} pending={}",
            current.version,
            current.build,
            update::Esp::slot(),
            u8::from(pending)
        );
        if pending {
            REFRESHED.store(false, Ordering::Release);
            unsafe {
                media_lv_boot(display);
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
    pub fn tick(&mut self, ms: u64) -> Option<Command> {
        let waiting = ms.saturating_sub(self.started?);
        match update::check_boot(
            waiting,
            REFRESHED.load(Ordering::Acquire),
            self.loaded,
            unsafe { media_lv_input() },
        ) {
            update::Boot::Checking => None,
            update::Boot::Confirm if update::Esp::confirm() => {
                self.started = None;
                println!("OTA confirmed {}", update::Esp::slot());
                None
            }
            _ => Some(Command::Restart),
        }
    }
}
#[derive(Default)]
struct Dynamic {
    percent: Handle,
    time: Handle,
    prompt: Handle,
}
pub struct PanelView {
    panel: Handle,
    stop: Handle,
    stop_text: Handle,
    click: Box<Cell<Option<usize>>>,
    keys: Vec<Action>,
    dynamic: Dynamic,
    pub startup: Startup,
    pub controls: Panel,
    pub style: Style,
    pub pages: Layout,
    pub enabled: Available,
    percent: u32,
    time: u32,
    last_retry: u32,
    status: u32,
}
impl PanelView {
    pub fn new(startup: Startup, style: Style, pages: Layout, enabled: Available) -> Self {
        let click = Box::new(Cell::new(None));
        let owner = ptr::from_ref(click.as_ref()).cast_mut().cast();
        // SAFETY: mount under the display lock, with the active screen as
        // the common parent of the local controls and the setup overlay.
        let (panel, stop, stop_text) = unsafe {
            let parent = lv_screen_active();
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
            percent: 0,
            time: 0,
            last_retry: 0,
            status: 0,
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
        self.dynamic = Dynamic::default();
        self.keys.clear();
        self.click.set(None);
        self.percent = 0;
        self.time = s.login.remaining;
        self.last_retry = s.login.retry;
        self.status = s.login.status;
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
            match label.field {
                Field::Text => {}
                Field::Percent => self.dynamic.percent = raw,
                Field::Countdown => self.dynamic.time = raw,
                Field::Prompt => self.dynamic.prompt = raw,
            }
        }
        let owner = ptr::from_ref(self.click.as_ref()).cast_mut().cast();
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
                println!("OTA LAN retry {}", s.login.retry);
            }
        }
    }
    fn refresh(&mut self, s: &State, percent: u32) {
        let login = &s.login;
        // SAFETY: dynamic labels live exactly until the next draw or drop.
        unsafe {
            if percent != self.percent && !self.dynamic.percent.is_null() {
                lv_label_set_text(self.dynamic.percent, text(&format!("{percent}%")).as_ptr());
                self.percent = percent;
            }
            if !self.dynamic.time.is_null() && self.time != login.remaining {
                lv_label_set_text(self.dynamic.time, text(&login.time()).as_ptr());
                self.time = login.remaining;
            }
            if !self.dynamic.prompt.is_null()
                && (self.last_retry != login.retry || self.status != login.status)
            {
                lv_label_set_text(self.dynamic.prompt, text(&login.prompt()).as_ptr());
                self.last_retry = login.retry;
                self.status = login.status;
            }
        }
    }
    pub fn tick(
        &mut self,
        session: &Session,
        connected: bool,
        changed: impl FnOnce(&State),
    ) -> Option<Command> {
        let ms = now();
        if let Some(cmd) = self.startup.tick(ms) {
            return Some(cmd);
        }
        if session.screen() == Screen::Boot && !self.startup.checking() {
            session.show(Screen::Menu);
        }
        if let Some(i) = self.click.take() {
            if i == usize::MAX && session.screen() == Screen::Live {
                session.cancel();
            } else if let Some(&key) = self.keys.get(i)
                && let Some(job) = self.controls.press(session, key)
            {
                return Some(job);
            }
        }
        let before = self.controls.shown;
        let s = session.state();
        let event = self.controls.tick(&s, ms, connected);
        if self.controls.dirty || !self.dynamic.time.is_null() || !self.dynamic.percent.is_null() {
            let snapshot = s.clone();
            drop(s);
            if before != self.controls.shown {
                changed(&snapshot);
            }
            if self.controls.dirty {
                self.draw(&snapshot);
            }
            self.refresh(&snapshot, session.percent());
        }
        event
    }
}
impl Drop for PanelView {
    fn drop(&mut self) {
        unsafe {
            lv_obj_delete(self.stop);
            lv_obj_delete(self.panel);
        }
    }
}

/// The password is an independent LVGL object above the shared picture.
/// No browser gesture can click it or include it in a viewer snapshot.
pub struct PasswordCard {
    tap: Handle,
    click: Box<Cell<Option<usize>>>,
    deadline: u64,
    slot: Option<puck_policy::model::At>,
}
impl PasswordCard {
    /// # Safety
    /// Display is live and the caller holds the LVGL lock.
    pub unsafe fn attach(display: Handle) -> Self {
        let click = Box::new(Cell::new(None));
        let owner = ptr::from_ref(click.as_ref()).cast_mut().cast();
        let tap = unsafe {
            media_lv_button(
                lv_display_get_layer_top(display),
                owner,
                0,
                0,
                0,
                1,
                1,
                26,
                0x10232c,
                0x10232c,
            )
        };
        unsafe {
            media_lv_visible(tap, false);
        }
        Self {
            tap,
            click,
            deadline: 0,
            slot: None,
        }
    }
    pub fn deadline(&self) -> u64 {
        self.deadline
    }
    pub fn due(&self, now: u64) -> bool {
        self.click.get().is_some() || self.deadline != 0 && now >= self.deadline
    }
    pub fn update(
        &mut self,
        slot: Option<puck_policy::model::At>,
        store: &crate::private::devices::Devices,
        now: u64,
    ) {
        use crate::{platform::store::Nvs, private::Secret};
        if slot == self.slot && !self.due(now) {
            return;
        }
        self.slot = slot;
        let pressed = self.click.take().is_some();
        let Some(puck_policy::model::At(x, y, width)) = slot.filter(|p| p.2 > 0) else {
            self.deadline = 0;
            unsafe {
                media_lv_clear(self.tap, true);
            }
            return;
        };
        unsafe {
            media_lv_clear(self.tap, false);
        }
        if pressed
            && self.deadline == 0
            && let Ok(code) = store.password(&Nvs)
            && !code.is_empty()
        {
            let text = Secret::new(format!("Webmin password\n\n{}\n\nTap to hide\0", *code));
            self.deadline = now + 30000;
            // lv_label_set_text copies its string before returning.
            unsafe {
                media_lv_slot(self.tap, 0, 0, 428, 200, true);
                media_lv_label(self.tap, text.as_ptr().cast(), 0, 0, 20, 0x83f4d7, 420, 0);
            }
        } else {
            self.deadline = 0;
            unsafe {
                media_lv_slot(self.tap, x, y, width, 44, false);
            }
        }
    }
}
impl Drop for PasswordCard {
    fn drop(&mut self) {
        unsafe {
            lv_obj_delete(self.tap);
        }
    }
}
