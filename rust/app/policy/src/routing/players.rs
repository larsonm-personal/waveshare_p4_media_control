//! Group presets once when installing a room. The panel, worker and simulator
//! use the same receiver and TV ownership rules for control and playback.
use puck_dial::model::{Key, Scene};

#[derive(Clone, Copy, Default)]
pub struct Entry<'a> {
    pub input: &'a str,
    pub port: &'a str,
    pub player: Scene,
}

#[derive(Clone, Copy, Default)]
pub struct Reading<'a> {
    pub input: &'a str,
    pub port: &'a str,
    pub selected: Option<Entry<'a>>,
    pub changing: bool,
    pub tv_off: bool,
    pub app: bool,
    pub expired: bool,
    pub awake: bool,
    pub foreground: bool,
    pub disc: u32,
    pub roku: u32,
}

pub const ARROWS: u32 = Key::NAVIGATION_MASK;
pub const ALL: u32 = Key::PLAYER_MASK;
pub const PLAYBACK: u32 = ALL ^ ARROWS;

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Route {
    pub active: Scene,
    pub unique: Option<usize>,
    pub check_tv: bool,
    pub mismatch: bool,
    pub commands: u32,
    pub cast: bool,
}

#[derive(Clone, Debug)]
struct Source {
    input: String,
    ports: Vec<String>,
    player: Scene,
    unique: Option<usize>,
}

#[derive(Default, Clone, Debug)]
pub struct Routes {
    sources: Vec<Source>,
}
impl Routes {
    /// Inputs are canonical receiver names. Preserve the original target
    /// indices, including the position of the empty shutdown entry.
    pub fn new<'a>(entries: impl IntoIterator<Item = Entry<'a>>) -> Self {
        let mut sources: Vec<Source> = Vec::new();
        for (index, entry) in entries.into_iter().enumerate() {
            if entry.input.is_empty() {
                continue;
            }
            if let Some(source) = sources.iter_mut().find(|s| s.input == entry.input) {
                source.unique = None;
                if source.player != entry.player {
                    source.player = Scene::Off;
                }
                if !entry.port.is_empty() && !source.ports.iter().any(|p| p == entry.port) {
                    source.ports.push(entry.port.to_owned());
                }
            } else {
                let mut ports = Vec::new();
                if !entry.port.is_empty() {
                    ports.push(entry.port.to_owned());
                }
                sources.push(Source {
                    input: entry.input.to_owned(),
                    ports,
                    player: entry.player,
                    unique: Some(index),
                });
            }
        }
        Self { sources }
    }

    fn find(&self, input: &str) -> Option<&Source> {
        self.sources.iter().find(|s| s.input == input)
    }
    pub fn lookup(&self, input: &str) -> Scene {
        self.find(input).map_or(Scene::Off, |s| s.player)
    }
    pub fn unique(&self, input: &str) -> Option<usize> {
        self.find(input)?.unique
    }
    pub fn next(&self, input: &str) -> &str {
        let index = self
            .sources
            .iter()
            .position(|s| s.input == input)
            .map_or(0, |i| i + 1);
        self.sources
            .get(index)
            .or_else(|| self.sources.first())
            .map_or("", |s| &s.input)
    }
    pub fn resolve(&self, r: Reading<'_>) -> Route {
        let source = self.find(r.input);
        let port = check_port(source, &r);
        if port == Some(false) {
            return Route {
                check_tv: true,
                mismatch: true,
                ..Route::default()
            };
        }
        let active = source.map_or(Scene::Off, |s| s.player);
        let commands = if r.changing || r.tv_off {
            0
        } else {
            match active {
                Scene::Shield if r.awake => ARROWS | if r.foreground { PLAYBACK } else { 0 },
                Scene::Disc => r.disc,
                Scene::Roku => r.roku,
                _ => 0,
            }
        };
        Route {
            active,
            check_tv: port.is_some(),
            mismatch: false,
            unique: source.and_then(|s| s.unique),
            commands,
            cast: active == Scene::Shield && commands & PLAYBACK != 0 && !r.app && !r.expired,
        }
    }
}

/// None means the receiver alone determines the route. An explicitly
/// selected scene can own a port even when several scenes share an input.
fn check_port(source: Option<&Source>, r: &Reading<'_>) -> Option<bool> {
    if let Some(chosen) = r.selected {
        let same = chosen.input == r.input;
        if !chosen.port.is_empty() {
            return Some((chosen.input.is_empty() || same) && chosen.port == r.port);
        }
        if same {
            return None;
        }
    }
    let source = source?;
    if source.ports.is_empty() {
        return None;
    }
    Some(source.ports.iter().any(|port| port == r.port))
}
