//! Resolve the selected profile and local IR assignments once at install.
//! Only the handoff to the equipment worker needs a shared command.
use super::Remotes;
use crate::{
    config::handsets::{Action, Button, Profile},
    live::Emission,
    prelude::*,
    room::shortcuts::{HandsetChoice, HandsetMenu, Handsets},
};
use avr_control::MenuKey;
use puck_policy::{
    bindings::{
        self, Device,
        catalog::{Available, Map, Verb},
    },
    model::Key,
    routing::{Delivery, Mode},
};
use std::sync::Arc;

/// The underlying map remains valid across redraws. A storage replacement
/// revokes both hit testing and image publication until reinstallation.
pub struct Handset {
    pub profile: Profile,
    pub svg: Arc<dyn Fn() -> Option<Arc<str>> + Send + Sync>,
    pub current: Option<Arc<dyn Fn() -> bool + Send + Sync>>,
}
impl Handset {
    pub fn valid(&self) -> bool {
        self.current.as_ref().is_none_or(|f| f())
    }
}
pub type Loader = Box<dyn Fn(&str) -> Option<Handset>>;
struct Assignment {
    id: Box<str>,
    emission: Arc<Emission>,
}

/// A remote has at most 128 assignments. Preserve their public key order.
/// The player mask can be narrower than the available IR assignments.
#[derive(Default)]
pub struct Emitter {
    keys: Vec<Assignment>,
    pub commands: u32,
}

impl Emitter {
    pub fn new(link: &Json) -> Self {
        let mut pad = Self::default();
        let Some(commands) = link["commands"]
            .as_object()
            .filter(|m| !m.is_empty() && m.len() <= puck_policy::regions::MAX_REGIONS)
        else {
            return pad;
        };
        let destination: Arc<str> = link["destination"].text().into();
        let group: Arc<str> = link["device"].text().into();
        pad.keys.reserve(commands.len());
        for (id, value) in commands {
            let Some(command) = value.as_str().filter(|s| !s.is_empty()) else {
                continue;
            };
            pad.commands |= Key::command_bit(id);
            pad.keys.push(Assignment {
                id: id.as_str().into(),
                emission: Arc::new(Emission {
                    destination: Arc::clone(&destination),
                    group: Arc::clone(&group),
                    command: command.into(),
                }),
            });
        }
        pad
    }

    pub fn player_keys(&self) -> impl Iterator<Item = &str> {
        self.keys.iter().filter_map(|key| {
            let enabled = self.commands & Key::command_bit(&key.id) != 0;
            enabled.then_some(key.id.as_ref())
        })
    }

    fn lookup(&self, id: &str) -> Option<&Arc<Emission>> {
        self.keys
            .iter()
            .find(|key| key.id.as_ref() == id)
            .map(|key| &key.emission)
    }

    pub fn emit(&self, id: &str) -> Option<Arc<Emission>> {
        self.lookup(id).cloned()
    }
}

pub struct InstalledMap {
    pub record: Handset,
    pub emitter: Emitter,
    mode: Mode,
}
fn install(choice: &Json, device: Device, record: Handset) -> Option<(InstalledMap, Map)> {
    let p = &record.profile;
    if p.buttons.is_empty()
        || !bindings::selected(
            p.device,
            device.role(),
            &p.id,
            p.revision,
            choice["profile"].text(),
            choice["revision"].as_u64()?.try_into().ok()?,
        )
    {
        return None;
    }
    let mode = match choice["mode"].as_str().unwrap_or("ip_only") {
        "ip_only" => Mode::IpOnly,
        "ir_only" => Mode::IrOnly,
        "ip_first" => Mode::IpFirst,
        _ => return None,
    };
    let ir = &choice["ir"];
    if mode != Mode::IpOnly && !ir["commands"].is_object() {
        return None;
    }
    let mut emitter = Emitter::new(ir);
    let mut map = Map::new(p.device, mode);
    let mut commands = 0;
    // A custom loader can supply an edited profile without reparsing the file.
    for (index, button) in p.buttons.iter().enumerate() {
        if p.buttons[..index].iter().any(|prior| prior.id == button.id) {
            return None;
        }
        commands |= map.add(
            button.action,
            &button.id,
            &button.label,
            &button.value,
            MenuKey::named(&button.value).is_some(),
            emitter.lookup(&button.id).is_some(),
        )?;
    }
    emitter.commands &= commands;
    Some((
        InstalledMap {
            record,
            emitter,
            mode,
        },
        map,
    ))
}

