//! Text, readout coordinates and list defaults, independent of button actions.
use super::{At, DIAMETER, ListGeometry, Rect};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoleCaption {
    pub label: String,
    pub icon: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandsetLayout {
    pub roles: [RoleCaption; 4],
    pub back: String,
    pub missing: String,
}
impl Default for HandsetLayout {
    fn default() -> Self {
        Self {
            roles: [
                ("Denon", "volume"),
                ("LG TV", "image"),
                ("Blu-ray", "video"),
                ("Shield", "play"),
            ]
            .map(|(label, icon)| RoleCaption {
                label: label.into(),
                icon: icon.into(),
            }),
            back: "Back".into(),
            missing: "Not set".into(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewerLayout {
    pub back: String,
    pub title: At,
    pub header_height: i32,
    pub left: Rect,
    pub right: Rect,
    pub feedback: Rect,
    pub track: Rect,
}
impl Default for ViewerLayout {
    fn default() -> Self {
        Self {
            back: "Close".into(),
            title: At(0, -156, 88),
            header_height: 108,
            left: Rect(-96, -156, 100, 48),
            right: Rect(96, -156, 100, 48),
            feedback: Rect(0, 140, 274, 44),
            track: Rect(214, 0, 8, 156),
        }
    }
}
impl ViewerLayout {
    pub fn track_edge(&self) -> i32 {
        self.track.0.abs() - self.track.2 / 2 - 1
    }
    pub fn window_height(&self) -> i32 {
        DIAMETER - self.header_height
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeLayout {
    pub source: At,
    pub volume: At,
    pub muted: String,
    pub progress: At,
    pub percent: At,
    pub time: At,
    pub audio: At,
    pub video: At,
    pub notice: At,
    pub play: String,
    pub pause: String,
}
impl Default for HomeLayout {
    fn default() -> Self {
        Self {
            source: At(0, -104, 148),
            volume: At(0, -56, 180),
            muted: "Muted".into(),
            progress: At(0, 86, 154),
            percent: At(-37, 104, 64),
            time: At(30, 104, 78),
            audio: At(0, 36, 248),
            video: At(0, 59, 224),
            notice: At(0, 59, 222),
            play: "Play".into(),
            pause: "Pause".into(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadoutLayout {
    pub source: At,
    pub volume: At,
    pub muted: String,
    pub progress: At,
    pub percent: At,
    pub time: At,
    pub audio: At,
    pub detail: At,
    pub notice: At,
    pub video: At,
    pub badge: At,
    pub status: String,
}
impl Default for ReadoutLayout {
    fn default() -> Self {
        Self::new("Simulated")
    }
}
impl ReadoutLayout {
    fn new(status: &str) -> Self {
        Self {
            source: At(0, -104, 148),
            volume: At(0, -56, 180),
            muted: "Muted".into(),
            progress: At(0, 86, 154),
            percent: At(-37, 104, 64),
            time: At(30, 104, 78),
            audio: At(0, -5, 248),
            detail: At(0, 23, 240),
            notice: At(0, 56, 225),
            video: At(0, 52, 222),
            badge: At(0, 96, 114),
            status: status.into(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObserverLayout {
    pub readout: ReadoutLayout,
    pub observer: At,
    pub format: At,
    pub header: At,
    pub mode: At,
}
impl Default for ObserverLayout {
    fn default() -> Self {
        Self {
            readout: ReadoutLayout::new("Read only"),
            observer: At(0, -179, 208),
            format: At(0, 164, 230),
            header: At(0, -163, 230),
            mode: At(0, 177, 165),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteLayout {
    pub heading: At,
    pub source: At,
    pub notice: At,
    pub title: String,
}
impl Default for RemoteLayout {
    fn default() -> Self {
        Self {
            heading: At(0, -88, 180),
            source: At(0, -44, 222),
            notice: At(0, 77, 212),
            title: "Bluetooth".into(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepLayout {
    pub source: At,
    pub volume: At,
    pub muted: String,
    pub audio: At,
    pub detail: At,
    pub zone: At,
    pub status: String,
}
impl Default for StepLayout {
    fn default() -> Self {
        Self {
            source: At(0, -104, 148),
            volume: At(0, -56, 180),
            muted: "Muted".into(),
            audio: At(0, 4, 252),
            detail: At(0, 38, 236),
            zone: At(0, 85, 198),
            status: "Main zone".into(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaybackLayout {
    pub observer: At,
    pub source: At,
    pub percent: At,
    pub time: At,
    pub detail: At,
    pub audio: At,
    pub video: At,
    pub badge: At,
    pub status: String,
    pub unavailable: String,
}
impl Default for PlaybackLayout {
    fn default() -> Self {
        Self {
            observer: At(0, -147, 244),
            source: At(0, -91, 300),
            percent: At(0, -36, 250),
            time: At(0, 12, 220),
            detail: At(0, 57, 328),
            audio: At(0, 91, 285),
            video: At(0, 116, 270),
            badge: At(0, 176, 162),
            status: "Read only".into(),
            unavailable: "--".into(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FavoritesLayout {
    pub heading: At,
    pub notice: At,
    pub title: String,
    pub back: String,
}
impl Default for FavoritesLayout {
    fn default() -> Self {
        Self {
            heading: At(0, -58, 210),
            notice: At(0, 62, 208),
            title: "Favorites".into(),
            back: "Back".into(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkLayout {
    pub heading: At,
    pub wifi: At,
    pub signal: At,
    pub checking: At,
    pub ssid: At,
    pub ip: At,
    pub top_rule: At,
    pub off: At,
    pub hint: At,
    pub instructions: At,
    pub webmin: At,
    pub login: At,
    pub bottom_rule: At,
    pub build: At,
    pub title: String,
    pub wireless: String,
    pub waiting: String,
    pub disconnected: String,
    pub address: String,
    pub no_address: String,
    pub disabled: String,
    pub open: String,
    pub sign_in: String,
    pub back: String,
}
impl Default for NetworkLayout {
    fn default() -> Self {
        Self {
            heading: At(0, -172, 248),
            wifi: At(-19, -126, 52),
            signal: At(25, -126, 26),
            checking: At(0, -80, 380),
            ssid: At(0, -97, 380),
            ip: At(0, -62, 374),
            top_rule: At(0, -34, 328),
            off: At(0, 0, 360),
            hint: At(0, 34, 400),
            instructions: At(0, -6, 386),
            webmin: At(0, 26, 410),
            login: At(0, 56, 384),
            bottom_rule: At(0, 85, 294),
            build: At(0, 114, 346),
            title: "Network info".into(),
            wireless: "Wi-Fi".into(),
            waiting: "Checking connection...".into(),
            disconnected: "Disconnected".into(),
            address: "IP".into(),
            no_address: "No IP address".into(),
            disabled: "Webmin is off".into(),
            open: "Open Webmin on this Wi-Fi".into(),
            sign_in: "Tap puck to show password".into(),
            back: "Back".into(),
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListLayout {
    pub geometry: ListGeometry,
    pub title: String,
    pub exit_label: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsLayout {
    pub screen: String,
    pub sleep: String,
    pub playback: String,
    pub volume: String,
    pub audio: String,
    pub video: String,
    pub pairing: String,
    pub network: String,
    pub shortcuts: String,
    pub switches: String,
    pub ir: String,
    pub browse: String,
    pub save: String,
    pub restore: String,
    pub list: ListLayout,
    pub screen_seconds: Vec<i32>,
    pub sleep_minutes: Vec<i32>,
}
impl Default for SettingsLayout {
    fn default() -> Self {
        Self {
            screen: "Screen off".into(),
            sleep: "Deep sleep".into(),
            playback: "Playback time".into(),
            volume: "Volume ring".into(),
            audio: "Audio format".into(),
            video: "Video format".into(),
            pairing: "Pair equipment".into(),
            network: "Network info".into(),
            shortcuts: "Shortcuts".into(),
            switches: "Switches".into(),
            ir: "IR remotes".into(),
            browse: "Browse".into(),
            save: "Save display".into(),
            restore: "Restore defaults".into(),
            list: ListLayout {
                title: "Settings".into(),
                ..Default::default()
            },
            screen_seconds: vec![15, 30, 60, 120, 300],
            sleep_minutes: vec![15, 30, 60, 120, 240, 480],
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageContent {
    pub home: HomeLayout,
    pub favorites: FavoritesLayout,
    pub handsets: HandsetLayout,
    pub handset: ViewerLayout,
    pub playback: PlaybackLayout,
    pub receiver: ReadoutLayout,
    pub observer: ObserverLayout,
    pub remote: RemoteLayout,
    pub step: StepLayout,
    pub settings: SettingsLayout,
    pub network: NetworkLayout,
    pub menus: [ListLayout; 6],
}
