//! Private, full-panel prompts. Neither these labels nor the buttons
//! belong to the shared dial model or its remote input map.
use super::{
    BoardDisplay, Clicks, DisplayLock, Handle, lv_display_get_layer_top, lv_obj_delete,
    media_lv_button, media_lv_clear, media_lv_label, media_lv_panel, media_lv_visible,
};
use puck_profiles::Secret;

pub struct Card {
    panel: Handle,
    click: Clicks,
    visible: bool,
    progress: Handle,
}

impl Card {
    pub fn attach(display: &BoardDisplay, _guard: &DisplayLock) -> Self {
        // SAFETY: the display and its top layer are locked during creation.
        let panel = unsafe {
            let panel = media_lv_panel(lv_display_get_layer_top(display.raw()), 0x10232c);
            media_lv_visible(panel, false);
            panel
        };
        Self {
            panel,
            click: Clicks::default(),
            visible: false,
            progress: std::ptr::null_mut(),
        }
    }

    pub fn visible(&self) -> bool {
        self.visible
    }

    pub fn take(&self, _guard: &DisplayLock) -> Option<usize> {
        self.click.take()
    }

    pub fn hide(&mut self, _guard: &DisplayLock) {
        // SAFETY: this deletes all children, including old click handlers.
        unsafe { media_lv_clear(self.panel, true) };
        self.click.take();
        self.visible = false;
        self.progress = std::ptr::null_mut();
    }

    /// Center-relative coordinates on the round panel. Use separate short
    /// lines so a long network or account name cannot displace an action.
    pub fn show(&mut self, guard: &DisplayLock, title: &str) {
        self.hide(guard);
        // SAFETY: the guard covers this panel and its new children.
        unsafe { media_lv_visible(self.panel, true) };
        self.visible = true;
        self.label(guard, -148, 24, title);
    }

    pub fn label(&self, _guard: &DisplayLock, y: i32, size: u32, content: &str) {
        let color = if size >= 24 { 0x83f4d7 } else { 0xe5eef0 };
        let width = if y.abs() >= 130 { 310 } else { 400 };
        let value = Secret::new(format!(
            "{}\0",
            content.split('\0').next().unwrap_or_default()
        ));
        // SAFETY: LVGL copies the NUL-terminated label while the display
        // is locked. The source buffer is wiped when it leaves scope.
        unsafe {
            media_lv_label(
                self.panel,
                value.as_ptr().cast(),
                0,
                y,
                size,
                color,
                width,
                0,
            )
        };
    }

    /// Keep the cancel button alive across progress changes, even if the
    /// user has a finger on it when another block completes.
    #[cfg(any(feature = "board", feature = "update-trial"))]
    pub fn progress(&mut self, _guard: &DisplayLock, percent: usize) {
        let line = super::text(&format!("{percent}%"));
        // SAFETY: this panel owns the label until hide clears both handles.
        unsafe {
            if self.progress.is_null() {
                self.progress =
                    media_lv_label(self.panel, line.as_ptr(), 0, 0, 32, 0x83f4d7, 340, 0);
            } else {
                super::lv_label_set_text(self.progress, line.as_ptr());
            }
        }
    }

    /// Only replace the text, so the countdown cannot swallow a tap.
    #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
    pub fn countdown(&mut self, guard: &DisplayLock, seconds: u64) {
        self.status_line(guard, &format!("{seconds} seconds left"));
    }

    #[cfg(any(feature = "hid-trial", feature = "board-ble", feature = "emulator"))]
    pub fn status_line(&mut self, _guard: &DisplayLock, message: &str) {
        let line = super::text(message);
        // SAFETY: the card owns the label until hide clears the handle.
        unsafe {
            if self.progress.is_null() {
                self.progress =
                    media_lv_label(self.panel, line.as_ptr(), 0, -105, 18, 0xe5eef0, 320, 0);
            } else {
                super::lv_label_set_text(self.progress, line.as_ptr());
            }
        }
    }

    pub fn button(&self, _guard: &DisplayLock, id: usize, at: (i32, i32), width: i32, label: &str) {
        let text = super::text(label);
        let (bg, fg) = if id == 0 {
            (0x294451, 0xe5eef0)
        } else {
            (0x83f4d7, 0x10232c)
        };
        // SAFETY: the panel owns both children. Its callback borrows a
        // stable mailbox address until the children are removed.
        unsafe {
            let button = media_lv_button(
                self.panel,
                self.click.handle(),
                id,
                at.0,
                at.1,
                width,
                58,
                28,
                bg,
                0x579c98,
            );
            media_lv_label(button, text.as_ptr(), 0, 0, 20, fg, width - 10, 0);
        }
    }

    pub fn choice(&self, guard: &DisplayLock, accept: &str) {
        self.button(guard, 0, (-83, 117), 148, "Cancel");
        self.button(guard, 1, (83, 117), 148, accept);
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        let _guard = DisplayLock::take();
        // SAFETY: retire the click handlers before dropping the mailbox.
        unsafe { lv_obj_delete(self.panel) };
    }
}
