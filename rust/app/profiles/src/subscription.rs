//! The room selects a snapshot once, after checking the address against
//! its current lease. Only the driver opening a session asks for a key.
use crate::{Endpoint, Secret, Store, account::Account, devices, prelude::*};
use player_clients::{Identity, Peer, android};
use std::sync::Arc;

pub struct Receiver {
    pub host: String,
    pub model: String,
}

pub struct Pinned {
    peer: Peer,
    sealed: String,
}

impl Pinned {
    fn read(host: &str, record: &Json) -> Option<Self> {
        let pin = record["pin"].as_str().filter(|s| !s.is_empty())?;
        let key = record["key"].as_str().filter(|s| !s.is_empty())?;
        Some(Self {
            peer: Peer::pinned(host, pin),
            sealed: key.into(),
        })
    }

    fn unlock(&self, store: &impl Store, target: Endpoint) -> Option<Secret<String>> {
        devices::open_key(
            store,
            target.key(),
            &self.peer.host,
            &self.peer.fingerprint,
            &self.sealed,
        )
        .ok()
        .filter(|key| !key.is_empty())
    }
}

pub struct Android {
    pinned: Pinned,
    certificate: String,
}

/// Replacing a subscription retires the old worker's queue. A clone
/// shares immutable data and never copies a decrypted key.
#[derive(Clone, Default)]
pub enum Subscription {
    #[default]
    Offline,
    Denon(Arc<Receiver>),
    Tv(Arc<Pinned>),
    Shield(Arc<Android>),
    Assistant(Arc<Account>),
    Cast(Arc<str>),
    Heos {
        host: Arc<str>,
        until: u64,
    },
}

impl Subscription {
    pub(crate) fn saved(
        target: Endpoint,
        record: &Json,
        local: impl FnOnce(&str) -> bool,
    ) -> Option<Self> {
        let host = record["host"].as_str().filter(|s| !s.is_empty())?;
        if !local(host) {
            return None;
        }
        match target {
            Endpoint::Denon => Some(Self::Denon(Arc::new(Receiver {
                host: host.into(),
                model: record["model"].string(),
            }))),
            Endpoint::Tv => Some(Self::Tv(Arc::new(Pinned::read(host, record)?))),
            Endpoint::Shield => {
                let certificate = record["certificate"].as_str().filter(|s| !s.is_empty())?;
                Some(Self::Shield(Arc::new(Android {
                    pinned: Pinned::read(host, record)?,
                    certificate: certificate.into(),
                })))
            }
            Endpoint::Assistant | Endpoint::Cast | Endpoint::Discovery => None,
        }
    }

    pub fn address(&self) -> &str {
        match self {
            Self::Offline => "",
            Self::Denon(profile) => &profile.host,
            Self::Tv(tv) => &tv.peer.host,
            Self::Shield(android) => &android.pinned.peer.host,
            Self::Assistant(account) => &account.origin,
            Self::Cast(host) | Self::Heos { host, .. } => host,
        }
    }

    pub fn television(&self, store: &impl Store) -> Option<(Peer, Secret<String>)> {
        let Self::Tv(tv) = self else { return None };
        let key = tv.unlock(store, Endpoint::Tv)?;
        Some((tv.peer.clone(), key))
    }

    pub fn shield(&self, store: &impl Store) -> Option<android::Connection> {
        let Self::Shield(android) = self else {
            return None;
        };
        let key = android.pinned.unlock(store, Endpoint::Shield)?;
        Some(android::Connection {
            peer: android.pinned.peer.clone(),
            identity: Identity {
                certificate: android.certificate.clone(),
                key,
            },
        })
    }
}
