//! Simulate clean handoff from a mass-storage host using real documents
//! and a mounted directory. Neither a hardware driver nor the UI is linked.
use super::{Device, Event, Fault, host::Directory, state};
use puck_config::files;
use puck_profiles::{
    account::{self, Access, Enrollment},
    wifi,
};
use puck_storage::drive::{Change, Drive, Filesystem, WIFI_FILE};
use std::fs;

impl Access for Device {}

#[test]
fn only_approved_drive_changes_survive_a_restart() {
    let (board, old, next, _) = state();
    let mut wheel = board.boot();
    let mut account = Enrollment::default();
    let drive = Drive::new(Directory::new("review"));
    let before = drive.prepare(&wheel).unwrap();
    let info = |name| drive.filesystem.info(name).unwrap().unwrap();
    assert!(info("display.template.jsonc").locked);
    assert!(!info("display.jsonc").locked);
    assert!(info("pages/setup").dir);
    assert!(
        drive
            .review(&wheel, &mut account, &before)
            .unwrap()
            .is_none()
    );

    let text = files::render(&next, false).unwrap();
    let room = puck_policy::documents::FILES
        .iter()
        .position(|file| file.name == "room.jsonc")
        .unwrap();
    fs::write(drive.path("room.jsonc"), &text[room]).unwrap();
    let change = drive
        .review(&wheel, &mut account, &before)
        .unwrap()
        .unwrap();
    assert!(matches!(change, Change::Wheel { .. }));
    assert_eq!(board.boot().document(), &old);
    let duplicate = drive
        .review(&wheel, &mut account, &before)
        .unwrap()
        .unwrap();
    change.apply(&mut wheel, &mut account).unwrap();
    assert_eq!(board.boot().document(), &next);
    assert!(duplicate.apply(&mut wheel, &mut account).is_err());
    assert_eq!(board.boot().document(), &next);
    board.check();
}

#[test]
fn wifi_password_rotation_requires_the_new_password_on_readback() {
    let (board, _, _, _) = state();
    let mut wheel = board.boot();
    let mut account = Enrollment::default();
    let drive = Drive::new(Directory::new("wifi-rotation"));
    let path = drive.path(WIFI_FILE);
    let propose = |wheel: &_, account: &mut Enrollment, password: &str| {
        let before = drive.prepare(wheel).unwrap();
        let entry = super::json!({"version": 1, "wifi": {
            "ssid": "Room", "password": password, "time_server": "192.0.2.1"
        }});
        fs::write(&path, entry.to_string()).unwrap();
        let change = drive.review(wheel, account, &before).unwrap().unwrap();
        assert!(matches!(change, Change::Wifi(_)));
        assert_eq!(fs::read_to_string(&path).unwrap(), wifi::FORM);
        change
    };
    let saved = || wifi::Settings::load(&board).unwrap().unwrap();
    let successes = || {
        board
            .io()
            .events
            .iter()
            .filter(|e| **e == Event::WifiSaved)
            .count()
    };

    propose(&wheel, &mut account, "original-pass")
        .apply(&mut wheel, &mut account)
        .unwrap();
    assert_eq!(successes(), 1);
    // An interrupted edit must be blank before the next handover. Dismissing
    // a reviewed edit must not change the stored credential either.
    fs::write(&path, "interrupted edit").unwrap();
    drive.prepare(&wheel).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), wifi::FORM);
    drop(propose(&wheel, &mut account, "cancelled-pass"));
    assert_eq!(*saved().password, "original-pass");

    let edit = propose(&wheel, &mut account, "replacement-pass");
    board.io().fault = Fault::StaleWifi;
    assert!(edit.apply(&mut wheel, &mut account).is_err());
    assert_eq!(successes(), 1);
    assert_eq!(*saved().password, "original-pass");

    // A commit can also succeed while verification is unavailable. This
    // is an unknown outcome, not a reason to publish success or undo it.
    board.io().fault = Fault::None;
    let edit = propose(&wheel, &mut account, "unverified-pass");
    board.io().fault = Fault::Read;
    assert!(edit.apply(&mut wheel, &mut account).is_err());
    assert_eq!(successes(), 1);
    board.io().fault = Fault::None;
    assert_eq!(*saved().password, "unverified-pass");

    propose(&wheel, &mut account, "replacement-pass")
        .apply(&mut wheel, &mut account)
        .unwrap();
    assert_eq!(successes(), 2);
    assert_eq!(*saved().password, "replacement-pass");
    board.check();
}

