use ir_match::{Error, MAX_BYTES, Options, Query, REVISION, Report};
use ir_records::{Capture, CaptureId, Carrier, Error as Press, Hertz, Repeat, Waveform};
use std::io::Read;

const SAMPLES: [[i32; 3]; 4] = [
    [494, -706, 494],
    [506, -694, 506],
    [498, -1502, 498],
    [502, -1498, 502],
];

fn presses() -> [Capture<'static>; 4] {
    std::array::from_fn(|i| Capture {
        waveform: Waveform::new(&SAMPLES[i], 3).unwrap(),
        id: Some(CaptureId::new(42, i as u32 + 1).unwrap()),
        carrier: Carrier::Assumed(Hertz::new(45000).unwrap()),
        repeat: Repeat::NotFlagged,
    })
}

fn text(out: &mut Vec<u8>, name: &str) {
    out.extend((name.len() as u16).to_le_bytes());
    out.extend(name.as_bytes());
}

fn pack(payload: &[u8]) -> Vec<u8> {
    let mut out = b"OIRRAW01".to_vec();
    out.extend(REVISION.as_bytes());
    out.extend(b"GPL-2.0\0");
    out.extend((payload.len() as u32).to_le_bytes());
    out.extend(crc32fast::hash(payload).to_le_bytes());
    out.extend(payload);
    out
}

