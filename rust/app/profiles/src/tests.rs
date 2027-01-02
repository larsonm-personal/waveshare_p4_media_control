mod infrared_library;
#[cfg(feature = "hid")]
mod input;
#[cfg(feature = "hid")]
mod output;

use super::*;
use account::{Access, Enrollment, Proposal};
use assistant_client::{Choice, Choices};
use puck_config::roles::{Roles, Switch};
use std::cell::{Cell, RefCell};

// An in-memory record store with opaque handles for tests. No real keys,
// network access, flash or device identifiers.
#[derive(Default)]
struct Memory {
    records: RefCell<BTreeMap<&'static str, Vec<u8>>>,
    values: RefCell<Vec<(String, String, String)>>,
    queries: Cell<usize>,
    unavailable: Cell<bool>,
    reject_write: Cell<bool>,
    fail_key: Cell<Option<&'static str>>,
    lost_reply: Cell<Option<&'static str>>,
    network: RefCell<Option<puck_policy::network::Station>>,
}
impl Store for Memory {
    fn read(&self, key: Record) -> Result<Option<Vec<u8>>> {
        Ok(self.records.borrow().get(key.name).cloned())
    }
    fn replace(&self, key: Record, bytes: Option<&[u8]>) -> Result<()> {
        if self.reject_write.get() || self.fail_key.get() == Some(key.name) {
            return Err("Test storage unavailable".into());
        }
        if let Some(v) = bytes {
            self.records.borrow_mut().insert(key.name, v.to_vec());
        } else {
            self.records.borrow_mut().remove(key.name);
        }
        if self.lost_reply.get() == Some(key.name) {
            return Err("Lost write acknowledgement".into());
        }
        Ok(())
    }
    fn seal(&self, space: &str, context: &str, secret: &str) -> Result<String> {
        let mut values = self.values.borrow_mut();
        let id = values.len();
        values.push((space.into(), context.into(), secret.into()));
        Ok(format!("sealed:{id}"))
    }
    fn open(
        &self,
        space: &str,
        context: &str,
        record: &str,
        limit: usize,
    ) -> Result<Secret<String>> {
        let id = record
            .strip_prefix("sealed:")
            .and_then(|s| s.parse::<usize>().ok())
            .ok_or("bad")?;
        let values = self.values.borrow();
        let (group, owner, value) = values.get(id).ok_or("unknown")?;
        if space != group || context != owner || value.len() > limit {
            return Err("wrong owner".into());
        }
        Ok(Secret::new(value.clone()))
    }
}
impl Access for Memory {
    fn station(&self) -> Option<puck_policy::network::Station> {
        use puck_policy::network::Station;
        Some(self.network.borrow().clone().unwrap_or_else(|| Station {
            interface: "sta".into(),
            ssid: "home".into(),
            address: [192, 0, 2, 6],
            mask: [255, 255, 255, 0],
        }))
    }
    fn lookup(&self, _origin: &str, token: &str, _: Choices) -> Result<Vec<Choice>> {
        self.queries.set(self.queries.get() + 1);
        if token != "fake.token" {
            return Err("Authorization refused".into());
        }
        Ok(vec![
            Choice {
                id: "scene.movie".into(),
                name: "Film".into(),
                state: "off".into(),
            },
            Choice {
                id: "switch.room".into(),
                name: "Room".into(),
                state: if self.unavailable.get() {
                    "unavailable"
                } else {
                    "off"
                }
                .into(),
            },
        ])
    }
}

#[test]
fn network_time_is_optional_reviewed_and_bound_to_the_saved_network() {
    let db = Memory::default();
    let inspect = |host: &str| {
        let input = json!({"version":1,"wifi":{
            "ssid":"test","password":"sample-only","time_server":host
        }})
        .to_string();
        wifi::Settings::inspect(&db, input.as_bytes())
    };
    for bad in [
        "0.0.0.0",
        "127.0.0.1",
        "224.0.0.2",
        "255.255.255.255",
        "name",
        "192.0.2.3:123",
    ] {
        assert!(inspect(bad).is_err());
    }
    assert!(inspect("").unwrap().unwrap().time_server.is_none());
    let input = inspect("192.0.2.8").unwrap().unwrap();
    input.save(&db).unwrap();
    let saved = wifi::Settings::load(&db).unwrap().unwrap();
    assert_eq!(saved.time_server.unwrap().octets(), [192, 0, 2, 8]);
    let record = String::from_utf8(db.read(wifi::KEY).unwrap().unwrap()).unwrap();
    let changed = record.replace("192.0.2.8", "192.0.2.9");
    assert!(wifi::Settings::inspect(&db, changed.as_bytes()).is_err());
}

