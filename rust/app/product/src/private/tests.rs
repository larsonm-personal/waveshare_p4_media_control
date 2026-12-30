use super::*;
use crate::config::roles::{Roles, Switch};
use account::{Access, Enrollment, Proposal};
use media_clients::assistant::{Choice, Choices};
use std::cell::{Cell, RefCell};

// An in-memory record store with opaque handles for tests. No real keys,
// network access, flash or device identifiers.
#[derive(Default)]
struct Memory {
    records: RefCell<BTreeMap<&'static str, Vec<u8>>>,
    values: RefCell<Vec<(String, String, String)>>,
    queries: Cell<usize>,
    unavailable: Cell<bool>,
}
impl Store for Memory {
    fn read(&self, key: Record) -> Result<Option<Vec<u8>>> {
        Ok(self.records.borrow().get(key.name).cloned())
    }
    fn replace(&self, key: Record, bytes: Option<&[u8]>) -> Result<()> {
        if let Some(v) = bytes {
            self.records.borrow_mut().insert(key.name, v.to_vec());
        } else {
            self.records.borrow_mut().remove(key.name);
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
    fn local(&self, host: &str) -> bool {
        host == "192.0.2.8"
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
    assert!(crate::config::local(r#"{"id":1,"\u0069d":2}"#, true).is_err());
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
        .save(
            &store,
            "tv",
            obj!("host"=>"192.0.2.4","pin"=>"test","key"=>"private"),
        )
        .unwrap();
    devices.generate_login(&store, "Room", &[1; 20]).unwrap();
    let password = devices.password(&store).unwrap();
    devices.allow_network(&store, "Second").unwrap();
    let mut loaded = devices::Devices::open(&store).unwrap();
    assert_eq!(loaded.password(&store).unwrap(), password);
    assert_eq!(loaded.get("webmin")["wifi_ssid"], "Second");
    let mut tv = loaded.get("tv");
    assert_ne!(tv["key"], "private");
    assert_eq!(*devices::secret(&store, "tv", &tv).unwrap(), "private");
    assert!(devices::secret(&store, "shield", &tv).is_err());
    tv.set("host", "192.0.2.5");
    assert!(devices::secret(&store, "tv", &tv).is_err());
    assert!(
        loaded
            .save(&store, "tv", obj!("oversize"=>"x".repeat(16384)))
            .is_err()
    );
    assert_eq!(loaded.get("tv")["host"], "192.0.2.4");
    loaded.forget(&store, "tv").unwrap();
    assert!(!devices::Devices::open(&store).unwrap().has("tv"));
}
