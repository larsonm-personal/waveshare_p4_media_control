//! Remember the optional setup checklist without creating a connection.
//! Assignment checks use a snapshot. Only the existing device forms can
//! request discovery, verify credentials, change a pairing or set a limit.
use super::*;
use equipment::Subscription;
use inbox::Client;
use puck_controller::view::Payload;
use puck_equipment::guide::{self, Connection};
use puck_policy::approval::Window;
use puck_profiles::devices::{Equipment, Guide};
use webmin::Access;

const STALE: &str = "The room changed. Reopen room setup and check the latest choices.";

impl Room {
    fn guide_connection(&self, peer: Endpoint) -> Connection {
        let linked = self.devices.get(peer).is_some_and(|d| d.linked());
        let blocked = peer == Endpoint::Assistant && self.blocked_http;
        Connection {
            linked,
            saved: linked || blocked || self.settings.saved.paired(peer),
            blocked,
        }
    }

    fn equipment_health(&self, readings: &Json) -> Json {
        let mut devices = Json::object();
        for id in Endpoint::PAIRABLE {
            devices.set(
                id.key(),
                guide::health(id, self.guide_connection(id), self.watch, readings),
            );
        }
        devices
    }

    fn bound_switches(&self) -> Vec<bool> {
        let account = self
            .devices
            .get(Endpoint::Assistant)
            .and_then(|d| match &d.subscription {
                Subscription::Assistant(account) => Some(account),
                _ => None,
            });
        self.settings
            .installed
            .model
            .switches()
            .iter()
            .enumerate()
            .map(|(i, role)| account.is_some_and(|a| a.bound_at(i, &role.id)))
            .collect()
    }

    /// Only publish labels and status here. Addresses and assignment IDs
    /// stay behind the existing setup confirmation.
    pub(super) fn health_report(&self, readings: &Json) -> Json {
        let config = &self.settings.installed.model;
        let devices = self.equipment_health(readings);
        let states = guide::switch_states(config, &self.bound_switches(), &devices, readings);
        let switches = config
            .switches()
            .iter()
            .zip(states)
            .map(|(role, state)| json!({"label":role.label,"state":state}))
            .collect();
        let mut report = Json::object();
        report["devices"] = devices;
        report["switches"] = Json::Array(switches);
        if self.casting {
            report.set(
                "cast",
                guide::health(
                    Endpoint::Cast,
                    self.guide_connection(Endpoint::Cast),
                    self.watch,
                    readings,
                ),
            );
        } else if !self.cast_message.is_empty() {
            report.set("cast", "ended");
        }
        report
    }

    pub(super) fn guide_header(&self, window: Option<Window>, devices: &Json) -> Json {
        let guide = self.settings.saved.guide();
        let mode = match guide {
            Some(progress) if !progress.finished => "resume",
            None if !Endpoint::PAIRABLE
                .iter()
                .any(|&id| self.guide_connection(id).saved) =>
            {
                "start"
            }
            _ => "available",
        };
        let mut header = json!({"mode":mode});
        if let Some(window) = window {
            let selected = guide.map(|g| g.selected).unwrap_or_else(|| Equipment {
                denon: self.guide_connection(Endpoint::Denon).saved,
                tv: self.guide_connection(Endpoint::Tv).saved,
                shield: self.guide_connection(Endpoint::Shield).saved,
                home_assistant: self.guide_connection(Endpoint::Assistant).saved,
            });
            header["selected"] = json!(selected);
            header["devices"] = devices.clone();
            header.set("revision", self.setup_revision(window.id));
        }
        header
    }

    fn check_guide(&mut self, user: BrowserId, revision: &str) -> Answer<Window> {
        let window = self.window(user, Access::Current)?;
        if self.setup_revision(window.id) != revision {
            return Err(Problem::conflict(STALE));
        }
        Ok(window)
    }

    fn save_guide(&mut self, user: BrowserId, revision: &str, progress: Guide) -> Answer {
        let window = self.check_guide(user, revision)?;
        self.idle()?;
        let previous = self.settings.saved.guide();
        if progress.finished && previous.is_none_or(|prior| prior.selected != progress.selected) {
            return Err(Problem::conflict(STALE));
        }
        if previous != Some(progress) {
            self.settings.saved.save_guide(&Nvs, progress)?;
            Media::sync();
            self.editor_generation += 1;
        }
        Ok(self.dashboard(&Browser {
            id: user,
            window: Some(window),
        }))
    }

    fn guide_snapshot(&self) -> Snapshot {
        let config = self.settings.installed.model.clone();
        let bound = self.bound_switches();
        let readings = self.reports.public();
        let devices = self.equipment_health(&readings);
        Snapshot {
            config,
            bound,
            devices,
            readings,
            tv_power: self.sample_scene(now()).tv_power,
        }
    }
}

struct Snapshot {
    config: Arc<puck_config::Config>,
    bound: Vec<bool>,
    devices: Json,
    readings: Json,
    tv_power: bool,
}

impl Client {
    pub(super) fn guide(&self, user: BrowserId, form: Json) -> Answer<Payload> {
        let revision = form["revision"].string();
        let action = form["action"].text();
        match action {
            "plan" | "finish" => {
                let selected = serde_json::from_value(form["selected"].clone())
                    .map_err(|_| "Choose the equipment for the guide.")?;
                let progress = Guide {
                    selected,
                    finished: action == "finish",
                };
                self.call(move |room| room.save_guide(user, &revision, progress))
                    .map(Payload::Data)
            }
            "check" => {
                let (snapshot, revision) = self.call(move |room| {
                    room.check_guide(user, &revision)?;
                    Ok((room.guide_snapshot(), revision))
                })?;
                let mut report = guide::assignments(
                    &snapshot.config,
                    &snapshot.bound,
                    &snapshot.devices,
                    &snapshot.readings,
                    snapshot.tv_power,
                );
                report["devices"] = snapshot.devices;
                report.set("revision", revision.as_str());
                self.call(move |room| room.check_guide(user, &revision))?;
                Ok(Payload::Data(report))
            }
            _ => Err("Choose a setup step.".into()),
        }
    }
}
