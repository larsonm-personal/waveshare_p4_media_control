//! Board integration. State follows the lifetime of its owning task.
#[cfg(feature = "emulator")]
mod cable;
mod media;
mod sdk;
mod settings;
#[cfg(feature = "board")]
mod wireless;
use crate::{
    admin::Station,
    platform::{controls::Doorbell, store::Nvs},
    private::account::Access,
};
use std::sync::Mutex;
static LEASE: Mutex<Option<Station>> = Mutex::new(None);
static WAKE: Doorbell = Doorbell;
fn local(host: &str) -> bool {
    let lease = LEASE.lock().unwrap();
    let Some(station) = lease.as_ref() else {
        return false;
    };
    if !station.local(host) {
        return false;
    }
    let mask = u32::from_be_bytes(station.mask);
    let ip = u32::from(host.parse::<std::net::Ipv4Addr>().unwrap());
    ip & !mask != 0 && ip & !mask != !mask
}
impl Access for Nvs {
    fn local(&self, host: &str) -> bool {
        local(host)
    }
}
mod equipment;
mod handsets;

mod assistant;
mod capture;
mod controller;
mod dispatch;
mod editor;
mod inbox;
mod observations;
mod pairing;
mod reports;
mod webmin;
use crate::{
    admin::{Answer, Problem},
    device::timing,
    display::Edge,
    live::{self, Dial, PairReport, Publication, Receipts, SceneEvent, SceneUpdate},
    lvgl::{Widget, admin::PasswordCard},
    platform::{
        controls::{self, DisplayLock, Refresh},
        sdk::Handle,
    },
    prelude::*,
};
#[cfg(feature = "board")]
use crate::{
    device::{
        maintenance::{self, Screen, worker},
        update::Source,
        usb::link,
    },
    lvgl::admin::{PanelView, Startup},
};
use equipment::{Cancellation, Link};
use media::Media;
use puck_policy::{
    approval, dial::browser::Action, menu::Tab, model::NetworkInfo, room as policy,
    routing::Presses,
};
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
#[derive(Clone, Default)]
struct Browser {
    id: String,
    setup: bool,
    on_dial: bool,
}
struct Room {
    settings: Settings,
    dial: Box<Dial>,
    widget: Widget,
    refresh_timer: Refresh,
    password: PasswordCard,
    devices: BTreeMap<&'static str, Link>,
    level_evidence: live::volume::Evidence,
    cursor: policy::Room,
    presses: Presses,
    controls: Arc<AtomicU32>,
    control_browser: String,
    output: VecDeque<String>,
    history: VecDeque<(u64, reports::Event)>,
    dropped: u32,
    frame: Publication,
    prepared: Option<Arc<reports::Picture>>,
    displayed_assets: String,
    web_controls: Option<Arc<Json>>,
    readings: Json,
    keys: Json,
    network: NetworkInfo,
    pending: Update,
    message: String,
    open_form: String,
    watch: bool,
    review: approval::Review,
    setup_owner: String,
    window: approval::Ticket,
    shield_prompt: bool,
    capture: capture::Capture,
    casting: bool,
    cast_message: String,
    enrollment: Option<assistant::Setup>,
    editor_generation: u64,
    attempt: Option<pairing::Attempt>,
    candidates: BTreeMap<String, Json>,
    candidate_window: u64,
    candidate_base: u64,
    #[cfg(feature = "board")]
    maintenance: worker::Controller,
    #[cfg(feature = "board")]
    panel: PanelView,
    #[cfg(feature = "board")]
    next_network_check: u64,
}
fn contact(edge: Edge) {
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
    fn new(display: Handle, settings: Settings) -> Result<Box<Self>> {
        let _display = DisplayLock::take();
        Widget::background(0);
        let password = unsafe { PasswordCard::attach(display) };
        let dial = Box::new(Dial::new(
            Some(settings.library.loader()),
            Some(settings.installed.model.clone()),
        ));
        let widget = dial.widget(Some(Box::new(contact)));
        let refresh_timer = unsafe { Refresh::setup(display) };
        let mut cursor = policy::Room::default();
        cursor.boot(u32::from_ne_bytes(crate::admin::sdk::random()));
        #[cfg(feature = "board")]
        let (maintenance, panel) = {
            let controller = worker::Controller::new(settings.storage.clone());
            let w = settings.storage.lock().unwrap();
            let startup = unsafe { Startup::watch(display, w.valid())? };
            if settings.media.radio.configured.is_empty() {
                controller.session.show(if startup.checking() {
                    Screen::Boot
                } else {
                    Screen::Menu
                });
            }
            let enabled = maintenance::Available {
                lan: false,
                usb: link::enabled(Source::Usb),
                drive: link::enabled(Source::Drive),
            };
            let panel = PanelView::new(
                startup,
                settings.installed.model.policy.theme.into(),
                w.setup.clone(),
                enabled,
            );
            (controller, panel)
        };
        Ok(Box::new(Self {
            settings,
            dial,
            widget,
            password,
            refresh_timer,
            devices: BTreeMap::new(),
            level_evidence: Default::default(),
            cursor,
            presses: Presses::default(),
            controls: Arc::new(AtomicU32::new(1)),
            control_browser: String::new(),
            output: VecDeque::new(),
            history: VecDeque::new(),
            dropped: 0,
            frame: Publication::default(),
            prepared: None,
            displayed_assets: String::new(),
            web_controls: None,
            readings: Json::object(),
            keys: Json::object(),
            network: NetworkInfo::default(),
            pending: Update::default(),
            message: String::new(),
            open_form: String::new(),
            watch: true,
            review: approval::Review::default(),
            setup_owner: String::new(),
            window: approval::Ticket::default(),
            shield_prompt: false,
            capture: Default::default(),
            casting: false,
            cast_message: String::new(),
            enrollment: None,
            editor_generation: 0,
            attempt: None,
            candidates: BTreeMap::new(),
            candidate_window: 0,
            candidate_base: 0,
            #[cfg(feature = "board")]
            maintenance,
            #[cfg(feature = "board")]
            panel,
            #[cfg(feature = "board")]
            next_network_check: 0,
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
    fn bind(&mut self, name: &str) {
        if self
            .attempt
            .as_ref()
            .is_some_and(|a| a.pending() && a.device == name)
        {
            self.cancel_attempt();
        }
        self.editor_generation += 1;
        if name == "home_assistant" {
            self.dial.observe_switches(&[], 0, now());
        }
        if name == "denon" {
            self.dial.cancel_level(now());
            self.pending.receipts.level = live::Outcome::None;
            self.level_evidence = Default::default();
            self.capture.finish();
        }
        if name == "shield" {
            self.shield_prompt = false;
        }
        let mut config = if name == "home_assistant" {
            self.assistant_config()
        } else {
            self.settings.saved.get(name)
        };
        if config["host"].as_str().is_some_and(|host| !local(host)) {
            config = Json::object();
        }
        if let Some(d) = self.devices.get_mut(name) {
            d.configure(config, self.watch);
        }
    }
    fn bind_all(&mut self) {
        let names = self.devices.keys().copied().collect::<Vec<_>>();
        for name in names {
            self.bind(name);
        }
    }
    fn setup(&mut self) -> Result<()> {
        let media = &self.settings.media;
        let saved = &mut self.settings.saved;
        let sta = &media.station;
        if !saved.has("webmin") && !sta.ssid.is_empty() {
            saved.generate_login(&Nvs, &sta.ssid, &media.random)?;
        }
        if sta.lan(saved.get("webmin")["wifi_ssid"].text()).prefix == 0 {
            self.network = NetworkInfo {
                hint: "Connect to the configured Wi-Fi".into(),
                ..NetworkInfo::default()
            };
            return Ok(());
        }
        self.network = NetworkInfo {
            ssid: sta.ssid.clone(),
            ip: sta.host(),
            bars: media.bars,
            ..NetworkInfo::default()
        };
        if self.devices.is_empty() {
            for name in ["discovery", "denon", "shield", "tv"] {
                self.devices.insert(
                    name,
                    Link::start(name, self.settings.installed.model.clone())?,
                );
            }
            self.bind_all();
            self.start_assistant().map_err(|p| p.message)?;
        } else {
            self.bind_all();
        }
        Ok(())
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
        )
    }
    fn serve(&mut self, first: bool) -> Option<inbox::Dashboard> {
        if self.network.ip.is_empty() {
            self.record("Webmin unavailable. Connect to the configured Wi-Fi.");
            return None;
        }
        let dashboard = match inbox::Dashboard::open(&mut self.settings) {
            Ok(server) => server,
            Err(_) => {
                self.record("Webmin unavailable. Check network settings.");
                return None;
            }
        };
        self.network.webmin = format!("https://{}:{}", self.network.ip, crate::admin::web::PORT);
        let mut update = if first {
            Update::page(Tab::Network)
        } else {
            Update::default()
        };
        update.network_changed = true;
        if let Err(e) = self.advance(update, 0, None) {
            self.record(e.message);
        }
        Media::sync();
        println!("Webmin ready");
        Some(dashboard)
    }
    fn in_setup(&self) -> bool {
        #[cfg(feature = "board")]
        return self.maintenance.session.screen() != Screen::Room;
        #[cfg(not(feature = "board"))]
        false
    }
    #[cfg(feature = "board")]
    fn maintenance_input(&mut self) -> bool {
        let _display = DisplayLock::take();
        let session = &self.maintenance.session;
        if controls::power() && !self.panel.active(session) {
            self.password.update(None, &self.settings.saved, now());
            self.panel.open(session);
        }
        let active = self.panel.active(session);
        if active {
            self.panel.turn(controls::steps());
        }
        let command = self.panel.tick(session, worker::connected(), |_| {});
        drop(_display);
        if let Some(command) = command {
            self.maintenance.command(command);
        }
        active || self.panel.startup.checking()
    }
    #[cfg(feature = "board")]
    fn poll_board(&mut self, web: &mut Option<inbox::Dashboard>) -> Result<()> {
        let t = now();
        let Some((station, bars)) = self.settings.media.radio.poll(t) else {
            if t >= self.next_network_check {
                self.next_network_check = t + 2000;
            }
            return Ok(());
        };
        self.next_network_check = t + 2000;
        if station == self.settings.media.station {
            if bars != self.network.bars {
                self.settings.media.bars = bars;
                self.network.bars = bars;
                self.pending.network_changed = true;
            }
            return Ok(());
        }
        // Drop the request receiver before joining the TLS task, so a
        // handler awaiting a controller response is released immediately.
        *web = None;
        self.end_setup();
        self.cancel_attempt();
        self.candidates.clear();
        self.pending.pairing = None;
        self.capture.discard();
        self.control_browser.clear();
        controls::takeover();
        *LEASE.lock().unwrap() = Some(station.clone());
        self.settings.media.station = station;
        self.settings.media.bars = bars;
        if self.settings.media.station.ssid.is_empty() {
            for d in self.devices.values_mut() {
                d.configure(Json::object(), false);
            }
            self.enrollment = None;
            self.cursor.disconnected();
            self.network = NetworkInfo {
                hint: "Waiting for Wi-Fi".into(),
                ..NetworkInfo::default()
            };
        } else {
            let first = !self.settings.saved.has("webmin");
            let ssid = &self.settings.media.radio.configured;
            if !first && self.settings.saved.get("webmin")["wifi_ssid"] != ssid.as_str() {
                self.settings.saved.allow_network(&Nvs, ssid)?;
            }
            self.setup()?;
            *web = self.serve(first);
        }
        self.observe(t);
        self.pending.network_changed = true;
        self.pending.refresh = true;
        Ok(())
    }
}
pub fn run() -> Result<()> {
    let display = controls::start(cfg!(feature = "board"))?;
    controls::configure()?;
    let settings = Settings::open()?;
    let first = !settings.saved.has("webmin");
    let mut room = Room::new(display, settings)?;
    room.setup()?;
    room.observe(now());
    room.configure().map_err(|p| p.message)?;
    let mut web = room.serve(first);
    loop {
        #[cfg(feature = "board")]
        if room.poll_board(&mut web).is_err() {
            room.record("Check network settings.");
        }
        let delay = room.tick();
        if let Some(server) = web.as_mut()
            && server.process(&mut room)
        {
            continue;
        }
        WAKE.wait(delay);
    }
}