pub(super) fn facts(api: &Json, role: &str, value: &str) -> Option<Available> {
    if !api.is_object() {
        return None;
    }
    let has = |group: &str, key: &str| api[group].entries().iter().any(|s| s == key);
    Some(Available {
        own: has(role, value),
        receiver: has("receiver", value),
        menu: has("receiver", "menu"),
        input: has("receiver", "input"),
        compression: has("receiver", "compression"),
        port: has("tv_inputs", value),
        connected: !api[role].entries().is_empty(),
    })
}
pub fn reason(via: Delivery) -> &'static str {
    match via {
        Delivery::Disabled => "Key disabled",
        Delivery::RequiresApi => "Requires API",
        Delivery::Missing => "No IR command",
        Delivery::NoApp => "No app reported",
        Delivery::Busy => "Room busy",
        _ => "API unavailable",
    }
}
fn assignment(map: &InstalledMap, key: &Button, (verb, via): (Verb, Delivery)) -> String {
    let ir = via == Delivery::Infrared;
    let cmd = map
        .emitter
        .lookup(&key.id)
        .map_or("", |ir| ir.command.as_ref());
    if verb == Verb::Infrared || map.mode == Mode::IrOnly {
        return if ir {
            format!("IR {cmd}")
        } else {
            reason(via).into()
        };
    }
    let value = &key.value;
    match verb {
        Verb::Compression => format!("Denon DRC {value}"),
        Verb::TvInput => format!("LG input {value}"),
        Verb::ReceiverInput => format!("Denon input {value}"),
        Verb::Mute | Verb::Louder | Verb::Quieter if key.action == Action::ReceiverVolume => {
            format!("Denon {value}")
        }
        _ if ir => format!("{value} / IR {cmd}"),
        _ => value.clone(),
    }
}

impl Remotes {
    pub fn configure(&mut self, choices: &Json) {
        let offered =
            Device::ALL.map(|device| self.load.is_some() && choices.contains(device.role()));
        self.config = self.panel.configure(offered).expect("closed handset");
        self.catalog = Default::default();
        self.available.fill(false);
        let Some(load) = &self.load else { return };
        for device in Device::ALL {
            let role = device.role();
            let i = device.index();
            if !offered[i] {
                continue;
            }
            if let Some(record) = load(role).filter(Handset::valid)
                && let Some((item, map)) = install(&choices[role], device, record)
                && item.record.valid()
                && self.panel.install(self.config, map)
            {
                self.catalog[i] = Some(item);
                self.available[i] = true;
            }
        }
    }
    pub fn installed(&self, role: &str) -> Option<&InstalledMap> {
        self.installed_device(Device::from_role(role)?)
    }

    pub(super) fn installed_device(&self, device: Device) -> Option<&InstalledMap> {
        self.catalog[device.index()]
            .as_ref()
            .filter(|m| m.record.valid())
    }
    pub fn resolve(
        &self,
        role: &str,
        index: usize,
        api: Option<&Json>,
        busy: bool,
    ) -> Option<(Verb, Delivery)> {
        let device = Device::from_role(role)?;
        let key = self
            .installed_device(device)?
            .record
            .profile
            .buttons
            .get(index)?;
        let offer = api.and_then(|v| facts(v, role, &key.value));
        self.panel.maps().resolve(
            self.config,
            device,
            index,
            offer.unwrap_or_default(),
            busy || offer.is_none(),
        )
    }
}

impl Handsets for Remotes {
    fn menu(&self) -> HandsetMenu {
        let mut menu = HandsetMenu::default();
        for device in Device::ALL {
            let role = device.role();
            if let Some(map) = self.installed_device(device)
                && let Some(hints) = self.panel.maps().inspect(self.config, device)
            {
                for (button, hint) in map.record.profile.buttons.iter().zip(hints) {
                    if hint.0 != Verb::Disabled {
                        menu.entry(role.into()).or_default().push(HandsetChoice {
                            id: button.id.clone(),
                            label: button.label.clone(),
                            assignment: assignment(map, button, hint),
                        });
                    }
                }
            }
        }
        menu
    }
}
