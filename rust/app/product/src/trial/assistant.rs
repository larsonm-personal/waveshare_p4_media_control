//! The simulator always connects to its own HTTPS peer. A browser
//! cannot redirect a saved token or a physical command to a real server.
mod peer;
use super::{Nvs, portal};
use crate::admin::sdk::Server;
use crate::platform::task;
use crate::prelude::*;
use assistant_client::{Choice, Choices, Outcome, Reading, service_outcome, switch_state};
use media_transport::http;
use puck_config::Config;
use puck_profiles::account::{Access, Account};
use puck_room::{self as room, LightingResult, Lights, Log, outlets::Switches};
use puck_sim as sim;
use std::sync::{Arc, mpsc};

pub use peer::revoke;
const ORIGIN: &str = "https://192.0.2.163:8444";
const WRONG: &str = "Use the simulated server.";

impl Access for Nvs {
    fn endpoint(&self, origin: &str) -> Result<http::Server> {
        if origin != ORIGIN {
            return Err(WRONG.into());
        }
        Ok(http::Server {
            host: "127.0.0.1".into(),
            port: 8444,
            tls: true,
            ca: Some(portal::ca()),
        })
    }
    fn lookup(&self, origin: &str, token: &str, choices: Choices) -> Result<Vec<Choice>> {
        let address = self.endpoint(origin)?;
        let _server = peer::start(false)?;
        choices.discover(address, token).map_err(Into::into)
    }
}

fn read(cfg: &Config) -> Result<Json> {
    let account = Account::load(&Nvs, &cfg.plan.roles)?.ok_or("Set up Home Assistant first.")?;
    let account = Arc::new(account);
    let mut client = account.connect(&Nvs)?;
    let _server = peer::start(false)?;
    let mut states = Json::object();
    for link in account.switches.iter().flatten() {
        let reply = client.read(&Nvs, &link.entity);
        let state = match &reply {
            Ok(reading) => match reading.state.as_str() {
                s @ ("on" | "off" | "unavailable") => s,
                _ => "unknown",
            },
            Err(error) => match error.outcome() {
                Outcome::StopSession => {
                    return Err("Check the saved server and authorize Home Assistant again.".into());
                }
                Outcome::Retry => {
                    return Err("No valid reply. Check the connection and try again.".into());
                }
                _ => "unavailable",
            },
        };
        states[&link.role] = state.into();
    }
    Ok(json!({"states":states}))
}
pub fn check(cfg: &Config) -> Json {
    read(cfg).unwrap_or_else(|error| json!({"error":error}))
}

struct Request {
    entity: String,
    operation: Operation,
    reset: bool,
}

enum Operation {
    Write(bool),
    Read { label: Option<String> },
}

enum Completion {
    Write(Outcome),
    Read {
        label: Option<String>,
        reply: Reading,
    },
}

