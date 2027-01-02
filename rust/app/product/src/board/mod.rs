//! Board integration. State follows the lifetime of its owning task.
#[cfg(feature = "emulator")]
mod cable;
mod media;
#[cfg(feature = "network-trial")]
mod recovery;
mod sdk;
mod settings;
#[cfg(feature = "board")]
mod wireless;
use crate::platform::{controls::Doorbell, store::Nvs};
use std::sync::Mutex;
static WAKE: Doorbell = Doorbell;
mod equipment;
mod guide;
mod handsets;
#[cfg(feature = "hid-trial")]
mod hid_trial;
#[cfg(feature = "hid-trial")]
use hid_trial as hid;
#[cfg(feature = "board-ble")]
mod bluedroid;
#[cfg(feature = "board-ble")]
use bluedroid as hid;
#[cfg(any(feature = "board-ble", feature = "hid-trial"))]
mod bluetooth_links;
#[cfg(any(feature = "hid-trial", feature = "board-ble"))]
mod player;

mod access;
mod assistant;
#[cfg(any(feature = "hid-trial", feature = "board-ble"))]
mod bluetooth;
mod capture;
mod configuration;
mod controller;
mod dispatch;
mod editor;
#[cfg(any(feature = "board", feature = "update-trial"))]
mod firmware;
mod inbox;
#[cfg(feature = "emulator")]
mod infrared;
mod keyboard;
mod network;
mod observations;
mod pairing;
#[cfg(any(feature = "board", feature = "network-trial"))]
mod phone;
mod reports;
mod route_log;
mod webmin;
use crate::device::timing;
use crate::lvgl::{
    Widget,
    admin::{Card, PasswordCard},
};
use crate::platform::controls::{self, BoardDisplay, DisplayLock, Refresh};
use crate::prelude::*;
#[cfg(feature = "board")]
use crate::{
    device::{
        maintenance::{self, Screen, worker},
        usb::link,
    },
    lvgl::admin::{PanelView, Startup},
};
use equipment::{Cancellation, DeviceReports, Endpoint, Links};
use media::Media;
use network::local;
use puck_controller::live::{
    self, Dial, PairReport, Publication, Receipts, SceneEvent, SceneUpdate,
};
use puck_controller::view::{History, Snapshots};
use puck_dial::{menu::Tab, model::NetworkInfo};
use puck_equipment::setup::Requester;
use puck_panel::Edge;
use puck_policy::network::Station;
use puck_policy::{approval::BrowserId, dial::browser::Action, room as policy, routing::Presses};
#[cfg(feature = "board")]
use puck_update::Source;
use puck_webmin::{Answer, Problem};
use settings::Settings;
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