type Key<'a> = (u32, &'a [&'a str]);
fn catalog(rows: &[(&str, &[Key<'_>])]) -> Vec<u8> {
    let mut data = (rows.len() as u32).to_le_bytes().to_vec();
    for (profile, keys) in rows {
        text(&mut data, profile);
        data.extend((keys.len() as u16).to_le_bytes());
        for (space, names) in *keys {
            data.extend(3u16.to_le_bytes());
            data.extend(500u16.to_le_bytes());
            if *space > u16::MAX as u32 {
                data.extend(0u16.to_le_bytes());
                data.extend(space.to_le_bytes());
            } else {
                data.extend((*space as u16).to_le_bytes());
            }
            data.extend(500u16.to_le_bytes());
            data.extend((names.len() as u16).to_le_bytes());
            for name in *names {
                text(&mut data, name);
            }
        }
    }
    pack(&data)
}

fn search(query: &Query<'_>, mut data: &[u8], filter: &str) -> Result<Report, Error> {
    query.search(
        data.len(),
        |chunk| data.read_exact(chunk).map_err(|_| Error::Unavailable),
        filter,
        &["Info", "Guide", "Menu"],
    )
}

fn fixture() -> Vec<u8> {
    catalog(&[
        ("TV/Acme/Third", &[(695, &["Info"]), (1500, &["Back"])]),
        (
            "TV/Acme/First",
            &[
                (700, &["Info", "Guide"]),
                (1499, &["Back"]),
                (1501, &["Exit"]),
            ],
        ),
        (
            "TV/Acme/Second",
            &[(700, &["Info"]), (1500, &["Menu"]), (70000, &["Long"])],
        ),
        ("TV/Solo/A", &[(700, &["Info"])]),
        ("TV/Solo/B", &[(1500, &["Back"])]),
    ])
}

#[test]
fn rank_by_worst_press_and_keep_tied_profiles_frames_and_aliases() {
    let query = Query::new(presses(), Options::default()).unwrap();
    assert_eq!(query.spread_us(), [12, 4]);
    assert_eq!(query.tolerance_us(), [12, 4]);
    let report = search(&query, &fixture(), "").unwrap();
    assert_eq!(report.profiles, [4, 4]);
    assert_eq!(report.searched, 5);
    assert_eq!(report.best_count(), 2);
    let m = &report.matches;
    assert_eq!(m.len(), 3);
    assert_eq!(m[0].profile, "TV/Acme/First");
    assert_eq!(m[0].buttons[0].groups[0], ["Info", "Guide"]);
    assert_eq!(m[0].buttons[1].groups, [["Back"], ["Exit"]]);
    assert_eq!(m[0].buttons[1].error_us, 3);
    assert_eq!(m[1].profile, "TV/Acme/Second");
    assert_eq!(m[2].worst_us(), 11);
    assert_eq!(search(&query, &fixture(), "unknown").unwrap().searched, 0);
    let solo = search(&query, &fixture(), "SOLO").unwrap();
    assert_eq!(solo.profiles, [1, 1]);
    assert!(solo.matches.is_empty());
    #[cfg(feature = "picker")]
    {
        assert_eq!(report.filter(&[1]).sets, [0]);
        assert_eq!(report.filter(&[2]).sets, [1]);
        assert_eq!(report.filter(&[]).choices, [(1, 1), (2, 1)].into());
    }
}

#[cfg(feature = "picker")]
#[test]
fn picker_ignores_ascii_case_without_merging_composite_labels_or_altering_aliases() {
    let p = presses();
    let query = Query::new(p, Options::default()).unwrap();
    let pack = catalog(&[
        ("Upper", &[(700, &["INFO", "GUIDE"]), (1500, &["Back"])]),
        (
            "Mixed",
            &[(700, &["Info", "Guide / Help"]), (1500, &["mEnU"])],
        ),
    ]);
    let report = search(&query, &pack, "").unwrap();
    assert_eq!(report.filter(&[0]).sets, [0, 1]);
    assert_eq!(report.filter(&[1]).sets, [0]);
    assert_eq!(report.filter(&[2]).sets, [1]);
    assert_eq!(report.matches[0].buttons[0].groups, [["INFO", "GUIDE"]]);
}

#[test]
fn require_independent_evidence_and_explicit_repeat_gap() {
    let mut p = presses();
    p[0].id = p[3].id;
    assert!(matches!(
        Query::new(p, Options::default()),
        Err(Error::Press(Press::Duplicate))
    ));
    p[0].id = None;
    assert!(matches!(
        Query::new(p, Options::default()),
        Err(Error::Press(Press::Identity))
    ));
    let mut p = presses();
    p[2].repeat = Repeat::Possible;
    assert!(matches!(
        Query::new(p, Options::default()),
        Err(Error::Press(Press::PossibleRepeat))
    ));
    let mut p = presses();
    p[0].waveform = Waveform::new(&[494, -706, 494, -20000, 300, -65000], 6).unwrap();
    assert!(matches!(
        Query::new(p, Options::default()),
        Err(Error::LengthsDiffer)
    ));
    let q = Query::new(
        p,
        Options {
            gap_us: Some(20000),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(search(&q, &fixture(), "").unwrap().best_count(), 2);
    for (limit, error) in [(5, Error::RepeatsDisagree), (400, Error::KeysTooSimilar)] {
        let options = Options {
            gap_us: None,
            tolerance_us: Some(limit),
        };
        assert_eq!(Query::new(presses(), options).err(), Some(error));
    }
}

#[test]
fn corruption_never_releases_a_partial_report_or_changes_input() {
    let original = fixture();
    let saved = ir_records::Button::Learned(presses()[0]);
    let query = Query::new(presses(), Options::default()).unwrap();
    for index in [0, 7, 8, 48, 56, 60, original.len() - 1] {
        let mut data = original.clone();
        data[index] ^= 1;
        assert_eq!(search(&query, &data, "Acme"), Err(Error::InvalidIndex));
    }
    for end in 1..original.len() {
        assert_eq!(
            search(&query, &original[..end], ""),
            Err(Error::InvalidIndex)
        );
    }
    let mut payload = original[64..].to_vec();
    payload.push(0);
    assert_eq!(
        search(&query, &pack(&payload), ""),
        Err(Error::InvalidIndex)
    );
    assert_eq!(
        search(&query, &catalog(&[("Bad", &[(100001, &["X"])])]), ""),
        Err(Error::InvalidIndex)
    );
    assert_eq!(
        query.search(MAX_BYTES + 1, |_| panic!(), "", &[]),
        Err(Error::InvalidIndex)
    );
    assert_eq!(
        query.search(0, |_| panic!(), "", &[]),
        Err(Error::Unavailable)
    );
    assert_eq!(
        query.search(original.len(), |_| Err(Error::Unavailable), "", &[]),
        Err(Error::Unavailable)
    );
    // A catalog fault can only invalidate suggestions. Both old and
    // newly learned controls still have their complete private frames.
    assert_eq!(saved.waveform().timings_us(), &SAMPLES[0]);
    let manual = ir_records::Button::Learned(presses()[2]);
    assert_eq!(manual.waveform().timings_us(), &SAMPLES[2]);
    assert_eq!(search(&query, &original, "").unwrap().best_count(), 2);
}

#[test]
fn cross_refill_boundaries_and_refuse_to_silently_drop_ties() {
    let query = Query::new(presses(), Options::default()).unwrap();
    let keys: &[Key<'_>] = &[(700, &["A"]), (1500, &["B"])];
    // With 818 five-byte rows after the count, the next profile length
    // occupies the last two bytes of the first read.
    let mut profiles = vec![("x", &[][..]); 818];
    profiles.push(("Target", keys));
    let data = catalog(&profiles);
    assert_eq!(search(&query, &data, "").unwrap().best_count(), 1);
    let names = (0..25).map(|i| format!("Profile {i}")).collect::<Vec<_>>();
    let rows = names.iter().map(|s| (s.as_str(), keys)).collect::<Vec<_>>();
    assert_eq!(search(&query, &catalog(&rows), ""), Err(Error::TooBroad));
    assert_eq!(
        search(&query, &catalog(&rows), "Profile 21")
            .unwrap()
            .best_count(),
        1
    );
}
