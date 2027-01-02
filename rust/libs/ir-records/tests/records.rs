use ir_records::{
    Button, Capture, CaptureId, Carrier, CatalogRef, Error, Hertz, MAX_TIMINGS, Repeat, Waveform,
};

// Fictional pulse trains with the observed 44- and 48-data-pair shapes.
// These are neither protocol decoders nor appliance commands.
fn sample(pairs: usize) -> Vec<i32> {
    let mut raw = vec![3200, -1600];
    for i in 0..pairs {
        raw.extend([400, if i % 3 == 0 { -1200 } else { -400 }]);
    }
    raw.extend([400, -65_000]);
    raw
}

#[test]
fn denon_and_panasonic_shapes_keep_all_data_pairs() {
    for (pairs, count) in [(44, 91), (48, 99)] {
        let raw = sample(pairs);
        let frame = Waveform::new(&raw, count + 1).unwrap();
        assert_eq!(frame.timings_us(), &raw[..count]);
        assert_eq!(frame.terminal_idle_us(), Some(65_000));
        assert_eq!(
            frame.duration_us(),
            raw[..count].iter().map(|t| t.unsigned_abs()).sum::<u32>()
        );
        assert_eq!(frame.segments(None).unwrap().count(), 1);
        assert_eq!(
            Waveform::new(&raw[..count - 1], raw.len()),
            Err(Error::Incomplete)
        );
        assert_eq!(Waveform::new(&raw, count), Err(Error::Incomplete));
        assert!(!format!("{frame:?}").contains("-1600"));
    }
}

#[test]
fn split_only_on_explicit_internal_spaces_keep_short_fragments() {
    let raw = [
        700, -500, 600, -39_999, 510, -40_000, 720, -520, 610, -51_000, 500, -90_000,
    ];
    let wave = Waveform::new(&raw, raw.len()).unwrap();
    assert_eq!(
        wave.segments(None).unwrap().next().unwrap().timings_us,
        &raw[..11]
    );
    let pieces: Vec<_> = wave.segments(Some(40_000)).unwrap().collect();
    assert_eq!(pieces.len(), 3);
    assert_eq!(pieces[0].timings_us, &raw[..5]);
    assert_eq!(pieces[0].gap_after_us, Some(40_000));
    assert_eq!(pieces[1].timings_us, &raw[6..9]);
    assert_eq!(pieces[1].gap_after_us, Some(51_000));
    assert_eq!(pieces[2].timings_us, &[500]);
    assert_eq!(pieces[2].gap_after_us, None);
    assert_eq!(wave.terminal_idle_us(), Some(90_000));
    assert!(matches!(wave.segments(Some(0)), Err(Error::Gap)));
    assert!(matches!(wave.segments(Some(500)), Err(Error::Gap)));
}

#[test]
fn count_polarity_duration_and_carrier_limits() {
    for n in [0, 1, 2, MAX_TIMINGS + 1, usize::MAX] {
        assert_eq!(Waveform::new(&[], n), Err(Error::Count));
    }
    for raw in [
        [0, -1, 1],
        [-1, -1, 1],
        [1, 1, 1],
        [1, -1, -1],
        [1, i32::MIN, 1],
        [100_001, -1, 1],
    ] {
        assert_eq!(Waveform::new(&raw, 3), Err(Error::Pulse));
    }
    assert_eq!(Waveform::new(&[1, -1, 1, -100_001], 4), Err(Error::Pulse));
    let full = [1, -1].repeat(MAX_TIMINGS / 2);
    assert_eq!(
        Waveform::new(&full, MAX_TIMINGS)
            .unwrap()
            .timings_us()
            .len(),
        7167
    );
    let mut long = [100_000, -100_000].repeat(6);
    long[0] = 50_000;
    long[10] = 50_000;
    assert_eq!(Waveform::new(&long, 12).unwrap().duration_us(), 1_000_000);
    long[10] += 1;
    assert_eq!(Waveform::new(&long, 12), Err(Error::Duration));
    for hz in [0, 19_999, 60_001, u32::MAX] {
        assert_eq!(Hertz::new(hz), Err(Error::Carrier));
    }
    for hz in [20_000, 60_000] {
        assert_eq!(Hertz::new(hz).unwrap().get(), hz);
    }
}

#[test]
fn separate_boot_identity_repeat_evidence_and_carrier_hypothesis() {
    let max = i32::MAX as u32;
    for (boot, id) in [(0, 0), (max + 1, 1), (1, max + 1)] {
        assert_eq!(CaptureId::new(boot, id), Err(Error::Identity));
    }
    let first = CaptureId::new(0, max).unwrap();
    let second = CaptureId::new(1, max).unwrap();
    let mut press = Capture {
        waveform: Waveform::new(&[500, -500, 500], 3).unwrap(),
        carrier: Carrier::Unknown,
        id: None,
        repeat: Repeat::Unknown,
    };
    assert_eq!(press.distinct_id(&[]), Err(Error::Identity));
    press.id = Some(first);
    assert_eq!(press.distinct_id(&[first]), Err(Error::Duplicate));
    press.id = Some(second);
    assert_eq!(press.distinct_id(&[first]), Ok(second));
    assert_eq!(second.parts(), (1, max));
    press.repeat = Repeat::Possible;
    assert_eq!(press.distinct_id(&[first]), Err(Error::PossibleRepeat));
    assert_eq!(Button::Learned(press).carrier(), Carrier::Unknown);
    let hz = Hertz::new(38_000).unwrap();
    press.carrier = Carrier::Assumed(hz);
    assert_ne!(Button::Learned(press).carrier(), Carrier::Measured(hz));
}

#[test]
fn identical_frames_do_not_collapse_keys_or_choose_a_family() {
    let revision = "a".repeat(40);
    let waveform = Waveform::new(&[421, -841, 421], 3).unwrap();
    let carrier = Hertz::new(38_029).unwrap();
    let keys =
        [("A", "Power"), ("A", "Toggle"), ("B", "Power")].map(|(profile, key)| Button::Catalog {
            source: CatalogRef::new(&revision, profile, key).unwrap(),
            waveform,
            carrier,
        });
    assert_ne!(keys[0], keys[1]);
    assert_ne!(keys[0], keys[2]);
    assert!(
        keys.iter()
            .all(|k| k.waveform() == waveform && k.carrier() == Carrier::Declared(carrier))
    );
    assert!(CatalogRef::new("abc", "A", "Key").is_err());
    assert!(CatalogRef::new(&revision, " ", "A").is_err());
    assert!(CatalogRef::new(&revision, "A", "B\n").is_err());
    assert!(CatalogRef::new(&revision, &"a".repeat(513), "B").is_err());
    assert!(CatalogRef::new(&revision, "A", &"x".repeat(257)).is_err());
}
