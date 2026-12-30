//! Build the shortcut picker only when the editor or guide becomes visible.
//! Selecting a label grants no permission to send a command.
use super::*;
use media_clients::denon::Compression;
use puck_policy::documents::HOME;

pub struct HandsetChoice {
    pub id: String,
    pub label: String,
    pub assignment: String,
}
pub type HandsetMenu = BTreeMap<String, Vec<HandsetChoice>>;

pub trait Handsets {
    fn menu(&self) -> HandsetMenu;
}

pub(super) struct Catalog {
    pub(super) actions: Vec<(String, Vec<Button>)>,
    handsets: HandsetMenu,
}
impl Catalog {
    pub(super) fn new(f: &Face, cfg: &Config, source: Option<&dyn Handsets>) -> Self {
        let mut actions = Vec::new();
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
        actions.push(("Denon".into(), receiver));
        if !ha.is_empty() {
            actions.push(("Home Assistant".into(), ha));
        }
        actions.push(("Player".into(), player));
        actions.push(("Dial and scenes".into(), dial));
        let handsets = source.map_or_else(HandsetMenu::default, Handsets::menu);
        for (i, role) in HANDSET_ROLES.into_iter().enumerate() {
            if let Some(keys) = handsets.get(role) {
                actions.push((
                    format!("{} keys", f.pages.layout.handsets.roles[i].label),
                    keys.iter()
                        .map(|k| Button::Handset {
                            role,
                            button: k.id.clone(),
                        })
                        .collect(),
                ));
            }
        }
        Self { actions, handsets }
    }

    pub(super) fn choice(&self, role: &str, id: &str) -> Option<&HandsetChoice> {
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
