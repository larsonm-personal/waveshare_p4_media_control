use super::Memory;
use crate::{Store, infrared::*};
use ir_records::{Capture, CaptureId, Carrier, Repeat, Waveform};

fn frame(mark: i32) -> Frame {
    Frame::practice(
        "Luma",
        Capture {
            waveform: Waveform::new(&[mark, -440, 540, -60000], 4).unwrap(),
            id: Some(CaptureId::new(9, 12).unwrap()),
            carrier: Carrier::Unknown,
            repeat: Repeat::NotFlagged,
        },
    )
    .unwrap()
}
fn add(remote: &str) -> Edit {
    Edit::Add(remote.into(), "Info".into(), frame(540))
}
fn open(store: &Memory) -> Library {
    Library::open(store, || [3; 16]).unwrap()
}
fn save(store: &Memory, edit: Edit) -> Library {
    open(store)
        .prepare(edit, &[])
        .unwrap()
        .commit(store)
        .unwrap()
}

#[test]
fn revisions_follow_frames_instead_of_labels_or_positions() {
    let store = Memory::default();
    let first = save(&store, add("TV"));
    let old = first.buttons()[0].reference;
    let both = save(&store, add("AVR"));
    let other = both.buttons()[1].reference;
    let bindings = [old, other, old];
    let press = both.resolve(old).unwrap().frame.capture().unwrap();
    assert_eq!(press.id.unwrap().parts(), (9, 12));
    assert_eq!(press.waveform.terminal_idle_us(), Some(60000));
    let rename = both
        .prepare(Edit::Rename(old, "Den".into(), "Menu".into()), &bindings)
        .unwrap();
    assert_eq!(rename.affected, 0);
    let stale = both.prepare(Edit::Delete(old), &bindings).unwrap();
    assert_eq!(stale.affected, 2);
    let renamed = rename.commit(&store).unwrap();
    assert!(stale.commit(&store).is_err());
    assert_eq!(renamed.resolve(old).unwrap().name, "Menu");
    let replace = renamed
        .prepare(Edit::Replace(old, frame(620)), &bindings)
        .unwrap();
    assert_eq!(replace.affected, 2);
    let changed = replace.commit(&store).unwrap();
    assert!(changed.resolve(old).is_none());
    assert!(matches!(changed.buttons()[0].evidence, Evidence::Candidate));
    save(&store, Edit::Delete(other));
    let again = save(&store, add("AVR"));
    assert!(again.resolve(other).is_none());
    assert!(again.prepare(Edit::Delete(old), &bindings).is_err());
    let fresh = Library::open(&Memory::default(), || [1; 16])
        .unwrap()
        .prepare(add("TV"), &[])
        .unwrap()
        .commit(&Memory::default())
        .unwrap();
    assert!(fresh.resolve(old).is_none());
}

#[test]
fn interrupted_staging_and_replacement_never_select_a_spare() {
    let store = Memory::default();
    store.fail_key.set(Some(HEAD.name));
    assert!(
        open(&store)
            .prepare(add("TV"), &[])
            .unwrap()
            .commit(&store)
            .is_err()
    );
    assert!(open(&store).buttons().is_empty());
    store.fail_key.set(None);
    let first = save(&store, add("TV"));
    let id = first.buttons()[0].reference;
    for key in [SLOTS[0], HEAD] {
        store.fail_key.set(Some(key.name));
        let change = first.prepare(Edit::Replace(id, frame(620)), &[]).unwrap();
        assert!(change.commit(&store).is_err());
        assert!(open(&store) == first);
    }
    store.fail_key.set(None);
    let staged = store.read(SLOTS[0]).unwrap().unwrap();
    store.replace(SLOTS[0], Some(b"partial")).unwrap();
    assert!(open(&store) == first);
    store.replace(SLOTS[1], Some(&staged)).unwrap();
    assert!(Library::open(&store, || panic!()).is_err());
}

#[test]
fn lost_write_reply_uses_only_the_observed_selector() {
    let store = Memory::default();
    let first = save(&store, add("Den"));
    store.lost_reply.set(Some(SLOTS[0].name));
    assert!(
        first
            .prepare(add("TV"), &[])
            .unwrap()
            .commit(&store)
            .is_err()
    );
    assert!(open(&store) == first);
    store.lost_reply.set(Some(HEAD.name));
    let active = save(&store, add("AVR"));
    assert!(open(&store) == active);
    assert_eq!(active.buttons()[1].remote, "AVR");
}

#[test]
fn reject_invalid_duplicate_or_excess_names_and_oversize_frames() {
    let store = Memory::default();
    let first = save(&store, add("TV"));
    for bad in [
        "",
        " ",
        " TV",
        "tv",
        "TV ",
        "AVR\n",
        "123456789012345",
        "A/B",
    ] {
        assert!(first.prepare(add(bad), &[]).is_err());
    }
    for i in 1..CAPACITY {
        save(&store, add(&format!("TV{i}")));
    }
    let full = open(&store);
    assert!(full.prepare(add("AVR"), &[]).is_err());
    let raw: Vec<_> = (0..2001)
        .map(|i| if i % 2 == 0 { 300 } else { -300 })
        .collect();
    let long = Frame::practice(
        "Luma",
        Capture {
            waveform: Waveform::new(&raw, raw.len()).unwrap(),
            ..frame(540).capture().unwrap()
        },
    )
    .unwrap();
    let pending = full
        .prepare(Edit::Replace(full.buttons()[0].reference, long), &[])
        .unwrap();
    assert!(pending.commit(&store).is_err());
    assert!(open(&store) == full);
    save(&store, Edit::Delete(full.buttons()[0].reference));
    save(&store, add("AVR"));
}

