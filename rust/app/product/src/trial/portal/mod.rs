//! One simulated browser on the P4 loopback interface. The worker owns
//! the TLS server and PC. Only the panel owner can deliver gestures.
mod browser;
mod client;
mod editor;
mod server;
mod viewer;
use super::*;
use crate::device::maintenance::worker::Settings;
use crate::platform::task;
pub(super) use client::Headers;
use player_clients::Identity;
use puck_policy::network::{Station, Subnet};
use puck_profiles::Secret;
use puck_sim as sim;
use puck_webmin::{LoginLimit, Style, Window};
use std::{
    ffi::CStr,
    sync::{
        OnceLock,
        atomic::{
            AtomicBool, AtomicU32,
            Ordering::{Acquire, Release},
        },
        mpsc,
    },
};

const HOST: &str = "127.0.0.1:8443";
const ORIGIN: &str = "https://127.0.0.1:8443";
const PASSWORD: &str = "TEST2-TRJAL-ABCD3-45678";
const SSID: &str = "Puck test network";

pub(super) fn network() -> Result<()> {
    static READY: OnceLock<bool> = OnceLock::new();
    // SAFETY: OnceLock restricts loopback setup and the test clock to one
    // call for this firmware boot.
    if *READY.get_or_init(|| unsafe { sdk::media_test_network() }) {
        Ok(())
    } else {
        Err("Loopback unavailable".into())
    }
}
pub(super) fn ca() -> &'static CStr {
    // SAFETY: EMBED_TXTFILES links a permanent, terminated CA file.
    unsafe { CStr::from_ptr(&raw const sdk::_binary_cacert_pem_start) }
}
pub(super) fn identity() -> Identity {
    // SAFETY: both test PEM files have static storage and terminators
    // supplied by the IDF text embedding step.
    unsafe {
        Identity {
            certificate: CStr::from_ptr(&raw const sdk::_binary_servercert_pem_start)
                .to_string_lossy()
                .into_owned(),
            key: Secret::new(
                CStr::from_ptr(&raw const sdk::_binary_prvtkey_pem_start)
                    .to_string_lossy()
                    .into_owned(),
            ),
        }
    }
}
fn fingerprint(der: &[u8]) -> Result<String> {
    if der.is_empty() {
        return Err("No certificate".into());
    }
    Ok(puck_storage::records::checksum(der)?.to_ascii_uppercase())
}

#[derive(Default)]
struct Gate {
    window: Mutex<Window>,
    skipped: AtomicU32,
    changed: AtomicBool,
    peer: AtomicU32,
    limit: Arc<Mutex<LoginLimit>>,
}
impl Gate {
    fn time(&self) -> u64 {
        now() + u64::from(self.skipped.load(Acquire))
    }
    fn left(&self) -> u32 {
        self.window.lock().unwrap().remaining(self.time())
    }
    fn retry(&self) -> u32 {
        self.limit.lock().unwrap().retry_after(now())
    }
    fn connected(&self) -> bool {
        !self.changed.load(Acquire) && self.left() != 0
    }
    fn shorten(&self) {
        let left = self.left();
        if left > 5 {
            self.skipped.fetch_add((left - 5) * 1000, Release);
        }
    }
    fn trusted(&self, peer: &[u8]) -> bool {
        let station = Station {
            interface: "st1".into(),
            ssid: SSID.into(),
            address: [192, 0, 2, 161],
            mask: [255, 255, 255, 224],
        };
        let Some(lan) = station.lan(SSID) else {
            return false;
        };
        let loopback = Subnet::host([127, 0, 0, 1]);
        self.connected()
            && loopback.allows(peer)
            && match self.peer.load(Acquire) {
                1 => lan.allows(&[192, 0, 2, 7]),
                2 => lan.allows(&[0x20, 1, 0xd, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 192, 0, 2, 162]),
                3 => lan.allows(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 255, 192, 0, 2, 7]),
                _ => lan.allows(&[192, 0, 2, 162]),
            }
    }
}

