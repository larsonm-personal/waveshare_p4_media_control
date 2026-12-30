//! A verified device proposal belongs to a single pending approval. Its
//! private material stays in zeroizing buffers even if the owner cancels.
use crate::{Endpoint, Secret};
use player_clients::android;

pub enum Pairing {
    Denon {
        host: String,
        model: String,
    },
    Tv {
        host: String,
        pin: String,
        key: Secret<String>,
    },
    Shield(android::Connection),
}

impl Pairing {
    pub fn endpoint(&self) -> Endpoint {
        match self {
            Self::Denon { .. } => Endpoint::Denon,
            Self::Tv { .. } => Endpoint::Tv,
            Self::Shield(_) => Endpoint::Shield,
        }
    }
}