#[test]
fn a_test_only_updates_its_candidate_and_replacement_retires_approval() {
    let store = Memory::default();
    save(&store, add("Living"));
    let pair = save(&store, add("Den"));
    let id = pair.buttons()[0].reference;
    let other = &pair.buttons()[1];
    let attempt = save(&store, Edit::BeginTest(id, Target::PracticeTv));
    let Evidence::Tested {
        attempt: number, ..
    } = attempt.buttons()[0].evidence
    else {
        panic!()
    };
    let worked = save(&store, Edit::Observe(id, number, Observation::Worked));
    let (_, token) = worked.buttons()[0].approval().unwrap();
    let renamed = save(&store, Edit::Rename(id, "Study".into(), "Info".into()));
    assert!(renamed.approved("tv", &token).is_some());
    let changed = save(&store, Edit::Replace(id, frame(640)));
    assert!(changed.approved("tv", &token).is_none());
    assert!(
        changed
            .prepare(Edit::Observe(id, number, Observation::Worked), &[])
            .is_err()
    );
    let id = changed.buttons()[0].reference;
    let retest = save(&store, Edit::BeginTest(id, Target::PracticeShield));
    let Evidence::Tested {
        attempt: number, ..
    } = retest.buttons()[0].evidence
    else {
        panic!()
    };
    let failed = save(&store, Edit::Observe(id, number, Observation::WrongEffect));
    assert!(failed.resolve(id).unwrap().approval().is_none());
    assert!(failed.resolve(other.reference) == Some(other));
}

fn test_button(store: &Memory, id: Reference, target: Target, result: Observation) -> Library {
    let trial = save(store, Edit::BeginTest(id, target));
    let Evidence::Tested { attempt, .. } = trial.resolve(id).unwrap().evidence else {
        panic!()
    };
    save(store, Edit::Observe(id, attempt, result))
}

#[test]
fn an_unresolved_test_under_another_name_retires_the_old_assignment() {
    let store = Memory::default();
    let tv = Target::PracticeTv;
    let original = save(&store, add("First")).buttons()[0].reference;
    let recorded = frame(540);
    let mut alias_frame = recorded.capture().unwrap();
    alias_frame.id = Some(CaptureId::new(17, 42).unwrap());
    let second = Frame::practice("Demo", alias_frame).unwrap();
    let both = save(&store, Edit::Add("Second".into(), "Display".into(), second));
    let alias = both.buttons()[1].reference;
    let worked = test_button(&store, original, tv, Observation::Worked);
    let (_, token) = worked.resolve(original).unwrap().approval().unwrap();
    let pending = worked
        .prepare(Edit::BeginTest(alias, tv), &[original, original])
        .unwrap();
    assert!(open(&store).approved("tv", &token).is_some());
    assert_eq!(pending.affected, 2);
    pending.commit(&store).unwrap();
    assert!(
        open(&store).approved("tv", &token).is_none(),
        "previous alias still approved"
    );
    let deleted = save(&store, Edit::Delete(alias));
    assert!(deleted.approved("tv", &token).is_none());
    let again = test_button(&store, original, tv, Observation::Worked);
    assert!(again.approved("tv", &token).is_none());
    assert!(again.resolve(original).unwrap().approval().is_some());
}

#[test]
fn alias_retests_are_atomic_and_scoped_to_the_exact_signal_and_target() {
    let store = Memory::default();
    let tv = Target::PracticeTv;
    let shield = Target::PracticeShield;
    let original = save(&store, add("Original")).buttons()[0].reference;
    let alias = save(&store, add("Alias")).buttons()[1].reference;
    let three = save(&store, Edit::Add("Other".into(), "Info".into(), frame(541)));
    let other = three.buttons()[2].reference;
    let original_pass = test_button(&store, original, tv, Observation::Worked);
    let (_, first_token) = original_pass.resolve(original).unwrap().approval().unwrap();
    let other_pass = test_button(&store, other, tv, Observation::Worked);
    let (_, other_token) = other_pass.resolve(other).unwrap().approval().unwrap();
    let all = test_button(&store, alias, shield, Observation::Worked);
    let (_, shield_token) = all.resolve(alias).unwrap().approval().unwrap();
    assert!(all.approved("tv", &first_token).is_some());
    let bindings = [original, original, alias, other];
    let test = || all.prepare(Edit::BeginTest(alias, tv), &bindings).unwrap();
    // The selected Shield approval and both TV assignments will retire,
    // but the button with a one-microsecond difference must stay usable.
    assert_eq!(test().affected, 3);
    store.fail_key.set(Some(HEAD.name));
    assert!(test().commit(&store).is_err());
    store.fail_key.set(None);
    assert!(open(&store) == all);
    let failed = test_button(&store, alias, tv, Observation::WrongEffect);
    assert!(failed.approved("tv", &first_token).is_none());
    assert!(failed.approved("shield", &shield_token).is_none());
    assert!(failed.approved("tv", &other_token).is_some());
    assert!(matches!(
        failed.resolve(original).unwrap().evidence,
        Evidence::Superseded {
            target: Target::PracticeTv,
            ..
        }
    ));
    let passed = test_button(&store, alias, tv, Observation::Worked);
    assert!(passed.approved("tv", &first_token).is_none());
    assert!(passed.resolve(alias).unwrap().approval().is_some());
    assert!(passed.resolve(original).unwrap().approval().is_none());
}
