//! Exercise the real reset paths without opening a socket. The record
//! store supplies opaque handles and validates which peer asks for them.
use super::*;
use puck_profiles::{Endpoint, Record, devices::Devices};
use std::cell::Cell;

#[derive(Default)]
struct Saved {
    opens: Cell<u32>,
    unavailable: Cell<bool>,
}

impl Store for Saved {
    fn read(&self, record: Record) -> Result<Option<Vec<u8>>, String> {
        assert_eq!(record.name, "devices");
        Ok(Some(
            br#"{
          "tv":     {"host":"192.0.2.1","pin":"a","key":"first"},
          "shield": {"host":"192.0.2.2","pin":"b","key":"second","certificate":"client"}
        }"#
            .to_vec(),
        ))
    }
    fn replace(&self, _: Record, _: Option<&[u8]>) -> Result<(), String> {
        panic!("Reset must not rewrite a pairing")
    }
    fn seal(&self, _: &str, _: &str, _: &str) -> Result<String, String> {
        panic!("Reset must not create new keys")
    }
    fn open(
        &self,
        space: &str,
        context: &str,
        sealed: &str,
        _: usize,
    ) -> Result<Secret<String>, String> {
        self.opens.set(self.opens.get() + 1);
        assert_eq!(space, "room_secrets");
        if self.unavailable.get() {
            return Err("No record".into());
        }
        match (context, sealed) {
            ("tv/192.0.2.1/a", "first") => Ok(Secret::new("tv-key".into())),
            ("shield/192.0.2.2/b", "second") => Ok(Secret::new("android-key".into())),
            _ => panic!("Wrong credential owner"),
        }
    }
}

#[test]
fn reset_drops_old_keys_and_only_opens_the_selected_profile() {
    let saved = Saved::default();
    let records = Devices::open(&saved).unwrap();
    let tv = records.subscription(Endpoint::Tv, |_| true);
    let player = records.subscription(Endpoint::Shield, |_| true);
    assert_eq!(saved.opens.get(), 0);
    let mut screen = Television::new(saved);
    let mut shield = Shield::new(Saved::default());
    screen.reset(&tv);
    shield.reset(&player);
    assert_eq!(*screen.key, "tv-key");
    assert_eq!(*shield.connection.identity.key, "android-key");
    screen.reset(&player);
    shield.reset(&tv);
    assert_eq!(screen.store.opens.get(), 1);
    assert_eq!(shield.store.opens.get(), 1);
    assert!(screen.key.is_empty() && screen.peer.host.is_empty());
    assert!(shield.connection.identity.key.is_empty());
    assert!(shield.connection.peer.host.is_empty());

    screen.reset(&tv);
    shield.reset(&player);
    screen.store.unavailable.set(true);
    screen.reset(&tv);
    shield.reset(&Subscription::Offline);
    assert!(screen.key.is_empty() && screen.peer.host.is_empty());
    assert!(shield.connection.identity.key.is_empty());
    assert_eq!(shield.period(), 0);
    assert_eq!(screen.period(), 0);
}
