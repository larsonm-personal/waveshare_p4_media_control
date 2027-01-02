use player_wire::{
    Error, Prefix,
    android::{Pair, Status},
    frame,
};

#[test]
fn requests_and_acknowledgements_use_the_corresponding_step() {
    let mut raw = [0; 400];
    let n = Pair::Options.request(b"", &mut raw).unwrap();
    assert_eq!(
        &raw[..n],
        &[16, 8, 2, 16, 200, 1, 162, 1, 8, 10, 4, 8, 3, 16, 6, 24, 1]
    );
    assert_eq!(Pair::Hello.acknowledged(&[16, 200, 1, 90, 0]), Ok(true));
    assert_eq!(Pair::Options.acknowledged(&[16, 200, 1, 90, 0]), Ok(false));
    assert_eq!(Pair::Hello.acknowledged(&[16, 199, 1, 90, 0]), Ok(false));
    assert_eq!(Pair::Proof.request(&[0; 31], &mut raw), Err(Error::Invalid));
    let n = Pair::Hello.request(&[b'x'; 256], &mut raw).unwrap();
    assert_eq!(frame(&raw[..n], Prefix::Varint), Ok(Some(2..n)));
    assert!(raw[..n].ends_with(&[b'x'; 256]));
    assert_eq!(
        Pair::Hello.request(&[b'x'; 256], &mut raw[..n - 1]),
        Err(Error::NoSpace)
    );
}

#[test]
fn app_and_power_control_which_keys_can_be_sent() {
    let mut out = [0; 64];
    let initial = Status::default();
    let config = b"\x0a\x07\x08\x7f\x12\x03\x0a\x01A";
    let (tv, n) = initial.receive(config, &mut out).unwrap();
    assert_eq!((tv.model, tv.features, tv.revision), (&b"A"[..], 39, 1));
    assert_eq!(out[0] as usize, n - 1);
    assert!(tv.keys().next().is_none());
    let (same, _) = tv.receive(config, &mut out).unwrap();
    assert_eq!(same, tv);
    let (on, n) = same.receive(&[194, 2, 2, 8, 1], &mut out).unwrap();
    assert_eq!(n, 0);
    assert_eq!(on.keys().count(), 8);
    assert_eq!(on.press("next", 2, &mut out), Ok(None));
    let (app, _) = on
        .receive(&[162, 1, 5, 10, 3, 98, 1, 65], &mut out)
        .unwrap();
    assert_eq!(app.keys().count(), 17);
    assert_eq!(app.press("next", 2, &mut out), Ok(None));
    assert_eq!(app.press("next", 3, &mut out), Ok(Some(7)));
    assert_eq!(out[..7], [6, 82, 4, 8, 87, 16, 3]);
    let (off, _) = app.receive(&[194, 2, 2, 8, 0], &mut out).unwrap();
    assert_eq!(off.on, Some(false));
    assert!(off.app.is_empty());
    assert_eq!(off.press("up", 4, &mut out), Ok(None));
    let (_, n) = off.receive(&[66, 2, 8, 42], &mut out).unwrap();
    assert_eq!(&out[..n], &[4, 74, 2, 8, 42]);
    assert_eq!(off.receive(&[26, 0], &mut out), Err(Error::Invalid));
}

#[test]
fn reports_during_sleep_cannot_restore_an_app_or_text_target_on_wake() {
    let mut out = [0; 64];
    let initial = Status {
        features: 39,
        ..Status::default()
    };
    let app = &[162, 1, 11, 10, 5, 8, 37, 98, 1, 65, 18, 2, 8, 7];
    let power_on = &[194, 2, 2, 8, 1];
    let combined = [&app[..], power_on].concat();
    let (active, _) = initial.receive(&combined, &mut out).unwrap();
    assert!(active.typing());
    let (off, _) = active.receive(&[194, 2, 2, 8, 0], &mut out).unwrap();
    let delayed = [&app[..], &[66, 2, 8, 42]].concat();
    let (late, n) = off.receive(&delayed, &mut out).unwrap();
    assert_eq!(&out[..n], &[4, 74, 2, 8, 42]);
    let (wake, _) = late.receive(power_on, &mut out).unwrap();
    assert!(!wake.typing());
    assert_eq!(wake.keys().count(), 8);
    assert_eq!(wake.press("next", wake.revision, &mut out), Ok(None));
    assert_eq!(late, off);

    let (fresh, _) = wake.receive(app, &mut out).unwrap();
    assert!(fresh.typing());
    assert_eq!(fresh.keys().count(), 17);
    assert_eq!(fresh.press("next", active.revision, &mut out), Ok(None));
    let (together, _) = off.receive(&combined, &mut out).unwrap();
    assert_eq!(together.app, fresh.app);
    assert_eq!(together.focus, fresh.focus);
    assert!(together.typing());
}
