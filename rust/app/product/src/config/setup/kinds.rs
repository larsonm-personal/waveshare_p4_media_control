//! The build script and the runtime apply the same fixed action policy.
use puck_policy::documents::setup::Guard;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Id {
    Menu,
    SigningIn,
    Login,
    Certificate,
    Sharing,
    Transfer,
    Failed,
    Review,
    Details,
    Settings,
    Wifi,
    Forget,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Lan,
    Usb,
    Drive,
    Back,
    Cancel,
    Details,
    Approve,
    Room,
    Share,
    Control,
}
impl Action {
    pub fn key(self) -> &'static str {
        match self {
            Self::Lan => "lan",
            Self::Usb => "usb",
            Self::Drive => "drive",
            Self::Room => "room",
            Self::Cancel => "cancel",
            Self::Details => "details",
            Self::Control => "control",
            Self::Share => "share",
            Self::Back => "back",
            Self::Approve => "approve",
        }
    }
}

impl Id {
    pub fn guard(self, action: Action) -> Guard {
        match (self, action) {
            (Self::Details, Action::Details) => Guard::Back,
            (Self::Review, Action::Approve) => Guard::Install,
            _ => Guard::Normal,
        }
    }
}
