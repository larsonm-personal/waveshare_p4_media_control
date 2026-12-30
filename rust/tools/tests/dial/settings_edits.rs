use super::*;
use avr_control::Compression;
use puck_config::{Button, Equipment as Action};
use puck_dial::model::{DisplaySave, Restore};
use std::{cell::Cell, rc::Rc};

#[test]
fn compression_goals() {
    use Key::*;
    let mut c = cfg();
    for (slot, command, label) in [
        (0, Action::Choose, ""),
        (1, Action::Compression(Compression::Medium), ""),
        (3, Action::Compression(Compression::Off), "Movie"),
    ] {
        c.pages.bind(
            slot,
            Button::Device {
                label: label.into(),
                command,
            },
        );
    }
    let mut d = fixed(c);
    let before = d.devices.snapshot(&d.cfg);
    d.devices.service = false;
    let rows = d.face.list.count;
    d.press(EquipmentTop, 1);
    assert_eq!(d.face.view, View::Choices);
    assert_eq!(d.face.choices.title, "Compression");
    assert_eq!(
        d.face.choices.rows[d.face.choices.current.unwrap()].title,
        "Off"
    );
    d.turn(-3, 2);
    assert_eq!(d.face.list.position(), 60);
    assert!(!d.volume.pending());
    d.press(Back, 3);
    assert_eq!((d.face.view, d.face.list.count), (View::Home, rows));
    assert!(d.run.host.log.lines.is_empty() && !d.run.goals.compression.pending());
    d.press(EquipmentTop, 4);
    d.press(Row3, 5);
    assert!(d.face.view == View::Home && d.run.goals.compression.pending());
    d.press(EquipmentRight, 6);
    d.tick(130);
    let after = d.devices.snapshot(&d.cfg);
    assert_eq!(after.compression, Compression::Medium);
    assert!(
        !d.face.warning
            && d.face.notice.contains("confirmed")
            && d.home.audio.contains("Compression Medium")
    );
    assert_eq!(
        (
            before.on,
            before.input,
            before.sound,
            before.db,
            before.muted,
            before.loudness,
            before.dynamic_volume,
            before.dynamic_eq,
            before.tv_on,
            before.outlets
        ),
        (
            after.on,
            after.input,
            after.sound,
            after.db,
            after.muted,
            after.loudness,
            after.dynamic_volume,
            after.dynamic_eq,
            after.tv_on,
            after.outlets
        )
    );
    assert!(!d.run.goals.compression.pending());
    d.press(EquipmentRight, 130);
    assert_eq!(count(&d.run.host.log, "Sent Denon compression Medium"), 1);
    assert!(
        d.run
            .host
            .log
            .lines
            .back()
            .unwrap()
            .1
            .contains("already set")
    );
    d.press(EquipmentLeft, 130);
    d.press(EquipmentRight, 131);
    d.tick(255);
    assert_eq!(d.devices.snapshot(&d.cfg).compression, Compression::Off);
    d.tick(380);
    assert_eq!(d.devices.snapshot(&d.cfg).compression, Compression::Medium);
    d.devices.service = true;
    d.press(Scenes, 401);
    d.press(Scene2, 402);
    for now in (527..6000).step_by(125) {
        if !d.run.host.pending() {
            break;
        }
        d.tick(now);
    }
    assert!(!d.run.host.pending() && d.run.host.status().phase == Phase::Ready);
    assert_eq!(d.devices.snapshot(&d.cfg).compression, Compression::Off);
    assert_eq!(d.run.host.target.id, "shield");
    d.tick(5999);
    d.press(EquipmentRight, 6000);
    assert!(d.run.goals.compression.pending());
    d.room_event("i", 6010);
    d.tick(6250);
    assert!(!d.run.goals.compression.pending());
    assert_eq!(d.devices.snapshot(&d.cfg).compression, Compression::Off);
    assert_eq!(
        count(&d.run.host.log, "Denon compression Medium cancelled"),
        1
    );
}

#[test]
fn save_display() {
    use Key::*;
    let record = Rc::new(Cell::new(Option::None));
    let writable = Rc::new(Cell::new(false));
    let mount = || {
        let (file, can) = (record.clone(), writable.clone());
        let (prior, allow) = (record.clone(), writable.clone());
        let mut c = cfg();
        if let Some(settings) = record.get() {
            c.policy = settings;
        }
        Dial::create(
            Arc::new(c),
            0,
            Options {
                display: Some(Box::new(move |s| {
                    if can.get() {
                        file.set(Some(*s));
                    }
                    can.get()
                })),
                restore: Some(Box::new(move || {
                    if !allow.get() {
                        return Option::None;
                    }
                    prior.set(Option::None);
                    Some(factory().model.clone().into())
                })),
                ..Options::default()
            },
            Option::None,
        )
    };
    let mut d = mount();
    d.press(Settings, 100);
    d.press(TimeDisplay, 200);
    assert!(record.get().is_none() && d.run.host.log.lines.is_empty());
    d.press(SaveDisplay, 300);
    assert!(record.get().is_none() && d.face.display_save == DisplaySave::Failed);
    writable.set(true);
    d.press(SaveDisplay, 400);
    d.press(SaveDisplay, 500);
    assert!(
        record.get().unwrap().elapsed
            && d.run.host.log.lines.len() == 2
            && d.face.display_save == DisplaySave::Saved
    );
    d.press(TimeDisplay, 600);
    assert!(record.get().unwrap().elapsed && d.face.display_save == DisplaySave::Ready);
    let mut d = mount();
    assert!(d.face.settings.elapsed);
    d.press(Settings, 100);
    d.press(RestoreDefaults, 200);
    d.press(CancelDefaults, 300);
    assert!(record.get().is_some());
    writable.set(false);
    d.press(RestoreDefaults, 400);
    d.press(ConfirmDefaults, 500);
    assert!(d.face.restore == Restore::Failed && d.face.settings.elapsed && record.get().is_some());
    writable.set(true);
    d.press(RestoreDefaults, 600);
    d.press(ConfirmDefaults, 700);
    assert!(record.get().is_none() && !d.face.settings.elapsed && !d.run.host.pending());
}
