//! Time, input and rendering are supplied by the host. No connection to
//! real equipment is created by a demonstration dial.
use super::{Equipment as Devices, Home, Physical, Run, TvLink, Volume, switches::*};
use crate::{
    config::{Button, Config, files::factory},
    room::{
        Buttons, IrPreview,
        shortcuts::{Save, ShortcutEditor, Shortcuts, Storage},
    },
};
use puck_policy::{menu::Session, model::*};
use std::sync::Arc;
mod console;
mod display;
mod input;
pub use console::switch_test;

pub trait Browser {
    fn show(&self, face: &mut Face);
    fn scroll(&mut self, steps: i32);
    fn back(&mut self) -> bool;
    fn open(&mut self, key: Key) -> Option<(usize, Button)>;
}
pub type WriteDisplay = Box<dyn FnMut(&Settings) -> bool>;
/// A restored model can have different switch roles, so the list of
/// editable outlets has to be built against that same configuration.
pub struct Restored {
    pub config: Arc<Config>,
    pub outlets: Catalog,
}
impl From<Arc<Config>> for Restored {
    fn from(config: Arc<Config>) -> Self {
        Self {
            config,
            outlets: Catalog::default(),
        }
    }
}
pub type RestoreRoom = Box<dyn FnMut() -> Option<Restored>>;
#[derive(Default)]
pub struct Options {
    pub fixed: bool,
    pub link: TvLink,
    pub display: Option<WriteDisplay>,
    pub restore: Option<RestoreRoom>,
    pub catalog: Catalog,
    pub save_draft: Option<SaveDraft>,
}

pub struct Dial {
    pub cfg: Arc<Config>,
    pub power: Power,
    pub face: Face,
    pub run: Run,
    pub home: Home,
    pub devices: Devices,
    pub buttons: Buttons,
    pub volume: Volume,
    keyboard: Shortcuts,
    pub switches: SwitchMenu,
    pub ir: IrPreview,
    pub selection: Option<usize>,
    pub browser: Option<Box<dyn Browser>>,
    menu: Session,
    browser_origin: ListWindow,
    options: Options,
    prior: display::Labels,
}
impl Dial {
    pub const TICK_MS: u64 = 125;
    pub fn new(cfg: Arc<Config>, start: u64) -> Self {
        Self::create(
            cfg,
            start,
            Options {
                restore: Some(Box::new(|| Some(factory().model.clone().into()))),
                ..Default::default()
            },
            None,
        )
    }
    pub fn create(
        cfg: Arc<Config>,
        start: u64,
        mut options: Options,
        existing: Option<&Physical>,
    ) -> Self {
        let devices = Devices::new(&cfg, options.link, options.fixed, existing);
        let run = Run::new(cfg.clone(), devices.link != TvLink::Independent);
        let switches = SwitchMenu::new(
            cfg.clone(),
            std::mem::take(&mut options.catalog),
            options.save_draft.take(),
        );
        let mut d = Self {
            power: Power::default(),
            face: Face::default(),
            run,
            home: Home::default(),
            devices,
            buttons: Buttons::default(),
            volume: Volume::new(&cfg),
            keyboard: Shortcuts::installed(&cfg),
            switches,
            ir: IrPreview::default(),
            menu: Session::default(),
            browser_origin: ListWindow::default(),
            cfg,
            options,
            prior: Default::default(),
            selection: None,
            browser: None,
        };
        d.configure(start);
        d.refresh(start);
        d
    }
    fn configure(&mut self, now: u64) {
        self.run.host.roku_ir = true;
        self.menu = Session::default();
        self.buttons = Buttons::default();
        self.face = Face {
            settings: self.cfg.policy,
            display_save: if self.options.display.is_some() {
                DisplaySave::Ready
            } else {
                DisplaySave::Hidden
            },
            restore: if self.options.restore.is_some() {
                Restore::Ready
            } else {
                Restore::Hidden
            },
            has_switches: !self.cfg.switches().is_empty(),
            has_remotes: self.browser.is_some(),
            ..Default::default()
        };
        self.cfg.pages.install(&mut self.face, "");
        self.face.sync_settings();
        self.ir.dismiss();
        self.selection = None;
        self.power.accept(now, Key::Wake, false);
    }
    pub fn edit_shortcuts(&mut self, save: Save) {
        self.keyboard
            .configure(&mut self.face, &self.cfg, Storage::Local(save));
    }
    pub fn shortcut_editor(&mut self) -> ShortcutEditor<'_> {
        ShortcutEditor {
            keyboard: &mut self.keyboard,
            face: &mut self.face,
            config: &self.cfg,
            remotes: None,
        }
    }
    pub fn browse(&mut self, browser: Box<dyn Browser>) {
        self.face.has_remotes = true;
        self.face.sync_settings();
        let at = self
            .face
            .settings_list()
            .rows()
            .iter()
            .position(|&k| k == Key::Remotes)
            .unwrap_or(0) as i32;
        self.face.list.first = at.min(self.face.list.last());
        self.face.list.offset = 0;
        self.browser_origin = self.face.list;
        self.face.view = View::Browser;
        browser.show(&mut self.face);
        self.browser = Some(browser);
    }
    pub fn bind(&mut self, slot: usize, b: Button) {
        Arc::make_mut(&mut self.cfg).pages.bind(slot, b);
        let id = self.face.home_scene.clone().unwrap_or_default();
        self.cfg.pages.install(&mut self.face, &id);
        self.ir.dismiss();
        self.face.view = View::Home;
    }
    fn restore(&mut self, now: u64) {
        let Some(load) = &mut self.options.restore else {
            return;
        };
        let Some(Restored {
            config: next,
            outlets,
        }) = load()
        else {
            self.face.restore = Restore::Failed;
            self.run.host.log.line(now, "Restore defaults failed");
            return;
        };
        let connected = self.run.host.connected();
        self.devices.reconfigure(&self.cfg, &next);
        self.cfg = next;
        let mut run = Run::new(self.cfg.clone(), self.devices.link != TvLink::Independent);
        run.host.log = std::mem::take(&mut self.run.host.log);
        run.outlets = self.run.outlets.take();
        if let Some(p) = &mut run.outlets {
            p.start_scene();
        }
        run.set_connected(connected, now);
        self.run = run;
        self.volume = Volume::new(&self.cfg);
        self.keyboard = Shortcuts::installed(&self.cfg);
        self.switches.reset(self.cfg.clone(), outlets);
        self.run.host.log.line(now, "Restored factory defaults");
        self.configure(now);
    }
}