#[derive(Default)]
struct Update {
    input: Option<Action>,
    pairing: Option<PairReport>,
    restore_failed: bool,
    settings_failed: bool,
    scene: Option<SceneEvent>,
    receipts: Receipts,
    reload: bool,
    refresh: bool,
    position: bool,
    network_changed: bool,
}
impl Update {
    fn empty(&self) -> bool {
        self.scene.is_none()
            && self.receipts.empty()
            && !self.refresh
            && !self.reload
            && !self.position
            && self.input.is_none()
            && self.pairing.is_none()
            && !self.restore_failed
            && !self.settings_failed
            && !self.network_changed
    }
    fn page(tab: Tab) -> Self {
        Self {
            input: Some(Action::Page(tab)),
            ..Self::default()
        }
    }
}
#[derive(Clone, Copy)]
struct Browser {
    id: BrowserId,
    window: Option<puck_policy::approval::Window>,
}
struct Room {
    settings: Settings,
    #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
    hid: crate::device::bluetooth::InputLink,
    #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
    links: bluetooth_links::Links,
    #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
    bluetooth: bluetooth::Dialog,
    #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
    player: Option<player::Panel>,
    dial: Box<Dial>,
    widget: Widget,
    refresh_timer: Refresh,
    password: PasswordCard,
    card: Card,
    proposal: Option<configuration::Proposal>,
    access: Option<access::Prompt>,
    #[cfg(feature = "emulator")]
    infrared: crate::device::infrared::Guide,
    #[cfg(any(feature = "board", feature = "update-trial"))]
    firmware: Option<firmware::UpdateSession>,
    #[cfg(feature = "update-trial")]
    startup: crate::lvgl::admin::Startup,
    #[cfg(any(feature = "board", feature = "network-trial"))]
    phone: Option<phone::Visit>,
    // The virtual wire stays up when the simulated station goes offline.
    #[cfg(feature = "network-trial")]
    trial_link: Station,
    devices: Links,
    level_evidence: live::volume::Evidence,
    cursor: policy::Room,
    presses: Presses,
    controls: Arc<AtomicU32>,
    control_browser: Option<BrowserId>,
    text_receipt: Option<keyboard::Receipt>,
    output: VecDeque<String>,
    history: History,
    frame: Publication,
    snapshots: Snapshots,
    displayed_assets: String,
    reports: DeviceReports,
    recovery: puck_equipment::recovery::Recovery,
    network: NetworkInfo,
    pending: Update,
    message: String,
    pairings: pairing::State,
    watch: bool,
    blocked_http: bool,
    capture: capture::Capture,
    routes: route_log::Trial,
    casting: bool,
    cast_message: String,
    editor_generation: u64,
    #[cfg(feature = "board")]
    maintenance: worker::Controller,
    #[cfg(feature = "board")]
    panel: PanelView,
}
fn contact(edge: Edge) {
    #[cfg(feature = "panel-stats")]
    crate::device::graphics::contact(matches!(edge, Edge::Down));
    if matches!(edge, Edge::Down) {
        controls::takeover();
    }
    timing::mark(
        match edge {
            Edge::Down => "down",
            Edge::Move => "move",
            Edge::Up => "up",
            Edge::Lost => "lost",
        },
        0,
    );
    controls::from_display();
}
impl Room {
    fn new(display: BoardDisplay, settings: Settings) -> Result<Box<Self>> {
        #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
        let player = player::Panel::load(&settings);
        let display_lock = DisplayLock::take();
        let password = PasswordCard::attach(&display, &display_lock);
        let mut dial = Box::new(Dial::new(
            Some(handsets::loader(&settings.library)),
            Some(settings.installed.model.clone()),
        ));
        dial.panel.prepare_with(crate::lvgl::artwork::prepare);
        let widget = display.widget(&display_lock, contact);
        let refresh_timer = Refresh::setup(&display, &display_lock);
        let mut cursor = policy::Room::default();
        cursor.boot(u32::from_ne_bytes(crate::platform::random::bytes()));
        #[cfg(feature = "board")]
        let (maintenance, panel) = {
            let controller = worker::Controller::new(settings.storage.clone());
            let w = settings.storage.lock().unwrap();
            let startup = Startup::watch(&display, &display_lock, w.valid())?;
            if settings.media.radio.configured().is_empty() {
                controller.session.show(if startup.checking() {
                    Screen::Boot
                } else {
                    Screen::Menu
                });
            }
            let enabled = maintenance::Available {
                lan: true,
                usb: link::enabled(Source::Usb),
                drive: link::enabled(Source::Drive),
            };
            let panel = PanelView::new(
                &display,
                &display_lock,
                startup,
                settings.installed.model.policy.theme.into(),
                w.setup.clone(),
                enabled,
            );
            (controller, panel)
        };
        #[cfg(feature = "update-trial")]
        let startup = crate::lvgl::admin::Startup::watch(
            &display,
            &display_lock,
            settings.storage.lock().unwrap().valid(),
        )?;
        Ok(Box::new(Self {
            #[cfg(feature = "update-trial")]
            startup,
            #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
            links: Default::default(),
            #[cfg(feature = "network-trial")]
            trial_link: settings.media.station.clone(),
            settings,
            #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
            hid: Default::default(),
            #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
            bluetooth: Default::default(),
            #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
            player,
            dial,
            widget,
            password,
            card: Card::attach(&display, &display_lock),
            proposal: None,
            access: None,
            #[cfg(feature = "emulator")]
            infrared: Default::default(),
            #[cfg(any(feature = "board", feature = "update-trial"))]
            firmware: None,
            #[cfg(any(feature = "board", feature = "network-trial"))]
            phone: None,
            refresh_timer,
            devices: Links::default(),
            level_evidence: Default::default(),
            cursor,
            presses: Presses::default(),
            controls: Arc::new(AtomicU32::new(1)),
            control_browser: None,
            text_receipt: None,
            output: VecDeque::new(),
            history: History::default(),
            frame: Publication::default(),
            snapshots: Snapshots::default(),
            displayed_assets: String::new(),
            reports: DeviceReports::default(),
            recovery: Default::default(),
            network: NetworkInfo::default(),
            pending: Update::default(),
            message: String::new(),
            pairings: pairing::State::default(),
            watch: true,
            blocked_http: false,
            capture: Default::default(),
            routes: Default::default(),
            casting: false,
            cast_message: String::new(),
            editor_generation: 0,
            #[cfg(feature = "board")]
            maintenance,
            #[cfg(feature = "board")]
            panel,
        }))
    }
    fn message_line(&mut self, line: String) {
        if self.output.len() == 32 {
            self.output.pop_front();
        }
        self.output.push_back(line);
    }
    fn record(&mut self, line: impl Into<String>) {
        let line = line.into();
        println!("OUTPUT {line}");
        self.message_line(line);
    }
    fn configure(&mut self) -> Answer<()> {
        self.controls.fetch_add(1, Ordering::AcqRel);
        self.editor_generation += 1;
        self.advance(
            Update {
                reload: true,
                refresh: true,
                ..Update::default()
            },
            0,
            None,
        )?;
        self.observe(now());
        Ok(())
    }
    fn in_setup(&self) -> bool {
        #[cfg(feature = "board")]
        return self.maintenance.session.screen() != Screen::Room;
        #[cfg(feature = "update-trial")]
        return self.startup.checking();
        #[cfg(not(any(feature = "board", feature = "update-trial")))]
        false
    }
    #[cfg(feature = "board")]
    fn maintenance_input(&mut self, power: bool) -> bool {
        let display_lock = DisplayLock::take();
        let session = &self.maintenance.session;
        if power && !self.panel.active(session) {
            self.password
                .update(&display_lock, None, &self.settings.saved, now());
            self.panel.open(session);
        }
        let active = self.panel.active(session);
        if active {
            self.panel.turn(controls::steps());
        }
        let command = self
            .panel
            .tick(&display_lock, session, worker::connected(), |_| {});
        drop(display_lock);
        if matches!(
            command,
            Some(maintenance::Command::Lan(puck_config::setup::Action::Lan))
        ) {
            self.open_access();
        } else if let Some(command) = command {
            self.maintenance.command(command);
        }
        active || self.panel.startup.checking()
    }
}
pub fn run() -> Result<()> {
    let display = controls::start(true)?;
    let settings = Settings::open()?;
    let first = !settings.saved.has_login();
    let mut room = Room::new(display, settings)?;
    #[cfg(feature = "board-ble")]
    if !bluedroid::start() {
        room.record("Bluetooth unavailable. Check board transport.");
    }
    room.setup()?;
    room.observe(now());
    room.configure().map_err(|p| p.message)?;
    let mut web = room.listener(first);
    loop {
        #[cfg(feature = "board")]
        if room.phone.is_none() && room.poll_board(&mut web).is_err() {
            room.record("Check network settings.");
        }
        #[cfg(feature = "network-trial")]
        if room.phone.is_none() {
            recovery::poll(&mut room, &mut web)?;
        }
        #[cfg(feature = "hid-trial")]
        room.trial_network(&mut web)?;
        room.start_web(&mut web);
        let delay = room.tick(&mut web);
        if let inbox::Listener::Ready(server) = &web
            && server.process(&mut room)
        {
            continue;
        }
        WAKE.wait(delay);
    }
}