#[test]
fn mixed_or_malformed_entries_are_scrubbed_even_when_review_fails() {
    let (board, old, _, _) = state();
    let wheel = board.boot();
    let drive = Drive::new(Directory::new("entries"));
    let mut account = Enrollment::default();
    let before = drive.prepare(&wheel).unwrap();
    let wifi = drive.path(WIFI_FILE);
    let token = drive.path(account::TOKEN_FILE);
    fs::write(
        &wifi,
        r#"{"version":1,"wifi":{"ssid":"Room","password":"test-pass"}}"#,
    )
    .unwrap();
    fs::write(&token, r#"{"token":"test-token"}"#).unwrap();
    let error = drive.review(&wheel, &mut account, &before).err().unwrap();
    assert_eq!(error, "Save settings separately");
    assert_eq!(fs::read_to_string(&token).unwrap(), account::TOKEN_TEMPLATE);
    assert_eq!(fs::read_to_string(&wifi).unwrap(), wifi::FORM);

    fs::write(&wifi, "invalid").unwrap();
    fs::write(&token, "invalid").unwrap();
    assert!(drive.review(&wheel, &mut account, &before).is_err());
    assert_eq!(fs::read_to_string(&token).unwrap(), account::TOKEN_TEMPLATE);
    assert_eq!(fs::read_to_string(&wifi).unwrap(), wifi::FORM);
    assert_eq!(board.boot().document(), &old);
    let io = board.io();
    assert_eq!(io.writes, 0);
    assert!(
        io.events
            .contains(&Event::WifiReviewed { encrypted: false })
    );
    assert!(!io.events.contains(&Event::WifiSaved));
}

#[test]
fn reset_prioritizes_credentials_and_rechecks_a_failed_export_before_sharing() {
    let (board, saved, _, _) = state();
    let wheel = board.boot();
    let drive = Drive::new(Directory::new("reset"));
    let wifi = drive.path(WIFI_FILE);
    let token = drive.path(account::TOKEN_FILE);
    fs::write(&token, "forgotten token").unwrap();
    fs::write(&wifi, "forgotten network").unwrap();
    drive.filesystem.free.set(0);
    assert!(drive.restore_files(&wheel).is_err());
    assert_eq!(fs::read_to_string(&token).unwrap(), account::TOKEN_TEMPLATE);
    assert_eq!(fs::read_to_string(&wifi).unwrap(), wifi::FORM);
    assert_eq!(board.boot().document(), &saved);

    // A damaged form must prevent handoff even after a successful boot.
    fs::remove_file(&token).unwrap();
    fs::create_dir(&token).unwrap();
    fs::write(&wifi, "second network").unwrap();
    assert!(drive.prepare(&wheel).is_err());
    assert_eq!(fs::read_to_string(&wifi).unwrap(), wifi::FORM);
    assert!(!board.io().events.contains(&Event::DriveReady));
    fs::remove_dir(&token).unwrap();
    drive.filesystem.free.set(2560);
    drive.restore_files(&wheel).unwrap();
    drive.prepare(&wheel).unwrap();
    assert_eq!(fs::read_to_string(&token).unwrap(), account::TOKEN_TEMPLATE);
    assert!(board.io().events.contains(&Event::DriveReady));
}

#[test]
fn broken_or_full_drives_leave_the_live_settings_available() {
    let (board, _, _, _) = state();
    let wheel = board.boot();
    let drive = Drive::new(Directory::new("full"));
    drive.filesystem.free.set(0);
    drive.prepare(&wheel).unwrap();
    assert!(
        board
            .io()
            .events
            .ends_with(&[Event::HandsetsIncomplete, Event::DriveReady])
    );
    assert!(!drive.read("room.jsonc", 32768).unwrap().is_empty());
    drive.filesystem.cluster.set(0);
    assert!(drive.publish_handsets(true, None).is_err());
    drive.filesystem.cluster.set(4096);
    drive.filesystem.free.set(2560);
    drive.publish_handsets(true, None).unwrap();
    let stock = &puck_storage::handsets::FACTORY[0];
    let path = drive.path(&format!("remotes/{}/profile.jsonc", stock.id));
    fs::write(&path, "user edit").unwrap();
    drive.publish_handsets(false, None).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "user edit");
    drive.publish_handsets(true, Some(stock.id)).unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        stock.unpack().unwrap().0
    );
    assert_eq!(board.io().writes, 0);
}
