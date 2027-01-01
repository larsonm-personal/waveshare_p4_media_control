//! List windows, row selection and keyboard navigation. Choice lists hold
//! all entries. Fixed menu slots are filled by the page owner.
use super::{DisplaySave, Face, Key, ListLayout, MenuBindings, ROW_KEYS, Restore, Screen, View};
use crate::gestures::UNITS;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenuSource {
    Switches,
    #[default]
    Ir,
    Compression,
    Shortcuts,
    Pairing,
    Bluetooth,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ListWindow {
    pub first: usize,
    pub count: usize,
    pub offset: i32,
}
impl ListWindow {
    pub const VISIBLE: usize = 4;
    const MAX_FIRST: usize = u16::MAX as usize;
    pub fn new(count: usize) -> Self {
        Self {
            count,
            ..Default::default()
        }
    }
    pub fn pixel_offset(self, height: i32) -> i32 {
        self.offset * height / UNITS
    }
    pub fn pixel_position(self, height: i32) -> i32 {
        (self.first.min(Self::MAX_FIRST) as i32)
            .saturating_mul(height)
            .saturating_add(self.pixel_offset(height))
    }
    /// The interaction format can address up to u16::MAX whole rows.
    pub fn last(self) -> usize {
        self.count
            .saturating_sub(Self::VISIBLE)
            .min(Self::MAX_FIRST)
    }
    pub fn position(self) -> i32 {
        self.pixel_position(UNITS)
    }
    pub fn limit(self) -> i32 {
        self.last() as i32 * UNITS
    }
    pub fn set(&mut self, position: i32) {
        let top = position.clamp(0, self.limit());
        self.first = (top / UNITS) as usize;
        self.offset = top % UNITS;
    }
    pub fn set_first(&mut self, row: usize) {
        self.first = row.min(self.last());
        self.offset = 0;
    }
    /// Move only enough to reveal a complete row. Preserve a fractional
    /// scroll position if the whole selected row already fits.
    pub fn reveal(&mut self, row: usize) {
        let bottom = (row.min(Self::MAX_FIRST + Self::VISIBLE - 1) as i32) * UNITS;
        let top = bottom - (Self::VISIBLE - 1) as i32 * UNITS;
        self.set(self.position().clamp(top, bottom));
    }
    pub fn pixels(&mut self, delta: i32) {
        self.set(self.position().saturating_add(delta));
    }
    pub fn scroll(&mut self, rows: i32) {
        self.pixels(rows.saturating_mul(UNITS));
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub title: String,
    pub note: String,
    pub opens: bool,
    pub local_only: bool,
    pub id: String,
}
impl Row {
    pub fn new(title: impl Into<String>, note: impl Into<String>, opens: bool) -> Self {
        Self {
            title: title.into(),
            note: note.into(),
            opens,
            ..Default::default()
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Menu {
    pub title: String,
    pub rows: [Row; 4],
    pub source: MenuSource,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choices {
    pub title: String,
    pub rows: Vec<Row>,
    pub current: Option<usize>,
    pub previous: ListWindow,
    pub cursor: Option<usize>,
    pub back: String,
    pub origin: View,
}
impl Default for Choices {
    fn default() -> Self {
        Self {
            title: Default::default(),
            rows: Default::default(),
            current: None,
            previous: Default::default(),
            cursor: None,
            back: "Back".into(),
            origin: Default::default(),
        }
    }
}

impl Face {
    pub fn menu_source(&self) -> MenuSource {
        match self.view {
            View::Choices => MenuSource::Compression,
            View::Pairing => MenuSource::Pairing,
            View::Shortcuts => MenuSource::Shortcuts,
            View::Switches => MenuSource::Switches,
            _ => self.menu.source,
        }
    }
    pub fn menu_bindings(&self) -> MenuBindings {
        if self.view == View::ScenePreview {
            return MenuBindings::default();
        }
        self.pages.menus[self.menu_source() as usize]
    }
    pub fn list_layout(&self) -> &ListLayout {
        if self.view == View::ScenePreview {
            static PREVIEW: std::sync::LazyLock<ListLayout> =
                std::sync::LazyLock::new(ListLayout::default);
            return &PREVIEW;
        }
        let layout = &self.pages.layout;
        if self.view == View::Settings {
            &layout.settings.list
        } else {
            &layout.menus[self.menu_source() as usize]
        }
    }
    pub fn choice_list(&self) -> bool {
        matches!(
            self.view,
            View::Choices | View::Shortcuts | View::Pairing | View::ScenePreview
        )
    }
    pub fn smooth_list(&self) -> bool {
        self.view == View::Settings || self.choice_list()
    }
    pub fn scrolling(&self) -> bool {
        self.smooth_list() || matches!(self.view, View::Browser | View::Switches)
    }
    pub fn close_choices(&mut self) {
        if self.view == View::Choices {
            self.list = self.choices.previous;
            self.view = self.choices.origin;
            self.choices = Choices::default();
        }
    }
    pub fn visible_row(&self, slot: usize) -> Option<&Row> {
        if slot >= ListWindow::VISIBLE + usize::from(self.list.offset != 0) {
            return None;
        }
        if self.choice_list() {
            self.choices.rows.get(self.list.first + slot)
        } else {
            self.menu.rows.get(slot)
        }
    }
    pub fn selected_row(&self, key: Key) -> Option<usize> {
        let slot = key.row_slot()?;
        (self.visible_row(slot)?.opens && self.menu_bindings().select)
            .then_some(self.list.first + slot)
    }
    pub fn keyboard(&mut self, usage: u32) -> Key {
        if self.screen != Screen::Awake
            || self.restore == Restore::Confirm
            || u16::try_from(usage).is_err()
        {
            return Key::None;
        }
        let mut cursor = Cursor {
            index: self.choices.cursor,
            current: self.choices.current,
            window: self.list,
            selectable: 0,
        };
        if self.choice_list() {
            for (slot, key) in ROW_KEYS.into_iter().enumerate() {
                if self.selected_row(key).is_some() {
                    cursor.selectable |= 1 << slot;
                }
            }
        }
        let back = match self.view {
            View::Favorites => self.pages.favorites.center,
            View::Network => self.pages.network.back,
            _ => self.menu_bindings().back,
        };
        let key = cursor.keyboard(
            self.view,
            usage,
            self.pages.follow_player,
            self.controls.navigation,
            back,
        );
        self.choices.cursor = cursor.index;
        self.list = cursor.window;
        key
    }
    pub fn settings_list(&self) -> SettingList {
        let mut result = SettingList::default();
        let active = |k| match k {
            Key::Switches => self.has_switches,
            Key::Remotes => self.has_remotes,
            Key::Shortcuts => self.has_shortcuts,
            Key::PairEquipment => self.has_pairing,
            Key::NetworkInfo => self.network.is_some(),
            Key::SaveDisplay => self.display_save != DisplaySave::Hidden,
            Key::RestoreDefaults => self.restore != Restore::Hidden,
            _ => false,
        };
        for section in self.pages.settings.sections {
            if section == Key::DisplayRows {
                for row in self.pages.settings.rows {
                    if row != Key::None {
                        result.push(row);
                    }
                }
            } else if active(section) {
                result.push(section);
            }
        }
        result
    }
    pub fn sync_settings(&mut self) {
        self.list.count = self.settings_list().len;
        self.list.pixels(0);
    }
}

#[derive(Default)]
pub struct SettingList {
    rows: [Key; 13],
    len: usize,
}
impl SettingList {
    pub fn rows(&self) -> &[Key] {
        &self.rows[..self.len]
    }

    pub fn visible(&self, list: ListWindow) -> &[Key] {
        let first = list.first.min(self.len);
        let end = (first + ListWindow::VISIBLE + usize::from(list.offset != 0)).min(self.len);
        &self.rows[first..end]
    }

    fn push(&mut self, key: Key) {
        if self.len < self.rows.len() {
            self.rows[self.len] = key;
            self.len += 1;
        }
    }
    /// Keep confirmation away from the press that opened the dialog.
    pub fn confirm_row(&self, list: ListWindow) -> i32 {
        let index = self
            .rows()
            .iter()
            .position(|&k| k == Key::RestoreDefaults)
            .unwrap_or(self.len);
        let start = index as i32 * UNITS - list.position();
        [2, 3, 0]
            .into_iter()
            .find(|&i| (start - i * UNITS).abs() >= UNITS)
            .unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Cursor {
    pub index: Option<usize>,
    pub current: Option<usize>,
    pub window: ListWindow,
    pub selectable: u32,
}

impl Cursor {
    pub fn keyboard(
        &mut self,
        screen: View,
        usage: u32,
        follow: bool,
        navigation: bool,
        back: Key,
    ) -> Key {
        let escape = usage == 0x29;
        if matches!(
            screen,
            View::Choices | View::Shortcuts | View::Pairing | View::ScenePreview
        ) {
            if escape {
                return back;
            }
            let rows = self.window.count;
            if rows != 0 && matches!(usage, 0x51 | 0x52) {
                let index = match self.index.or(self.current) {
                    None => self.window.first,
                    Some(row) if usage == 0x51 => row.saturating_add(1),
                    Some(row) => row.saturating_sub(1),
                }
                .min(rows - 1);
                self.index = Some(index);
                self.window.reveal(index);
            } else if matches!(usage, 0x28 | 0x58)
                && let Some(index) = self.index
                && index < rows
                && let Some(slot) = index.checked_sub(self.window.first)
                && let Some(&key) = ROW_KEYS.get(slot)
                && self.selectable & (1 << slot) != 0
            {
                return key;
            }
            return Key::None;
        }
        match screen {
            View::Favorites | View::Network if escape => back,
            View::Settings | View::Scenes if follow && escape => Key::Home,
            View::Home | View::Keypad if follow && navigation => Key::usage(usage),
            _ => Key::None,
        }
    }
}