#[test]
fn wifi_saves_only_device_bound_passwords() {
    let db = Memory::default();
    let parse = |v: &str| wifi::Settings::inspect(&db, v.as_bytes());
    assert!(parse(wifi::FORM).unwrap().is_none());
    for bad in [
        r#"{"version":1,"wifi":{"ssid":"x","password":"short"}}"#,
        r#"{"version":1,"wifi":{"ssid":"x","password":"12345678","password":"12345678"}}"#,
        r#"{"version":1,"wifi":{"ssid":"x\u0000","password":"12345678"}}"#,
        r#"{"version":1,"wifi":{"ssid":"x","password":"12345678"}}{}"#,
    ] {
        assert!(parse(bad).is_err());
    }
    let value = parse(r#"{"version":1,"wifi":{"ssid":"x","password":"plain:sample-user"}}"#)
        .unwrap()
        .unwrap();
    assert!(!value.encrypted);
    value.save(&db).unwrap();
    let bytes = db.read(wifi::KEY).unwrap().unwrap();
    let saved = String::from_utf8(bytes).unwrap();
    assert!(!saved.contains("sample-user"));
    let loaded = wifi::Settings::load(&db).unwrap().unwrap();
    assert!(loaded.encrypted && loaded.network == "x" && *loaded.password == "sample-user");
    assert!(parse(&saved.replace("\"x\"", "\"y\"")).is_err());
}

fn roles() -> Roles {
    Roles {
        switches: vec![Switch {
            id: "out".into(),
            label: "Outlet".into(),
            guarded: true,
        }],
        ..Default::default()
    }
}

#[test]
fn stage_without_credentials_and_never_reuse_at_a_new_origin() {
    let db = Memory::default();
    let roles = roles();
    let mut e = Enrollment::default();
    let mut request = r#"{"origin":"https://test/","token":"fake.token"}"#.to_owned();
    let data = e.check(&db, &mut request).unwrap();
    assert!(request.is_empty());
    assert_eq!(data["switches"][0]["state"], "off");
    let doc = json!({"switches":{"out":{"entity_id":"switch.room"}}});
    let proposal = e.stage(&db, &roles, doc.clone()).unwrap();
    let Proposal::Assign(assignment) = &proposal else {
        panic!("required an assignment")
    };
    assert_eq!(assignment.origin(), "https://test");
    assert_eq!(
        assignment.links().collect::<Vec<_>>(),
        [("out", "switch.room")]
    );
    assert!(db.values.borrow().is_empty());
    assert!(account::Account::load(&db, &roles).unwrap().is_none());
    e.apply(&db, proposal).unwrap();
    e.discard();
    let saved = account::Account::load(&db, &roles).unwrap().unwrap();
    assert!(saved.linked("switch.room") && !saved.linked("light.other"));
    assert_eq!(saved.switch("out").unwrap().0, 0);
    let mut moved = roles.clone();
    moved.switches.insert(
        0,
        Switch {
            id: "other".into(),
            label: "New outlet".into(),
            guarded: true,
        },
    );
    let updated = account::Account::load(&db, &moved).unwrap().unwrap();
    assert!(updated.switches[0].is_none());
    assert!(updated.bound_at(1, "out"));
    assert!(!updated.bound_at(0, "out"));
    assert!(!updated.bound_at(1, "other"));
    assert!(!updated.bound_at(2, "out"));
    use puck_policy::assistant::Binding;
    assert_eq!(
        saved.binding("out", &roles.switches),
        Some((0, Binding::Switch))
    );
    assert_eq!(saved.binding("out", &moved.switches), None);
    assert_eq!(updated.binding("out", &roles.switches), None);
    assert_eq!(
        updated.binding("out", &moved.switches),
        Some((1, Binding::Switch))
    );
    assert!(updated.switch("other").is_none());
    let (slot, assigned) = updated.switch("out").unwrap();
    assert_eq!(slot, 1);
    assert_eq!(assigned.entity, "switch.room");
    assert_eq!(saved.switch("out").unwrap().0, 0);
    assert!(e.connect(&db, "https://other", "", false).is_err());
    assert!(
        e.connect(&db, "http://192.0.2.6", "fake.token", true)
            .is_err()
    );
    assert_eq!(db.queries.get(), 1);
    let live = account::render(&db, &roles, false).unwrap();
    assert!(!live.contains("sealed") && !live.contains("fake.token"));
    assert!(e.stage_files(&db, &roles, &live, b"").unwrap().is_none());
    db.unavailable.set(true);
    e.connect(&db, "https://test", "", false).unwrap();
    let pending = e.stage(&db, &roles, doc.clone()).unwrap();
    e.connect(&db, "https://another", "fake.token", false)
        .unwrap();
    assert!(e.apply(&db, pending).is_err());
    let unchanged = account::Account::load(&db, &roles).unwrap().unwrap();
    assert_eq!(unchanged.origin, "https://test");
    assert!(e.stage(&db, &roles, doc).is_err());
    let forget = e.stage(&db, &roles, json!({"disconnect":true})).unwrap();
    assert!(account::Account::load(&db, &roles).unwrap().is_some());
    e.apply(&db, forget).unwrap();
    assert!(e.stage(&db, &roles, json!({"switches":{}})).is_err());
    assert!(e.refresh(&db, "https://another").is_err());
    assert!(account::Account::load(&db, &roles).unwrap().is_none());
}

#[test]
fn usb_and_editor_reject_unknown_roles() {
    let db = Memory::default();
    let mut e = Enrollment::default();
    let mut input = json!({"origin":"http://192.0.2.8","allow_http":true,"switches":{"bad":{"entity_id":"switch.room"}}});
    let token = br#"{"version":1,"token":"plain:fake.token"}"#;
    assert!(
        e.stage_files(&db, &roles(), &input.to_string(), token)
            .is_err()
    );
    input["switches"] = json!({"out":{"entity_id":"switch.room"}});
    let staged = e
        .stage_files(&db, &roles(), &input.to_string(), token)
        .unwrap()
        .unwrap();
    let Proposal::Assign(assignment) = &staged else {
        panic!("required an assignment")
    };
    assert_eq!(assignment.origin(), input["origin"]);
    assert_eq!(
        assignment.links().collect::<Vec<_>>(),
        [("out", "switch.room")]
    );
    e.apply(&db, staged).unwrap();
    assert_eq!(account::configuration(&db, &roles(), false).unwrap(), input);
    assert!(
        e.stage(
            &db,
            &roles(),
            json!({"switches":{"bad":{"entity_id":"switch.room"}}})
        )
        .is_err()
    );
    assert!(puck_config::local(r#"{"id":1,"\u0069d":2}"#, true).is_err());
}

#[test]
fn a_verified_server_keeps_its_roles_on_the_proposal_until_confirmation() {
    let db = Memory::default();
    let mut e = Enrollment::default();
    let mut public = roles();
    public.lighting.insert("film".into(), "Start movie".into());
    let doc = json!({"switches":{"out":{"entity_id":"switch.room"}},
                          "lighting_scenes":{"film":{"entity_id":"scene.movie"}}});
    let origin = "https://test";
    e.connect(&db, origin, "fake.token", false).unwrap();
    assert!(e.refresh(&db, "https://elsewhere").is_err());
    assert_eq!(db.queries.get(), 1);
    let staged = e.stage(&db, &public, doc.clone()).unwrap();
    let Proposal::Assign(ref selected) = staged else {
        panic!("expected a save")
    };
    assert_eq!(
        selected.links().collect::<Vec<_>>(),
        [("out", "switch.room"), ("film", "scene.movie")]
    );
    assert!(db.read(account::RECORD).unwrap().is_none());
    e.apply(&db, staged).unwrap();
    let raw = db.read(account::RECORD).unwrap().unwrap();
    let mut saved = Json::parse(&raw).unwrap();
    assert_eq!(saved["sealed"], "sealed:0");
    assert_eq!(saved["origin"], origin);
    let fields = saved.as_object_mut().unwrap();
    fields.remove("sealed");
    fields.remove("origin");
    assert_eq!(saved, doc);

    // An invalid new check must retire the previously verified token.
    assert!(e.connect(&db, origin, "wrong", false).is_err());
    assert!(e.stage(&db, &public, doc).is_err());
    assert_eq!(db.read(account::RECORD).unwrap().unwrap(), raw);
}

#[test]
fn pairing_keys_are_bound_to_their_device_and_lease_changes_preserve_login() {
    let store = Memory::default();
    let mut devices = devices::Devices::open(&store).unwrap();
    devices
        .save_peer(
            &store,
            crate::Pairing::Tv {
                host: "192.0.2.4".into(),
                pin: "test".into(),
                key: Secret::new("private".into()),
            },
        )
        .unwrap();
    devices.generate_login(&store, "Room", &[1; 20]).unwrap();
    let password = devices.password(&store).unwrap();
    devices.allow_network(&store, "Second").unwrap();
    let mut loaded = devices::Devices::open(&store).unwrap();
    assert_eq!(loaded.password(&store).unwrap(), password);
    assert!(loaded.has_login());
    assert_eq!(loaded.network(), "Second");
    let local = |host: &str| host == "192.0.2.4";
    assert!(matches!(
        loaded.subscription(Endpoint::Tv, |_| false),
        Subscription::Offline
    ));
    let profile = loaded.subscription(Endpoint::Tv, local);
    assert_eq!(profile.address(), loaded.address(Endpoint::Tv));
    assert!(profile.shield(&store).is_none());
    let (peer, key) = profile.television(&store).unwrap();
    assert_eq!((&*peer.host, &*peer.fingerprint), ("192.0.2.4", "test"));
    assert!(!peer.enroll);
    assert_eq!(*key, "private");
    let mut tv = loaded.get("tv");
    assert_ne!(tv["key"], "private");
    assert_eq!(*devices::secret(&store, "tv", &tv).unwrap(), "private");
    assert!(devices::secret(&store, "shield", &tv).is_err());
    tv.set("host", "192.0.2.5");
    assert!(devices::secret(&store, "tv", &tv).is_err());
    assert!(
        loaded
            .save_views(&store, json!({ "oversize": "x".repeat(16384) }))
            .is_err()
    );
    assert_eq!(loaded.get("tv")["host"], "192.0.2.4");
    loaded.forget(&store, Endpoint::Tv).unwrap();
    assert!(!devices::Devices::open(&store).unwrap().paired(Endpoint::Tv));
}

#[test]
fn shield_keys_and_receiver_limits_stay_with_the_verified_peer() {
    use crate::{Endpoint, Pairing};
    use player_clients::{Identity, Peer, android};

    let db = Memory::default();
    let mut devices = devices::Devices::open(&db).unwrap();
    let receiver = |host: &str, model: &str| Pairing::Denon {
        host: host.into(),
        model: model.into(),
    };
    let existing = receiver("192.0.2.6", "AVR");
    assert_eq!(existing.endpoint(), Endpoint::Denon);
    assert!(!devices.receiver_changed(&existing));
    devices.save_peer(&db, existing).unwrap();
    assert!(!devices.receiver_changed(&receiver("192.0.2.6", "AVR")));
    assert!(devices.receiver_changed(&receiver("192.0.2.7", "AVR")));
    assert!(devices.receiver_changed(&receiver("192.0.2.6", "AVR2")));
    assert_eq!(
        devices.get("denon"),
        json!({ "host": "192.0.2.6", "model": "AVR" })
    );

    let shield = |key: &str| {
        Pairing::Shield(android::Connection {
            peer: Peer::pinned("192.0.2.5", "pin"),
            identity: Identity {
                certificate: "client".into(),
                key: Secret::new(key.into()),
            },
        })
    };
    let pairing = shield("private material");
    assert_eq!(pairing.endpoint(), Endpoint::Shield);
    assert!(!devices.receiver_changed(&pairing));
    devices.save_peer(&db, pairing).unwrap();
    assert!(devices.save_peer(&db, shield("")).is_err());
    let saved = devices::Devices::open(&db).unwrap();
    let profile = saved.subscription(Endpoint::Shield, |_| true);
    assert!(profile.television(&db).is_none());
    let connection = profile.shield(&db).unwrap();
    assert_eq!(connection.peer.host, "192.0.2.5");
    assert_eq!(connection.peer.fingerprint, "pin");
    assert_eq!(connection.identity.certificate, "client");
    assert_eq!(*connection.identity.key, "private material");
    assert_eq!(saved.receiver(), Some(("192.0.2.6", "AVR")));
    let mut record = saved.get("shield");
    assert_eq!(record["key"], "sealed:0");
    assert_eq!(record["certificate"], "client");
    assert_eq!(
        *devices::secret(&db, "shield", &record).unwrap(),
        "private material"
    );
    assert!(!saved.get("shield").to_string().contains("private material"));
    record["pin"] = "other".into();
    assert!(devices::secret(&db, "shield", &record).is_err());
}

#[test]
fn incomplete_records_cannot_start_a_peer() {
    let mut record = json!({
        "host": "192.0.2.8", "pin":"fingerprint", "key":"sealed", "certificate":"client"
    });
    for target in [Endpoint::Tv, Endpoint::Shield] {
        for key in ["host", "pin", "key"] {
            for value in [Json::Null, json!(""), json!(15)] {
                let mut bad = record.clone();
                bad[key] = value;
                assert!(Subscription::saved(target, &bad, |_| true).is_none());
            }
        }
    }
    record["certificate"] = Json::Null;
    assert!(Subscription::saved(Endpoint::Shield, &record, |_| true).is_none());
    assert!(Subscription::saved(Endpoint::Tv, &record, |_| true).is_some());
    for target in [Endpoint::Assistant, Endpoint::Cast, Endpoint::Discovery] {
        assert!(Subscription::saved(target, &record, |_| true).is_none());
    }
}

#[test]
fn plain_tokens_require_the_original_ssid_and_subnet_on_every_use() {
    let db = Memory::default();
    let mut e = Enrollment::default();
    let roles = roles();
    let origin = "http://192.0.2.8";
    let links = json!({"switches":{"out":{"entity_id":"switch.room"}}});
    e.connect(&db, origin, "fake.token", true).unwrap();
    let first = e.stage(&db, &roles, links.clone()).unwrap();
    e.apply(&db, first).unwrap();
    let account = account::Account::load(&db, &roles).unwrap().unwrap();
    let mut station = db.station().unwrap();
    station.address[3] = 42;
    *db.network.borrow_mut() = Some(station.clone());
    assert!(account.unlock(&db).is_ok());
    e.refresh(&db, origin).unwrap();
    let approval = e.stage(&db, &roles, links).unwrap();
    let saved = db.read(account::RECORD).unwrap();
    let count = db.queries.get();
    station.ssid = "elsewhere".into();
    *db.network.borrow_mut() = Some(station.clone());
    assert!(account.unlock(&db).is_err());
    assert!(e.refresh(&db, origin).is_err());
    assert!(e.apply(&db, approval).is_err());
    assert!(e.connect(&db, origin, "", true).is_err());
    assert!(e.connect(&db, origin, "sealed:0", true).is_err());
    assert_eq!(saved, db.read(account::RECORD).unwrap());
    station.ssid = "home".into();
    // Both hosts remain local, but the prefix changed.
    station.mask[3] = 128;
    *db.network.borrow_mut() = Some(station.clone());
    assert!(e.connect(&db, origin, "", true).is_err());
    assert!(account.unlock(&db).is_err());
    station.mask[3] = 0;
    station.address[2] = 4;
    *db.network.borrow_mut() = Some(station);
    assert!(e.connect(&db, origin, "fake.token", true).is_err());
    assert_eq!(count, db.queries.get());
    *db.network.borrow_mut() = None;
    e.connect(&db, origin, "", true).unwrap();
    assert_eq!(count + 1, db.queries.get());
    assert!(account.unlock(&db).is_ok());
    let exported = account::render(&db, &roles, false).unwrap();
    assert!(!exported.contains("fake.token") && !exported.contains("elsewhere"));
}

#[test]
fn interrupted_reset_clears_only_the_owned_profiles_before_completion() {
    let unrelated = Record::byte("other", "private");
    for fault in 0..=10 {
        let store = Memory::default();
        let mut original = devices::Devices::open(&store).unwrap();
        original.generate_login(&store, "home", &[1; 20]).unwrap();
        for entry in [
            account::RECORD,
            wifi::KEY,
            unrelated,
            infrared::HEAD,
            infrared::SLOTS[0],
            infrared::SLOTS[1],
        ] {
            store.replace(entry, Some(&[1])).unwrap();
        }
        let remove = |key| store.replace(key, None);
        assert!(
            reset::resume(&store, remove, |_| panic!())
                .unwrap()
                .is_none()
        );
        reset::request(&store).unwrap();
        let count = Cell::new(0);
        let step = || {
            let n = count.get();
            count.set(n + 1);
            if n == fault {
                Err("power cut".into())
            } else {
                Ok(())
            }
        };
        let first = reset::resume(
            &store,
            |entry| {
                step()?;
                remove(entry)
            },
            |_| step(),
        );
        assert_eq!(first.is_err(), fault < 10);
        let mut retired = Vec::new();
        let pending = reset::resume(&store, remove, |space| {
            retired.push(space);
            Ok(())
        })
        .unwrap()
        .unwrap();
        assert_eq!(retired, ["wifi_key", "ha_key", "room_secrets", "ir_key"]);
        assert!(store.read(wifi::KEY).unwrap().is_none());
        assert!(store.read(account::RECORD).unwrap().is_none());
        assert!(!devices::Devices::open(&store).unwrap().has_login());
        pending.complete(&store).unwrap();
        assert!(
            reset::resume(&store, remove, |_| panic!())
                .unwrap()
                .is_none()
        );
        for key in [infrared::HEAD, infrared::SLOTS[0], infrared::SLOTS[1]] {
            assert!(store.read(key).unwrap().is_none());
        }
        assert_eq!(store.read(unrelated).unwrap(), Some(vec![1]));
    }
}

#[test]
fn a_new_password_preserves_the_network_and_equipment() {
    let store = Memory::default();
    let mut devices = devices::Devices::open(&store).unwrap();
    devices.generate_login(&store, "home", &[1; 20]).unwrap();
    let old = devices.password(&store).unwrap();
    devices
        .save_peer(
            &store,
            crate::Pairing::Tv {
                host: "192.0.2.5".into(),
                pin: "test".into(),
                key: Secret::new("paired".into()),
            },
        )
        .unwrap();
    devices.generate_login(&store, "home", &[2; 20]).unwrap();
    let next = devices::Devices::open(&store).unwrap();
    assert_ne!(next.password(&store).unwrap(), old);
    assert_eq!(next.network(), "home");
    assert_eq!(next.address(Endpoint::Tv), "192.0.2.5");
}

#[test]
fn a_phone_password_is_literal_and_never_interpreted_as_an_import_handle() {
    let store = Memory::default();
    for value in ["plain:abc", "sealed:abc", "  space  "] {
        let form = json!({"ssid":"  room ","password":value,"time_server":"192.0.2.3"});
        let proposal = wifi::Settings::phone(form.to_string().as_bytes()).unwrap();
        assert_eq!(*proposal.password, value);
        assert_eq!(proposal.network, "  room ");
        proposal.save(&store).unwrap();
        let saved = wifi::Settings::load(&store).unwrap().unwrap();
        assert_eq!(*saved.password, value);
        assert!(saved.encrypted);
        assert_eq!(saved.time_server, Some("192.0.2.3".parse().unwrap()));
        assert!(
            !String::from_utf8(store.read(wifi::KEY).unwrap().unwrap())
                .unwrap()
                .contains(value)
        );
    }
    for bytes in [
        r#"{"ssid":"","password":""}"#,
        r#"{"ssid":"WiFi","password":"short"}"#,
        r#"{"ssid":"WiFi","password":"abcdefgh","extra":true}"#,
        r#"{"ssid":"WiFi","password":"abcdefgh","ssid":"other"}"#,
        r#"{"ssid":"WiFi","password":"abcdefgh","time_server":"127.0.0.1"}"#,
    ] {
        assert!(wifi::Settings::phone(bytes.as_bytes()).is_err());
    }
    assert!(wifi::Settings::phone(&[b'x'; wifi::MAX + 1]).is_err());
}

#[test]
fn setup_preferences_persist_independently_of_real_connections() {
    use devices::{Devices, Equipment, Guide};
    let db = Memory::default();
    let mut saved = Devices::open(&db).unwrap();
    assert_eq!(saved.guide(), None);
    let mut progress = Guide {
        selected: Equipment {
            denon: true,
            shield: true,
            ..Equipment::default()
        },
        finished: false,
    };
    saved.save_guide(&db, progress).unwrap();
    let mut saved = Devices::open(&db).unwrap();
    assert_eq!(saved.guide(), Some(progress));
    assert!(!saved.paired(Endpoint::Denon));
    saved
        .save_peer(
            &db,
            Pairing::Denon {
                host: "192.0.2.4".into(),
                model: "Denon".into(),
            },
        )
        .unwrap();
    progress.selected.denon = false;
    progress.finished = true;
    saved.save_guide(&db, progress).unwrap();
    let saved = Devices::open(&db).unwrap();
    assert_eq!(saved.guide(), Some(progress));
    assert!(saved.paired(Endpoint::Denon));
    let mut data = json!(progress.selected);
    data.set("host", "must not be stored");
    assert!(serde_json::from_value::<Equipment>(data).is_err());
}
