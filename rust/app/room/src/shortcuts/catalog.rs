//! Build the shortcut picker only when the editor or guide becomes visible.
//! Selecting a label grants no permission to send a command.
use super::*;
use avr_control::Compression;
use puck_policy::documents::HOME;
use std::collections::BTreeMap;

pub struct HandsetChoice {
    pub id: String,
    pub label: String,
    pub assignment: String,
}
pub type HandsetMenu = BTreeMap<String, Vec<HandsetChoice>>;

pub trait Handsets {
    fn menu(&self) -> HandsetMenu;
}

enum Actions {
    BuiltIn(Vec<Button>),
    Handset(&'static str),
}

pub(super) struct Catalog {
    groups: Vec<(String, Actions)>,
    handsets: HandsetMenu,
}
impl Catalog {
    pub(super) fn new(f: &Face, cfg: &Config, source: Option<&dyn Handsets>) -> Self {
        let mut groups = Vec::new();
        let device = |command| Button::Device {
            label: String::new(),
            command,
        };
        let mut receiver: Vec<_> = Compression::ALL
            .iter()
            .map(|&v| device(Equipment::Compression(v)))
            .collect();
        receiver.push(device(Equipment::Choose));
        let mut player = Vec::new();
        let mut dial = Vec::new();
        for &key in HOME {
            match key {
                Key::None => {}
                Key::Mute => receiver.push(Button::Key(key)),
                Key::Scenes | Key::Settings | Key::Favorites => dial.push(Button::Key(key)),
                _ => player.push(Button::Key(key)),
            }
        }
        for (i, t) in cfg.targets.iter().skip(1).enumerate() {
            dial.push(Button::Scene {
                id: t.id.clone(),
                key: SCENE_KEYS[i],
            });
        }
        dial.extend([Button::Key(Key::Home), Button::Key(Key::PageBack)]);
        if f.has_handsets() {
            dial.push(Button::Key(Key::FullRemote));
            for key in HANDSET_KEYS {
                if f.enabled_key(key) != Key::None {
                    dial.push(Button::Key(key));
                }
            }
        }
        let mut ha = Vec::new();
        for role in cfg.switches().iter().filter(|r| !r.guarded) {
            for on in [true, false] {
                ha.push(device(Equipment::Accessory {
                    target: role.id.clone(),
                    on,
                }));
            }
        }
        for id in cfg.plan.roles.lighting.keys() {
            ha.push(device(Equipment::Lighting(id.clone())));
        }
        groups.push(("Denon".into(), Actions::BuiltIn(receiver)));
        if !ha.is_empty() {
            groups.push(("Home Assistant".into(), Actions::BuiltIn(ha)));
        }
        groups.push(("Player".into(), Actions::BuiltIn(player)));
        groups.push(("Dial and scenes".into(), Actions::BuiltIn(dial)));
        let handsets = source.map_or_else(HandsetMenu::default, Handsets::menu);
        for (i, role) in HANDSET_ROLES.into_iter().enumerate() {
            if handsets.contains_key(role) {
                groups.push((
                    format!("{} keys", f.pages.layout.handsets.roles[i].label),
                    Actions::Handset(role),
                ));
            }
        }
        Self { groups, handsets }
    }

    pub(super) fn labels(&self) -> impl Iterator<Item = &str> {
        self.groups.iter().map(|(name, _)| name.as_str())
    }

    // Keep the installed order as the source of both the visible list and
    // the selected key. Only a selection needs its own handset button ID.
    pub(super) fn binding(&self, group: usize, slot: usize) -> Option<Button> {
        match &self.groups.get(group)?.1 {
            Actions::BuiltIn(buttons) => buttons.get(slot).cloned(),
            Actions::Handset(role) => Some(Button::Handset {
                role,
                button: self.handsets.get(*role)?.get(slot)?.id.clone(),
            }),
        }
    }

    pub(super) fn show_actions(&self, cfg: &Config, group: usize, list: &mut Choices) {
        let Some((name, actions)) = self.groups.get(group) else {
            return;
        };
        list.title.clone_from(name);
        match actions {
            Actions::BuiltIn(buttons) => {
                for button in buttons {
                    let note = match button {
                        Button::Scene { id, .. } => id.as_str(),
                        _ => "",
                    };
                    list.rows
                        .push(Row::new(self.describe(cfg, button), note, true));
                }
            }
            Actions::Handset(role) => {
                for key in &self.handsets[*role] {
                    list.rows.push(Row::new(&key.label, &key.assignment, true));
                }
            }
        }
    }

    fn choice(&self, role: &str, id: &str) -> Option<&HandsetChoice> {
        self.handsets.get(role)?.iter().find(|k| k.id == id)
    }
    pub(super) fn describe(&self, cfg: &Config, b: &Button) -> String {
        match b {
            Button::Device { command, .. } => match command {
                Equipment::Choose => "Choose compression".into(),
                Equipment::Compression(level) => {
                    format!("Compression {}", level.label())
                }
                Equipment::Lighting(id) => {
                    format!("Lights / {}", cfg.plan.roles.lighting.get(id).unwrap_or(id))
                }
                Equipment::Accessory { target, on } => format!(
                    "{} {}",
                    cfg.switches()
                        .iter()
                        .find(|role| !role.guarded && &role.id == target)
                        .map_or(target.as_str(), |r| r.label.as_str()),
                    if *on { "On" } else { "Off" }
                ),
            },
            Button::Ir { label, .. } => format!("IR preview / {label}"),
            Button::Scene { key, .. } => {
                let label = key
                    .scene_slot()
                    .and_then(|slot| cfg.targets.get(slot + 1))
                    .map_or("Unavailable", |target| target.label.as_str());
                format!("Scene / {label}")
            }
            Button::Handset { role, button } => format!(
                "{role} / {button} - {}",
                self.choice(role, button)
                    .map_or("Unavailable", |c| &c.assignment)
            ),
            Button::Key(Key::FullRemote) => "Remote picker".into(),
            _ => {
                if let Button::Key(key) = b
                    && let Some(slot) = key.handset_slot()
                {
                    return format!("Open remote / {}", HANDSET_ROLES[slot]);
                }
                let text = b.describe();
                if text.is_empty() {
                    "Unavailable".into()
                } else {
                    title(&text)
                }
            }
        }
    }
}
