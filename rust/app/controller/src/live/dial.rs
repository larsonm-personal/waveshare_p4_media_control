//! One live dial owns the face, input state and all pending work.
//! Each update applies observations, handles input, rechecks the route,
//! paints, and only then releases commands and edits to the caller.
mod display;
mod equipment;
mod feedback;
mod handset;
pub use feedback::{Notice, Stage};
mod inactive;
mod input;
mod phone;
mod publication;
mod review;
use handset::Selection;
pub use publication::{Publication, page};

use super::*;
use crate::prelude::*;
use avr_control::Compression;
use puck_config::{self as config, Config, Installed, Pages, files::factory};
use puck_dial::{
    menu::{Request, Session},
    model::*,
};
use puck_panel::Area;
use puck_panel::Fonts;
use puck_panel::Invalid;
use puck_panel::Presenter;
use puck_panel::Sample;
use puck_panel::TouchSurface;
use puck_policy::{
    assistant::Observation,
    dial::{self, Intent, Pending, browser::Action},
    routing,
};
use puck_room::{
    self as room, Buttons, IrPreview, State,
    shortcuts::{ShortcutEditor, Shortcuts, Storage},
};
use std::sync::Arc;

#[derive(Default)]
pub struct Facts<'a> {
    pub now: u64,
    pub readings: Option<Readings<'a>>,
    pub api: Option<&'a DeviceKeys<'a>>,
    pub network: Option<&'a NetworkInfo>,
    pub positions: Option<&'a Json>,
    pub role: &'a str,
    pub scene: Option<&'a SceneEvent>,
    pub input: Option<Action>,
    pub pairing: Option<&'a PairReport>,
    pub restore_failed: bool,
    pub settings_failed: bool,
    pub received: Receipts,
}
pub fn show_pages(face: &mut Face, pages: &Pages) {
    face.pages = pages.bindings.clone();
    face.has_shortcuts = true;
    face.has_pairing = true;
    face.reset_stock_files = true;
    if face.restore == Restore::Hidden {
        face.restore = Restore::Ready;
    }
    face.network.get_or_insert_with(Default::default);
    face.list = ListWindow::default();
    face.sync_settings();
}
pub struct Dial {
    pub model: Arc<Config>,
    policy: Settings,
    display: display::Display,
    pub face: Box<Face>,
    pub players: Players,
    pub panel: Remotes,
    roku: Emitter,
    player_key: Key,
    phone: Option<(Bluetooth, u32)>,
    pub buttons: Buttons,
    pub volume: Volume,
    pub direct: EquipmentControl,
    pub surface: TouchSurface,
    sources: routing::Pins,
    controls_current: bool,
    pub cue: Option<Sample>,
    inactive: Option<Sample>,
    pub touching: bool,
    controls: dial::Controls,
    menu: Session,
    pub scene: Scenes,
    delay: u64,
    resume: bool,
    keyboard: Shortcuts,
    pairing: PairMenu,
    preview: review::Preview,
    pub outlets: State,
    switches: SwitchFeedback,
    pub sampled: u64,
    pub ir: IrPreview,
    handset_key: String,
    notify: bool,
    feedback: feedback::Feedback,
    pending: Effects,
    pub presenter: Box<Presenter>,
    pub damage: Vec<Area>,
}
impl Dial {
    pub fn new(load: Option<Loader>, cfg: Option<Arc<Config>>) -> Self {
        let model = cfg.unwrap_or_else(|| factory().model.clone());
        let mut d = Self {
            policy: model.policy,
            display: Default::default(),
            players: Players::default(),
            scene: Scenes::new(model.clone()),
            model,
            face: Box::default(),
            panel: Remotes::new(load),
            roku: Default::default(),
            player_key: Key::None,
            phone: None,
            buttons: Default::default(),
            volume: Default::default(),
            direct: Default::default(),
            surface: Default::default(),
            sources: Default::default(),
            controls_current: false,
            cue: None,
            inactive: None,
            touching: false,
            controls: Default::default(),
            menu: Default::default(),
            delay: 0,
            resume: false,
            keyboard: Default::default(),
            pairing: Default::default(),
            preview: Default::default(),
            outlets: Default::default(),
            switches: Default::default(),
            sampled: 0,
            ir: Default::default(),
            handset_key: String::new(),
            notify: false,
            feedback: Default::default(),
            pending: Default::default(),
            presenter: Default::default(),
            damage: Vec::new(),
        };
        d.install_pages();
        d.refresh(Readings::default(), 0);
        d
    }
    fn shortcut_editor(&mut self) -> ShortcutEditor<'_> {
        ShortcutEditor {
            keyboard: &mut self.keyboard,
            face: &mut self.face,
            config: &self.model,
            remotes: Some(&self.panel),
        }
    }
    pub fn has_input(&self) -> bool {
        self.display.activity
            || self.surface.waiting()
            || self.panel.waiting()
            || !self.pending.empty()
            || self.controls.pending() != Pending::Empty
            || self.resume
    }
    pub fn local_contact(&self) -> bool {
        self.touching || self.display.activity || self.surface.waiting() || self.panel.waiting()
    }
    pub fn login_slot(&self) -> Option<At> {
        (self.face.screen == Screen::Awake
            && self.face.view == View::Network
            && self
                .face
                .network
                .as_ref()
                .is_some_and(|n| !n.webmin.is_empty()))
        .then_some(self.face.pages.layout.network.login)
    }
    pub fn level_wake(&self) -> u64 {
        self.controls.deadline()
    }
    pub fn cancel_level(&mut self, now: u64) {
        self.volume.reset(&mut self.controls, now);
        self.feedback.cancel_level();
        self.resume = false;
    }
    pub fn level_input(
        &mut self,
        start: u64,
        end: u64,
        evidence: Option<volume::Evidence>,
        generation: u64,
        signal: u64,
    ) {
        self.direct.generation = generation;
        self.direct.signal_at = Some(signal);
        self.volume.supply(start, end, evidence, generation);
    }
    pub fn observe_switches(&mut self, samples: &mut [Observation], generation: u64, now: u64) {
        self.direct.assistant = generation;
        self.switches.accept(&self.model, samples, generation, now);
        self.switches.bind(&mut self.outlets, &self.model);
        self.sampled = now;
    }
    pub fn adopt(&mut self, cfg: Arc<Config>) {
        self.policy = cfg.policy;
        self.controls_current = false;
        self.switches.bind(&mut self.outlets, &cfg);
        self.model = cfg;
    }
    fn install_pages(&mut self) {
        self.face.settings = self.policy;
        show_pages(&mut self.face, &self.model.pages);
        self.face.has_scene_preview = true;
        self.bind_home(true);
    }
    fn bind_home(&mut self, initialize: bool) {
        let id = self.scene.home_scene(self.players.navigation.unique);
        let c = &self.model;
        for (i, tile) in self.face.scene_tiles.iter_mut().enumerate() {
            if let Some(t) = c.targets.get(i + 1) {
                if initialize {
                    tile.label.clone_from(&t.label);
                    tile.icon = t.playback;
                }
                tile.selected = t.id == id;
            } else {
                *tile = SceneTile::default();
            }
        }
        let next = if c.pages.by_scene.contains_key(id) {
            id
        } else {
            ""
        };
        if initialize || self.face.home_scene.as_ref().is_some_and(|s| s != next) {
            let follow = self.face.pages.follow_player;
            c.pages.install(&mut self.face, id);
            self.ir.dismiss();
            if self.face.pages.follow_player != follow {
                self.face.pages_mut().follow_player = follow;
            }
        }
    }
    fn emitter(&self, source: Scene) -> Option<&Emitter> {
        match source {
            Scene::Roku => Some(&self.roku),
            Scene::Disc => self.panel.installed("disc").map(|m| &m.emitter),
            _ => None,
        }
        .filter(|e| e.commands != 0)
    }
    fn update_player(&mut self) {
        let disc = self.emitter(Scene::Disc).map_or(0, |e| e.commands);
        let selected = self
            .scene
            .row()
            .checked_sub(1)
            .and_then(|row| self.model.targets.get(row as usize));
        self.players.update(
            &self.scene.host.routes,
            &mut self.face,
            selected,
            self.scene.pending(),
            disc,
            self.roku.commands,
        );
    }
    fn refresh(&mut self, readings: Readings<'_>, now: u64) {
        self.players.read(&self.model, &mut self.face, readings);
        self.sampled = now;
        self.scene.follow(
            readings,
            &self.players.source,
            &self.outlets,
            now,
            &mut self.pending,
        );
        self.update_player();
        self.bind_home(false);
        if !self.direct.linked.iter().eq(readings.lighting) {
            self.direct.linked = readings.lighting.iter().cloned().collect();
        }
    }
    fn install(&mut self, install: &Installed, now: u64) {
        self.adopt(install.model.clone());
        self.display = Default::default();
        self.panel.configure(&install.wheel["remotes"]);
        let bluetooth = self.players.bluetooth;
        self.players = Players::default();
        self.players.bluetooth = bluetooth;
        self.roku = Emitter::new(&install.wheel["roku_ir"]);
        self.handset_key.clear();
        self.direct.configure(&self.model, now);
        self.buttons = Default::default();
        self.cancel_level(now);
        self.feedback.reset();
        self.scene.install(self.model.clone());
        self.controls = Default::default();
        self.pairing = Default::default();
        self.preview = Default::default();
        self.player_key = Key::None;
        self.phone = None;
        *self.face = Face::default();
        self.install_pages();
        self.face.edit(&mut self.menu, Request::Reset);
        self.pending = Default::default();
    }

    fn prepare(&mut self, facts: &Facts<'_>, install: Option<&Installed>) -> bool {
        self.delay = 0;
        let mut reuse = std::mem::take(&mut self.controls_current);
        let now = facts.now;
        if matches!(facts.input, Some(Action::Page(_))) || install.is_some() {
            reuse = false;
            self.surface.invalidate();
            self.panel.close(&mut self.face);
        }
        if let Some(install) = install {
            self.install(install, now);
        }
        if let Some(data) = facts.readings {
            reuse = false;
            self.refresh(data, now);
        }
        self.face.handsets = self.panel.available;
        if install.is_some() {
            self.keyboard.configure(
                &mut self.face,
                &self.model,
                Storage::Deferred { dirty: false },
            );
        }
        if let Some(network) = facts.network {
            self.face.network = Some(network.clone());
        }
        if let Some(reply) = facts.pairing {
            self.pairing.update(&mut self.face, reply);
        }
        if self.shortcut_editor().tick(now) {
            reuse = false;
        }
        if let Some(Action::Guide(enabled)) = facts.input {
            self.shortcut_editor().guide(enabled);
        }
        if facts.restore_failed {
            self.face.restore = Restore::Failed;
        }
        if let Some(Action::Page(page)) = facts.input {
            self.open_page(page, now);
        }
        if self.panel.viewing() && facts.readings.is_some() {
            self.panel.feedback("");
        }
        self.face.notice.clear();
        self.face.detail.clear();
        self.face.warning = false;
        reuse
    }

    pub fn update(
        &mut self,
        facts: &Facts<'_>,
        defer: bool,
        install: Option<&Installed>,
        fonts: Option<&dyn Fonts>,
    ) -> std::result::Result<(Publication, Effects), Invalid> {
        let reuse = self.prepare(facts, install);
        if let Some((id, status)) = facts.received.key {
            self.feedback.reply(id, status);
        }
        // A press collected on the remote must not become an automatic
        // player command if this very sample restored the receiver.
        let revoked = self.sync_phone();
        let compression = if revoked {
            None
        } else {
            self.apply_input(facts, reuse)?
        };
        self.update_display(facts)?;
        let scene = self.equipment(compression, defer, facts, revoked);
        self.preview.render(&mut self.face, &self.scene, facts.now);
        self.sync_phone();
        self.verify_origin();
        self.show_feedback(facts.now);
        self.panel.update_view(&mut self.face, facts.positions);
        if facts.settings_failed {
            self.face.notice = "Settings not saved".into();
            self.delay = 4000;
        }
        self.show(fonts)?;
        Ok((self.publication(scene), self.take_effects()))
    }
}
