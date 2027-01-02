//! Durable request for a locally confirmed factory reset. Only the named
//! application profiles and their sealing keys are in scope. Never erase a
//! partition, unrelated SDK records or hardware provisioning.
use super::{Record, Store, account, devices, infrared, wifi};
use crate::prelude::Result;

const RESET: Record = Record::byte("puck", "factory_reset");

pub struct Pending(());

pub fn request(store: &impl Store) -> Result<()> {
    store.replace(RESET, Some(&[1]))
}

/// Call before starting the station or reading any private profile. Both
/// removal callbacks must treat an already absent item as success. Losing
/// power at any point leaves a marker for the next boot.
pub fn resume(
    store: &impl Store,
    mut remove: impl FnMut(Record) -> Result<()>,
    mut forget_key: impl FnMut(&'static str) -> Result<()>,
) -> Result<Option<Pending>> {
    match store.read(RESET)?.as_deref() {
        None => return Ok(None),
        Some([1]) => {}
        _ => return Err("Invalid reset request".into()),
    }
    for entry in [
        wifi::KEY,
        account::RECORD,
        devices::DEVICES,
        infrared::HEAD,
        infrared::SLOTS[0],
        infrared::SLOTS[1],
    ] {
        remove(entry)?;
    }
    for space in [
        wifi::SPACE,
        account::SPACE,
        devices::SECRETS,
        infrared::SPACE,
    ] {
        forget_key(space)?;
    }
    Ok(Some(Pending(())))
}

impl Pending {
    /// The caller has restored the stock wheel. USB handoff always checks
    /// the entry forms again, even if the public volume could not be refreshed.
    pub fn complete(self, store: &impl Store) -> Result<()> {
        store.replace(RESET, None)
    }
}
