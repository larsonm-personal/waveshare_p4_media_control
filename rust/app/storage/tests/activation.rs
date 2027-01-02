//! Cut power or replace data at each activation boundary. Only NVS and
//! the partition are doubles. All decoding, approvals and readback are real.
#[path = "activation/drive.rs"]
mod drive;
#[path = "activation/host.rs"]
mod host;
use json_values::{Json, JsonExt, json};
use puck_config::Result;
use puck_config::{Edit, LocalEdit, files};
use puck_profiles::{Record, Secret, Store};
use puck_storage::wheel::Event;
use puck_storage::{
    handsets::*,
    records::*,
    wheel::{Review, Storage, Wheel},
};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

#[derive(Default, Debug, Copy, Clone, PartialEq, Eq)]
enum Fault {
    #[default]
    None,
    Read,
    ReadCurrent,
    BadChunk,
    Backup,
    Stage,
    ReplaceSource,
    Activate,
    Readback,
    StaleWifi,
}
#[derive(Clone)]
struct Io {
    flash: Vec<u8>,
    nvs: BTreeMap<&'static str, Vec<u8>>,
    secrets: Vec<(String, String, String)>,
    fault: Fault,
    writes: usize,
    stages: usize,
    bank_reads: usize,
    events: Vec<Event>,
}
#[derive(Clone)]
struct Device(Arc<Mutex<Io>>);
impl Device {
    fn new() -> Self {
        Self(Arc::new(Mutex::new(Io {
            flash: vec![255; 2 * BANK],
            nvs: BTreeMap::from([("private-marker", b"unchanged".to_vec())]),
            secrets: Vec::new(),
            fault: Fault::None,
            writes: 0,
            stages: 0,
            bank_reads: 0,
            events: Vec::new(),
        })))
    }
    fn io(&self) -> std::sync::MutexGuard<'_, Io> {
        self.0.lock().unwrap()
    }
    fn fork(&self) -> Self {
        let mut i = self.io().clone();
        i.fault = Fault::None;
        i.writes = 0;
        i.stages = 0;
        i.events.clear();
        Self(Arc::new(Mutex::new(i)))
    }
    fn boot(&self) -> Wheel<Self> {
        let mut wheel = Wheel::new(self.clone(), Arc::new(self.clone()));
        wheel.boot(|| Ok(()));
        wheel
    }
    fn check(&self) {
        assert_eq!(self.io().nvs["private-marker"], b"unchanged");
    }
}
impl Flash for Device {
    fn size(&self) -> Result<usize> {
        Ok(2 * BANK)
    }
    fn read(&self, offset: usize, data: &mut [u8]) -> Result<()> {
        let mut io = self.io();
        if data.len() > 4 {
            io.bank_reads += 1;
        }
        data.copy_from_slice(&io.flash[offset..offset + data.len()]);
        Ok(())
    }
    fn replace(&self, offset: usize, data: &[u8]) -> Result<()> {
        let mut i = self.io();
        i.stages += 1;
        i.flash[offset..offset + BANK].fill(255);
        if i.fault == Fault::Stage {
            i.flash[offset..offset + 8].copy_from_slice(&data[..8]);
            return Err("power cut".into());
        }
        i.flash[offset..offset + data.len()].copy_from_slice(data);
        if i.fault == Fault::ReplaceSource {
            i.nvs.get_mut("wheel_v2").unwrap().push(b' ');
        }
        Ok(())
    }
}
impl Store for Device {
    fn read(&self, key: Record) -> Result<Option<Vec<u8>>> {
        let i = self.io();
        if i.fault == Fault::Read {
            return Err("read failed".into());
        }
        Ok(i.nvs.get(key.name).cloned())
    }
    fn replace(&self, key: Record, value: Option<&[u8]>) -> Result<()> {
        let mut i = self.io();
        if matches!(
            (i.fault, key.name),
            (Fault::Backup, "wheel_good") | (Fault::Activate, "wheel_v2")
        ) {
            return Err("power cut".into());
        }
        if i.fault == Fault::StaleWifi && key.name == puck_profiles::wifi::KEY.name {
            // Acknowledged write, but the previous record is still visible.
            return Ok(());
        }
        if let Some(data) = value {
            i.nvs.insert(key.name, data.to_vec());
        } else {
            i.nvs.remove(key.name);
        }
        i.writes += 1;
        if key.name == "wheel_v2" && i.fault == Fault::Readback {
            i.fault = Fault::Read;
        }
        Ok(())
    }
    // Opaque handles keep fixture passwords out of the simulated NVS records.
    fn seal(&self, space: &str, context: &str, secret: &str) -> Result<String> {
        let mut io = self.io();
        let index = io.secrets.len();
        io.secrets
            .push((space.into(), context.into(), secret.into()));
        Ok(format!("sealed:{index}"))
    }
    fn open(
        &self,
        space: &str,
        context: &str,
        record: &str,
        limit: usize,
    ) -> Result<Secret<String>> {
        let index = record
            .strip_prefix("sealed:")
            .and_then(|s| s.parse::<usize>().ok())
            .ok_or("Invalid handle")?;
        let io = self.io();
        let (group, owner, secret) = io.secrets.get(index).ok_or("Missing handle")?;
        if group != space || owner != context || secret.len() > limit {
            return Err("Invalid context".into());
        }
        Ok(Secret::new(secret.clone()))
    }
}
impl Storage for Device {
    fn report(&self, event: Event) {
        self.io().events.push(event);
    }
    fn read_record(&self, key: Record, lost: &mut bool) -> Result<Option<Vec<u8>>> {
        let mut i = self.io();
        if i.fault == Fault::ReadCurrent && key.name == "wheel_v2" {
            return Err("wheel read failed".into());
        }
        if i.fault == Fault::BadChunk && key.name == "wheel_v2" && i.nvs.remove(key.name).is_some()
        {
            i.fault = Fault::None;
            *lost = true;
            return Err("CRC".into());
        }
        drop(i);
        Store::read(self, key)
    }
}
fn state() -> (Device, Json, Json, Vec<u8>) {
    let board = Device::new();
    let mut wheel = board.boot();
    let mut old = wheel.document().clone();
    old["remotes"] = json!({});
    old["volume_ceiling_db"] = (-35.).into();
    let pack = pack(&Records::default()).unwrap();
    let text = old.to_string();
    let token = wheel.review_key(&text, &pack, Review::Editor).unwrap();
    wheel.commit(&text, &pack, &token).unwrap();
    let next = board.boot();
    assert!(next.valid());
    assert_eq!(next.bank(), Some(Bank::Second));
    assert_eq!(next.document(), &old);
    let mut changed = old.clone();
    changed["volume_ceiling_db"] = (-40.).into();
    (board.fork(), old, changed, pack)
}
#[test]
fn save_without_staging() {
    let (board, old, changed, _) = state();
    let mut wheel = board.boot();
    let model = wheel.installed.model.clone();
    let mut local = LocalEdit {
        display: Some(model.policy),
        ..Default::default()
    };
    local.display.as_mut().unwrap().dark_after = 120000;
    let edit = Edit::local(&wheel.installed, &local).unwrap();
    assert_eq!(edit.next.model.policy.dark_after, 120000);
    assert_ne!(model.policy.dark_after, 120000);
    let mut timed = old.clone();
    timed["display"]["dark_after_seconds"] = 120.into();
    assert!(!edit.reload && edit.matches(&old) && !edit.matches(&timed));
    assert_eq!(*edit.next.wheel, timed);
    assert_eq!(edit.writes.len(), 1);
    assert_eq!(
        edit.writes["display.jsonc"],
        files::render(&timed, false).unwrap()[0]
    );
    local.follow = Some(!model.pages.bindings.follow_player);
    let both = Edit::local(&wheel.installed, &local).unwrap();
    assert!(
        !both.reload
            && both.writes.len() == 2
            && both.writes.contains_key("pages/keypad.jsonc")
            && both.writes.contains_key("display.jsonc")
    );
    assert_ne!(
        both.next.model.pages.bindings.follow_player,
        model.pages.bindings.follow_player
    );
    let limit = Edit::new(&wheel.installed, &changed).unwrap();
    assert_eq!(limit.writes.len(), 1);
    assert_eq!(
        limit.writes["room.jsonc"],
        files::render(&changed, false).unwrap()[2]
    );
    let mut other = old.clone();
    other["scene_worker"]["timeout_ms"] = 1234.into();
    let topology = Edit::new(&wheel.installed, &other).unwrap();
    assert!(topology.reload && wheel.save_edit(&topology).is_err());
    assert_eq!(board.io().writes, 0);
    for failure in [Fault::Activate, Fault::Readback, Fault::None] {
        let b = board.fork();
        let mut live = b.boot();
        b.io().fault = failure;
        let accepted = live.save_edit(&limit).is_ok();
        assert_eq!(accepted, failure == Fault::None);
        assert_eq!(live.document(), if accepted { &changed } else { &old });
        b.io().fault = Fault::None;
        if accepted {
            assert!(live.save_edit(&limit).is_err());
        }
        assert_eq!(b.io().stages, 0);
        assert_eq!(b.io().flash, board.io().flash);
        let boot = b.boot();
        assert_eq!(
            boot.document(),
            if failure == Fault::Activate {
                &old
            } else {
                &changed
            }
        );
        assert_eq!(
            boot.installed.model.ceiling,
            Some(if failure == Fault::Activate {
                -35.
            } else {
                -40.
            })
        );
        b.check();
    }
    let damaged = board.fork();
    let mut stale = damaged.boot();
    damaged.io().flash[BANK + 12] ^= 1;
    assert!(stale.save_edit(&edit).is_err());
    assert_eq!(damaged.io().writes, 0);
    assert_eq!(stale.document(), &old);

    let before = board.io().bank_reads;
    wheel.save_edit(&edit).unwrap();
    assert_eq!(
        board.io().bank_reads - before,
        1,
        "one verification of the selected bank"
    );
    assert_eq!(wheel.document(), &timed);
    assert_eq!(board.boot().document(), &timed);
    assert_eq!(board.io().stages, 0);
}
#[test]
fn activation_and_recovery() {
    let (board, old, changed, pack) = state();
    let text = changed.to_string();
    let base = board.io().nvs["wheel_v2"].clone();
    let wheel = board.boot();
    for prefix in [
        r#"{"version":3,"#,
        r#"{"vers\u0069on":3,"#,
        r#"{"_remote_bank":0,"#,
    ] {
        assert!(
            wheel
                .review_key(&(prefix.to_owned() + &text[1..]), &pack, Review::Editor)
                .is_err()
        );
    }
    let mut invalid = changed.clone();
    invalid["version"] = 3.into();
    assert!(
        wheel
            .review_key(&invalid.to_string(), &pack, Review::Editor)
            .is_err()
    );
    let bad = board.fork();
    bad.io().nvs.insert("wheel_good", base.clone());
    bad.io().nvs.insert(
        "wheel_v2",
        [br#"{"_remote_bank":null,"#.as_slice(), &base[1..]].concat(),
    );
    let recovered = bad.boot();
    assert!(recovered.recovered() && recovered.valid());
    assert_eq!(recovered.document(), &old);
    assert_eq!(bad.io().writes, 0);
    let mut after = None;
    for fault in [
        Fault::Backup,
        Fault::Stage,
        Fault::Activate,
        Fault::ReplaceSource,
        Fault::Readback,
        Fault::None,
    ] {
        let b = board.fork();
        let mut live = b.boot();
        let token = live.review_key(&text, &pack, Review::Editor).unwrap();
        assert!(live.commit(&(text.clone() + " "), &pack, &token).is_err());
        assert!(
            live.commit(&text, &[pack.as_slice(), b"x"].concat(), &token)
                .is_err()
        );
        live.revision += 1;
        assert!(live.commit(&text, &pack, &token).is_err());
        live.revision -= 1;
        b.io().flash[BANK + 23] ^= 1;
        assert!(live.commit(&text, &pack, &token).is_err());
        b.io().flash[BANK + 23] ^= 1;
        assert_eq!(b.io().writes, 0);
        assert_eq!(b.io().stages, 0);
        b.io().fault = fault;
        let accepted = live.commit(&text, &pack, &token).is_ok();
        assert_eq!(accepted, fault == Fault::None, "{fault:?}");
        if fault == Fault::Backup {
            assert_eq!(b.io().stages, 0);
        }
        if accepted {
            assert!(live.commit(&text, &pack, &token).is_err());
            after = Some(b.fork());
        }
        b.io().fault = Fault::None;
        let boot = b.boot();
        let published = accepted || fault == Fault::Readback;
        assert!(boot.valid());
        assert_eq!(boot.document(), if published { &changed } else { &old });
        assert_eq!(
            boot.bank(),
            Some(if published { Bank::First } else { Bank::Second })
        );
        b.check();
        if !published && fault != Fault::ReplaceSource {
            assert_eq!(b.io().nvs["wheel_v2"], base);
        }
    }
    let after = after.unwrap();
    for damaged in 0..4 {
        let b = after.fork();
        match damaged {
            0 => {
                b.io().nvs.insert("wheel_v2", b"{".to_vec());
            }
            1 => {
                b.io()
                    .nvs
                    .insert("wheel_v2", invalid.to_string().into_bytes());
            }
            2 => b.io().flash[0] ^= 1,
            _ => {
                b.io().nvs.remove("wheel_v2");
            }
        }
        let wheel = b.boot();
        assert!(wheel.valid() && wheel.recovered());
        assert_eq!(wheel.document(), &old);
        assert_eq!(b.io().writes, 0);
    }
    after.io().flash[0] ^= 1;
    let mut recovered = after.boot();
    let token = recovered.review_key(&text, &pack, Review::Editor).unwrap();
    after.io().fault = Fault::Stage;
    assert!(recovered.commit(&text, &pack, &token).is_err());
    after.io().fault = Fault::None;
    after.io().flash[..pack.len()].copy_from_slice(&pack);
    let boot = after.boot();
    assert!(boot.valid());
    assert_eq!(boot.bank(), Some(Bank::Second));
    assert_eq!(boot.document(), &old);
    after.check();
}
#[test]
fn only_confirmed_loss_allows_a_usb_repair() {
    let (b, _, changed, _) = state();
    let text = changed.to_string();
    let base = b.io().nvs["wheel_v2"].clone();
    b.io().fault = Fault::Read;
    let unavailable = b.boot();
    assert!(!unavailable.valid());
    assert!(unavailable.review_key(&text, &[], Review::Usb).is_err());
    assert_eq!(b.io().writes, 0);
    b.io().fault = Fault::BadChunk;
    let mut lost = b.boot();
    assert!(!lost.valid());
    assert!(lost.review_key(&text, &[], Review::Editor).is_err());
    let repair = lost.review_key(&text, &[], Review::Usb).unwrap();
    for key in ["wheel_good", "wheel_v2"] {
        b.io().nvs.insert(key, base.clone());
        assert!(lost.commit(&text, &[], &repair).is_err());
        b.io().nvs.remove(key);
    }
    assert_eq!(b.io().writes, 0);
    lost.commit(&text, &[], &repair).unwrap();
    assert_eq!(b.boot().document(), &changed);
    b.check();
}
#[test]
fn generation_overflow_cannot_stage_a_pack() {
    let (board, _, changed, pack) = state();
    let mut wheel = board.boot();
    wheel.revision = u64::MAX;
    let text = changed.to_string();
    let approval = wheel.review_key(&text, &pack, Review::Editor).unwrap();
    let err = wheel.commit(&text, &pack, &approval).unwrap_err();
    assert_eq!(err, "Settings generation exhausted");
    assert_eq!(board.io().writes, 0);
}

#[test]
fn stock_maps_and_revocable_artwork() {
    let b = Device::new();
    let library = Library::new(Arc::new(b.clone()));
    for stock in FACTORY {
        let (map, svg) = stock.unpack().unwrap();
        let doc = check(&map, &svg).unwrap();
        let role = doc["device"].text();
        let choices = json!({ (role): { "profile": stock.id, "revision": doc["revision"] } });
        let pack = factory_pack(&choices).unwrap();
        review(&pack, &choices).unwrap();
        write_verified(&b, Bank::First, &pack).unwrap();
        library.select(Some(Bank::First)).unwrap();
        let ticket = library.load(role).unwrap();
        assert_eq!(ticket.profile.id, stock.id);
        let image = ticket.source.svg().unwrap();
        assert_eq!(checksum(&*image).unwrap(), ticket.profile.image.sha256);
        let mut data = library.bytes(role).unwrap();
        data.push(0);
        assert!(Pair::decode(&data).is_err());
        b.io().flash[pack.len() - 1] ^= 1;
        assert!(ticket.source.svg().is_err());
        b.io().flash[pack.len() - 1] ^= 1;
        library.select(Some(Bank::Second)).unwrap();
        library.select(Some(Bank::First)).unwrap();
        assert!(!ticket.source.valid() && ticket.source.svg().is_err());
        b.io().flash[..pack.len() - 4].copy_from_slice(&pack[4..]);
        library.select(None).unwrap();
        assert_eq!(library.load(role).unwrap().profile.id, stock.id);
    }
    b.io().flash[4..8].copy_from_slice(&(BANK as u32).to_le_bytes());
    let empty = pack(&Records::default()).unwrap();
    assert!(write_verified(&b, Bank::Second, &empty).is_err());
}
#[test]
fn confirmed_reset_resumes_without_rewriting_active_bank() {
    let (b, _, _, _) = state();
    let mut wheel = b.boot();
    wheel.request_reset().unwrap();
    let request = b.io().nvs["restore_bank2"].clone();
    assert_eq!(request, [0]);
    let next = b.boot();
    assert!(next.valid());
    assert_eq!(next.bank(), Some(Bank::First));
    assert_eq!(next.document(), &*files::factory().wheel);
    let stages = b.io().stages;
    b.io().nvs.insert("restore_bank2", request);
    let mut next = next;
    next.boot(|| Err("conflict".into()));
    assert!(next.reset_failed());
    assert_eq!(b.io().stages, stages);
    assert!(!b.io().nvs.contains_key("restore_bank2"));
    b.check();
}

// A power cut after the selector write leaves both the request and the
// prior settings in NVS. Only a complete factory install may finish it.
fn interrupted_reset() -> (Device, Json) {
    let (b, original, _, _) = state();
    let prior = b.io().nvs["wheel_v2"].clone();
    b.boot().request_reset().unwrap();
    let request = b.io().nvs["restore_bank2"].clone();
    assert!(b.boot().valid());
    b.io().nvs.insert("wheel_good", prior);
    b.io().nvs.insert("restore_bank2", request);
    (b.fork(), original)
}

fn expect_reset_failure(b: &Device) -> Wheel<Device> {
    let before = b.io().nvs.clone();
    let mut wheel = Wheel::new(b.clone(), Arc::new(b.clone()));
    wheel.boot(|| panic!("must not overwrite editable files"));
    assert!(wheel.reset_failed());
    let io = b.io();
    assert_eq!(io.stages, 0);
    assert_eq!(io.nvs["wheel_v2"], before["wheel_v2"]);
    assert_eq!(io.nvs["wheel_good"], before["wheel_good"]);
    assert!(!io.nvs.contains_key("restore_bank2"));
    assert!(io.events.contains(&Event::ResetFailed));
    assert!(!io.events.contains(&Event::Cleared));
    wheel
}

#[test]
fn resumed_reset_preserves_previous_bank_if_factory_artwork_is_damaged() {
    let (b, original) = interrupted_reset();
    b.io().flash[23] ^= 1;
    let wheel = expect_reset_failure(&b);
    assert!(wheel.recovered());
    assert_eq!(wheel.bank(), Some(Bank::Second));
    assert_eq!(wheel.document(), &original);
    assert!(b.boot().valid());
}

#[test]
fn resumed_reset_rejects_changed_settings_or_a_different_pack_with_a_valid_digest() {
    let (board, _) = interrupted_reset();
    for change_pack in [false, true] {
        let b = board.fork();
        let mut doc = puck_config::local(&b.io().nvs["wheel_v2"], false).unwrap();
        if change_pack {
            let mut bytes = installed(&b, Bank::First).unwrap();
            bytes[23] ^= 1;
            doc["_remote_bank"][1] = checksum(&bytes).unwrap().into();
            write_verified(&b, Bank::First, &bytes).unwrap();
        } else {
            doc["volume_ceiling_db"] = (-40.).into();
        }
        b.io().nvs.insert("wheel_v2", doc.to_string().into_bytes());
        let b = b.fork();
        let wheel = expect_reset_failure(&b);
        assert_eq!(wheel.bank(), Some(Bank::First));
        assert!(!wheel.recovered());
    }
}

#[test]
fn resumed_reset_finishes_the_files_once_without_staging_again() {
    let (b, _) = interrupted_reset();
    let mut wheel = Wheel::new(b.clone(), Arc::new(b.clone()));
    let mut copies = 0;
    for _ in 0..2 {
        wheel.boot(|| {
            copies += 1;
            Ok(())
        });
        assert!(wheel.valid());
        assert_eq!(wheel.document(), &*files::factory().wheel);
    }
    assert_eq!(copies, 1);
    assert_eq!(b.io().stages, 0);
    assert!(!b.io().nvs.contains_key("wheel_good"));
    assert!(!b.io().nvs.contains_key("restore_bank2"));
}

#[test]
fn reset_does_not_guess_the_inactive_bank_on_a_settings_read_error() {
    let (b, _) = interrupted_reset();
    // Without the record the boot path would assume the second bank is
    // free and erase the previous install.
    b.io().nvs.insert("restore_bank2", vec![1]);
    b.io().fault = Fault::ReadCurrent;
    expect_reset_failure(&b);
    b.io().fault = Fault::None;
    assert!(b.boot().valid());
}

#[test]
fn malformed_reset_targets_do_not_displace_the_current_pack() {
    let (board, original, _, _) = state();
    for request in [vec![], vec![0, 1], vec![2], vec![255]] {
        let b = board.fork();
        b.io().nvs.insert("restore_bank2", request);
        let wheel = b.boot();
        assert!(wheel.reset_failed());
        assert_eq!(wheel.bank(), Some(Bank::Second));
        assert_eq!(wheel.document(), &original);
        assert_eq!(b.io().stages, 0);
        assert!(!b.io().nvs.contains_key("restore_bank2"));
        assert!(b.boot().valid());
        b.check();
    }
}

// Keep using the same flash through alternating successful and torn writes.
// Unlike a single-cut test this reuses whichever bank survived the last cut.
#[test]
fn soak_repeated_power_cuts_preserve_complete_settings() {
    use Fault::*;
    let (board, mut expected, _, pack) = state();
    let mut committed = 0;
    for step in 0..60 {
        let fault = [Stage, None, Activate, Readback, Backup, None][step % 6];
        let mut before = board.boot();
        let mut draft = expected.clone();
        draft["volume_ceiling_db"] = (-30 - step as i32 % 10).into();
        draft["display"]["dark_after_seconds"] = (60 + 5 * step).into();
        let text = draft.to_string();
        let token = before.review_key(&text, &pack, Review::Editor).unwrap();
        board.io().fault = fault;
        let result = before.commit(&text, &pack, &token);
        assert_eq!(result.is_ok(), fault == None, "step={step} {fault:?}");
        drop(before);
        board.io().fault = None;
        if matches!(fault, None | Readback) {
            expected = draft;
            committed += 1;
        }
        let after = board.boot();
        assert!(after.valid(), "step={step} {fault:?}");
        assert_eq!(after.document(), &expected, "step={step} {fault:?}");
        board.check();
    }
    assert_eq!(committed, 30);
}
