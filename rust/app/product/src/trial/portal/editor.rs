use super::*;
use crate::{
    config::{self, Config, editor::Devices},
    device::{
        handsets,
        records::{DRAWING, MAP},
        usb::{Change, Volume},
        wheel::Review,
    },
    display::{Preview, preview_commands},
    lvgl::Metrics,
    private::account::{self, Enrollment},
    room::{self, ButtonState, Feedback},
};
use media_clients::denon::Reading;
use puck_policy::model::Face;

pub(super) struct Snapshot {
    start: Arc<Face>,
    receiver: Reading,
    seen: room::State,
    time: u64,
    linked: bool,
}
impl Snapshot {
    pub fn new(start: Arc<Face>, dial: &sim::Dial) -> Self {
        Self {
            start,
            receiver: dial.devices.avr.clone(),
            seen: dial.run.host.seen.clone(),
            time: now(),
            linked: dial.run.outlets.is_some(),
        }
    }
    fn preview(&self, cfg: &Config) -> Result<Json> {
        let links = BTreeSet::new();
        let state = ButtonState {
            receiver: Some(&self.receiver),
            switches: cfg.switches(),
            seen: &self.seen,
            can_switch: self.linked,
            can_light: false,
        };
        let feedback = Feedback {
            links: &links,
            sending: false,
            notice: "",
        };
        let preview = Preview {
            actions: &cfg.pages,
            state,
            feedback,
            now: self.time,
            live: false,
        };
        preview_commands(&self.start, &preview, Some(cfg), |measure| {
            let _lock = DisplayLock::take();
            measure(&Metrics);
        })
    }
    pub fn read(&self, storage: &Settings, name: &str) -> Result<Json> {
        let wheel = storage.lock().unwrap();
        let cfg = &wheel.installed.model;
        match name {
            "dial" => self.preview(cfg),
            "ha" => Ok(account::describe(&Nvs, &cfg.plan.roles)),
            "ha-search" => Ok(discovery::search()),
            "ha-check" => Ok(assistant::check(cfg)),
            _ => {
                let mut outlets = Vec::new();
                if self.linked {
                    for item in &self.seen.switches {
                        outlets.push(item.at(self.time));
                    }
                }
                let controls = self.start.controls;
                wheel.section(
                    name,
                    Devices {
                        denon: true,
                        shield: true,
                        receiver: Some(&self.receiver),
                        playback: controls.playback,
                        navigation: controls.navigation,
                        outlets: &outlets,
                        lighting: None,
                    },
                )
            }
        }
    }
    pub fn edit(
        &self,
        storage: &Settings,
        account: &mut Enrollment,
        section: &str,
        mut text: Secret<String>,
        preview: bool,
    ) -> Result<Decision> {
        let wheel = storage.lock().unwrap();
        if section == "ha" {
            if preview {
                let data = account.check(&Nvs, &mut text).ok_or("Invalid account")?;
                return Ok(Decision::Preview(data));
            }
            let doc = config::local(text.as_bytes(), false)?;
            let proposal = account.stage(&Nvs, &wheel.installed.model.plan.roles, doc)?;
            return Ok(Decision::Account(proposal));
        }
        let change = wheel.review_section(section, &text)?;
        if !preview {
            return Ok(match change {
                Some(record) => Decision::Review(section.into(), Secret::new(record)),
                None => Decision::Preview(Json::object()),
            });
        }
        if section == "room" {
            return Ok(Decision::Preview(Json::object()));
        }
        let Some(record) = change else {
            return self.preview(&wheel.installed.model).map(Decision::Preview);
        };
        let mut doc = config::local(record, false)?;
        config::wheel::remove(&mut doc, "setup");
        let cfg = Config::parse(&doc)?;
        self.preview(&cfg).map(Decision::Preview)
    }
}

pub(super) enum Decision {
    Preview(Json),
    Account(account::Proposal),
    Review(String, Secret<String>),
}
pub(super) fn finish(
    work: &mut Work,
    s: &Session,
    edit: Decision,
    account: Enrollment,
) -> Result<Screen> {
    let (summary, mut text) = match edit {
        Decision::Preview(_) => return Err("Settings edit refused".into()),
        Decision::Account(proposal) => {
            work.account = account;
            return work.review(s, Change::Account(proposal));
        }
        Decision::Review(summary, text) => (summary, text),
    };
    let record = mem::take(&mut *text);
    let wheel = work.storage.lock().unwrap();
    let saved = wheel.choices();
    let selected = config::local(&record, false)?
        .get("remotes")
        .cloned()
        .unwrap_or_else(Json::object);
    let pack = if summary == "room" && saved != selected {
        let volume = Volume::mount(true)?;
        volume.publish_handsets(false, None)?;
        handsets::proposal(
            wheel.flash.as_ref(),
            wheel.bank(),
            &saved,
            &selected,
            &Default::default(),
            &Default::default(),
            |id| {
                let base = format!("remotes/{id}");
                Ok((
                    volume.read(&format!("{base}/profile.jsonc"), MAP)?,
                    volume.read(&format!("{base}/face.svg"), DRAWING)?,
                ))
            },
        )?
    } else {
        Vec::new()
    };
    let ticket = wheel
        .review_key(&record, &pack, Review::Editor)
        .map_err(|_| "Settings changed")?;
    drop(wheel);
    work.review(
        s,
        Change::Wheel {
            summary,
            record,
            pack,
            ticket,
        },
    )
}
