use super::{
    BoardDisplay, Clicks, DisplayLock, Handle, lv_display_get_layer_top, lv_obj_delete,
    media_lv_button, media_lv_clear, media_lv_label, media_lv_slot, media_lv_visible,
};

/// The password is an independent LVGL object above the shared picture.
/// No browser gesture can click it or include it in a viewer snapshot.
pub struct PasswordCard {
    tap: Handle,
    access: Handle,
    menu: Clicks,
    click: Clicks,
    deadline: u64,
    slot: Option<puck_dial::model::At>,
}
impl PasswordCard {
    pub fn attach(display: &BoardDisplay, _guard: &DisplayLock) -> Self {
        let click = Clicks::default();
        let owner = click.handle();
        // SAFETY: the top layer belongs to the locked board display.
        // The mailbox stays at a stable address until the button is deleted.
        let tap = unsafe {
            media_lv_button(
                lv_display_get_layer_top(display.raw()),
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
        // SAFETY: the newly mounted button is still under the same lock.
        unsafe {
            media_lv_visible(tap, false);
        }
        let menu = Clicks::default();
        // SAFETY: an independent top-layer target. The display lock and
        // the retained mailbox have the same lifetime as the password tap.
        let access = unsafe {
            let button = media_lv_button(
                lv_display_get_layer_top(display.raw()),
                menu.handle(),
                0,
                0,
                126,
                257,
                54,
                27,
                0x294451,
                0x579c98,
            );
            media_lv_label(
                button,
                c"Identity and access".as_ptr(),
                0,
                0,
                20,
                0x83f4d7,
                245,
                0,
            );
            media_lv_visible(button, false);
            button
        };
        Self {
            tap,
            menu,
            access,
            click,
            deadline: 0,
            slot: None,
        }
    }
    pub fn take_access(&self, _guard: &DisplayLock, now: u64) -> bool {
        self.menu.take().is_some() && now < self.deadline
    }
    pub fn deadline(&self) -> u64 {
        self.deadline
    }
    pub fn pressed(&self, _guard: &DisplayLock) -> bool {
        self.click.pending()
    }
    pub fn due(&self, guard: &DisplayLock, now: u64) -> bool {
        self.pressed(guard) || self.deadline != 0 && now >= self.deadline
    }
    pub fn update(
        &mut self,
        guard: &DisplayLock,
        slot: Option<puck_dial::model::At>,
        store: &puck_profiles::devices::Devices,
        now: u64,
    ) {
        use crate::platform::store::Nvs;
        use puck_profiles::Secret;
        if slot == self.slot && !self.due(guard, now) {
            return;
        }
        self.slot = slot;
        let pressed = self.click.take().is_some();
        let area = slot.filter(|p| p.2 > 0);
        // SAFETY: the guard covers the button. No handle to a previous
        // password label survives this operation.
        unsafe {
            media_lv_clear(self.tap, area.is_none());
            media_lv_visible(self.access, false);
        }
        self.menu.take();
        let Some(puck_dial::model::At(x, y, width)) = area else {
            self.deadline = 0;
            return;
        };
        if pressed
            && self.deadline == 0
            && let Ok(code) = store.password(&Nvs)
            && !code.is_empty()
        {
            let text = Secret::new(format!("Webmin password\n\n{}\n\nTap to hide\0", *code));
            self.deadline = now + 30000;
            // SAFETY: the button is mounted and the label copies its NUL-terminated
            // text before the zeroizing temporary goes out of scope.
            unsafe {
                media_lv_slot(self.tap, 0, 0, 428, 200, true);
                media_lv_visible(self.access, true);
                media_lv_label(self.tap, text.as_ptr().cast(), 0, 0, 20, 0x83f4d7, 420, 0);
            }
        } else {
            self.deadline = 0;
            // SAFETY: position the locked button over the current login slot.
            unsafe {
                media_lv_slot(self.tap, x, y, width, 44, false);
            }
        }
    }
}
impl Drop for PasswordCard {
    fn drop(&mut self) {
        let _guard = DisplayLock::take();
        // SAFETY: remove the button and all callbacks before dropping click.
        unsafe {
            lv_obj_delete(self.tap);
            lv_obj_delete(self.access);
        }
    }
}