struct Shared {
    gate: Gate,
    session: Arc<Session>,
    frame: Mutex<viewer::Frame>,
    gestures: mpsc::SyncSender<viewer::Input>,
}
pub struct Ui {
    limit: Arc<Mutex<LoginLimit>>,
    shared: Option<Arc<Shared>>,
    keys: Option<mpsc::Receiver<viewer::Input>>,
    tx: Option<mpsc::SyncSender<String>>,
    start: Arc<puck_dial::model::Face>,
    css: String,
}
impl Ui {
    pub fn new(dial: &sim::Dial, style: Style) -> Result<Self> {
        Ok(Self {
            limit: Default::default(),
            shared: None,
            keys: None,
            tx: None,
            start: Arc::new(dial.face.clone()),
            css: style.css(),
        })
    }
    pub fn open(&mut self, c: &Controller, dial: &sim::Dial, preview: Arc<Mutex<String>>) {
        if c.session.enter(Source::Lan).is_err() {
            return;
        }
        let (gestures, keys) = mpsc::sync_channel(1);
        let (tx, rx) = mpsc::sync_channel(4);
        let gate = Gate {
            limit: self.limit.clone(),
            ..Default::default()
        };
        let shared = Arc::new(Shared {
            gate,
            session: c.session.clone(),
            frame: Default::default(),
            gestures,
        });
        self.shared = Some(shared.clone());
        self.tx = Some(tx);
        self.keys = Some(keys);
        let editor = editor::Snapshot::new(self.start.clone(), dial);
        let css = self.css.clone();
        c.run(Screen::Opening, move |work, _| {
            // The embedded test credentials were granted only for this
            // station. Installing Wi-Fi settings cannot extend that grant.
            if !work.network.is_empty() && work.network != SSID {
                return Err("Check Wi-Fi access".into());
            }
            let mut peer = browser::Pc::new(shared.clone(), rx, preview);
            let service = server::Service::new(shared, work.storage.clone(), editor, css)?;
            let server = service.open()?;
            let outcome = peer.serve();
            // Stop and join the HTTPS handler before inspecting a staged
            // update. Dropping an HTTP reply cannot install anything.
            drop(server);
            println!("OTA LAN closed");
            service.finish(work, outcome?)
        });
    }
    pub fn action(&self, action: Action, dial: &sim::Dial, screen: &mut Display) {
        let Some(shared) = &self.shared else {
            return;
        };
        match action {
            Action::Cancel => {
                self.send("close");
            }
            Action::Share | Action::Control if shared.session.screen() == Screen::Armed => {
                let control = action == Action::Control;
                shared.session.state().login.control = control;
                shared.frame.lock().unwrap().control = control;
                let lock = DisplayLock::take();
                screen.show(&dial.face);
                self.publish(screen, lock, true);
                self.send("follow");
            }
            _ => {}
        }
    }
    fn send(&self, command: &str) {
        if let Some(tx) = &self.tx {
            let _ = tx.try_send(command.to_owned());
        }
    }
    pub fn command(&self, command: &str, room: &mut room::Room, time: u64) {
        let Some(shared) = &self.shared else {
            return;
        };
        match command {
            "lastseconds" => shared.gate.shorten(),
            "switchwifi" | "noip" | "subnet" => {
                shared.gate.changed.store(true, Release);
                room.change(
                    if command == "switchwifi" {
                        "guest"
                    } else {
                        command
                    },
                    time,
                );
            }
            "unplug"
                if matches!(
                    shared.session.screen(),
                    Screen::Live | Screen::LoadingSettings | Screen::CheckingSettings
                ) =>
            {
                shared.session.cancel()
            }
            "unplug" => self.send("close"),
            "close" | "follow" => println!("OTA busy"),
            line => self.send(line),
        }
    }
}