struct Linked {
    _server: Server,
    account: Arc<Account>,
    switches: Switches,
    labels: Vec<String>,
    tx: mpsc::SyncSender<Request>,
    rx: mpsc::Receiver<Completion>,
    busy: bool,
    lighting: Option<mpsc::Receiver<Outcome>>,
    reset: bool,
    online: bool,
}
impl Linked {
    fn new(cfg: &Config) -> Result<Self> {
        let account = Account::load(&Nvs, &cfg.plan.roles)?.ok_or(WRONG)?;
        if account.origin != ORIGIN {
            return Err(WRONG.into());
        }
        let server = peer::start(true)?;
        let ids = account.switches.iter().map(|link| match link {
            Some(switch) => switch.entity.clone(),
            None => String::new(),
        });
        let switches = Switches::new(ids, cfg);
        let account = Arc::new(account);
        let client = Arc::clone(&account);
        let (tx, requests) = mpsc::sync_channel::<Request>(1);
        let (results, rx) = mpsc::sync_channel(1);
        // One long-lived worker owns the HTTP connection. An outlet
        // timeout never queues a second POST behind the first.
        task::start("ha_request", 24576, 4, move || {
            let Ok(mut client) = client.connect(&Nvs) else {
                return;
            };
            while let Ok(req) = requests.recv() {
                if req.reset {
                    client.disconnect();
                }
                let reply = match req.operation {
                    Operation::Write(on) => Completion::Write(service_outcome(client.write(
                        &Nvs,
                        &req.entity,
                        on,
                        &|| true,
                    ))),
                    Operation::Read { label } => Completion::Read {
                        label,
                        reply: client.read(&Nvs, &req.entity),
                    },
                };
                if results.send(reply).is_err() {
                    break;
                }
            }
        })?;
        let labels = cfg.switches().iter().map(|r| r.label.clone()).collect();
        Ok(Self {
            _server: server,
            account,
            switches,
            labels,
            tx,
            rx,
            busy: false,
            lighting: None,
            reset: false,
            online: true,
        })
    }
    fn send(&mut self, entity: String, operation: Operation) -> bool {
        if self
            .tx
            .try_send(Request {
                entity,
                operation,
                reset: self.reset,
            })
            .is_err()
        {
            self.switches.stop();
            return false;
        }
        self.reset = false;
        self.busy = true;
        true
    }
    fn observe(&mut self, now: u64, lights: &mut Lights, log: &mut Log) {
        if let Some(rx) = &self.lighting
            && let Ok(status) = rx.try_recv()
        {
            if status == Outcome::StopSession {
                self.switches.stop();
            }
            let result = match status {
                Outcome::Ok => LightingResult::Accepted,
                Outcome::Retry => LightingResult::Uncertain,
                _ => LightingResult::Refused,
            };
            lights.finish(result, now, log);
            self.lighting = None;
        }
        let completed = match self.rx.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.switches.stop();
                return;
            }
        };
        self.busy = false;
        match completed {
            Completion::Write(status) => {
                self.switches.record_write(status);
                if !self.switches.stopped() && status != Outcome::Ok {
                    log.line(
                        now,
                        "HA write unconfirmed. Read the switch before retrying.",
                    );
                }
            }
            Completion::Read { label, reply } => {
                if self.switches.record_read(switch_state(&reply), now)
                    && let (Some(label), Ok(reading)) = (label, reply)
                {
                    // Log before the next command can reach the other task.
                    println!("OUTPUT [{now} ms] SIM  HA read {label} {}", reading.state);
                }
            }
        }
    }
}
impl sim::SwitchPort for Linked {
    fn activate(&mut self, role: &str) -> bool {
        if !self.online || self.switches.stopped() || self.lighting.is_some() {
            return false;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        let account = Arc::clone(&self.account);
        let role = role.to_owned();
        let result = task::start("ha_scene", 24576, 4, move || {
            let outcome = match account.connect(&Nvs) {
                Ok(mut c) => service_outcome(c.activate_scene(&Nvs, &role, &|| true)),
                Err(_) => Outcome::StopSession,
            };
            let _ = tx.send(outcome);
        });
        if result.is_err() {
            return false;
        }
        self.lighting = Some(rx);
        true
    }
    fn start_scene(&mut self) {
        self.switches.start_scene();
    }
    fn lost_link(&mut self) {
        self.start_scene();
        self.reset = true;
    }
    fn sample(
        &mut self,
        seen: &mut room::State,
        online: bool,
        lights: &mut Lights,
        log: &mut Log,
        now: u64,
    ) -> room::Command {
        self.online = online;
        let stopped = self.switches.stopped();
        self.observe(now, lights, log);
        if !stopped && self.switches.stopped() {
            log.line(
                now,
                "HA session stopped. Restart and check Home Assistant authorization.",
            );
            println!("OTA linked stopped");
        }
        if !online || self.switches.stopped() {
            lights.linked.clear();
        } else if lights.linked.is_empty() {
            lights.linked.extend(self.account.lighting.keys().cloned());
        }
        self.switches.sample(seen);
        self.switches.waiting()
    }
    fn poll(&mut self, step: room::Decision, now: u64) -> Option<&'static str> {
        if !self.online || self.busy || self.switches.stopped() {
            return None;
        }
        if let Some((id, on)) = self.switches.begin_write(step, now) {
            return self
                .send(id, Operation::Write(on))
                .then_some("Home Assistant HTTPS (loopback)");
        }
        if let Some((index, id)) = self.switches.read(step, now) {
            let label = (step.phase != room::Phase::Ready).then(|| self.labels[index].clone());
            self.send(id, Operation::Read { label });
        }
        None
    }
}

pub fn event(dial: &mut sim::Dial, line: &str, now: u64) -> bool {
    if line == "tryha" && dial.run.outlets.is_none() {
        if !dial.run.can_reconfigure() || dial.devices.pending().is_some() || !dial.devices.service
        {
            dial.run.host.log.line(
                now,
                "Finish the scene and reconnect before testing HA links.",
            );
            println!("OTA linked available");
        } else if let Ok(linked) = Linked::new(&dial.cfg) {
            dial.run.outlets = Some(Box::new(linked));
            dial.run
                .host
                .log
                .line(now, "Using saved HA links on loopback until restart.");
            println!("OTA linked active");
        } else {
            dial.run
                .host
                .log
                .line(now, "Check the saved test account in Home Assistant setup.");
            println!("OTA linked stopped");
        }
        return true;
    }
    let Some(linked) = &mut dial.run.outlets else {
        return false;
    };
    let msg = match line {
        "dropha" => {
            peer::lose_reply();
            "The next HA command will take effect without a reply."
        }
        "lagha" => {
            peer::delay();
            "The next HA switch change will report its previous state once."
        }
        "denylight" => {
            peer::reject_lighting();
            "Test server will reject the next lighting request."
        }
        "denyha" => {
            peer::revoke();
            "Test server will reject the next request."
        }
        "outlets" | "n" | "rejoin" => {
            linked.lost_link();
            return false;
        }
        _ => return line.starts_with("s "),
    };
    dial.run.host.log.line(now, msg);
    true
}
