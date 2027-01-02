use super::*;

fn mount() -> Mount {
    static INDEX: std::sync::OnceLock<Arc<Option<Vec<u8>>>> = std::sync::OnceLock::new();
    Arc::downgrade(INDEX.get_or_init(|| Arc::new(Some(sample::pack(Sample::Shared)))))
}

fn guide() -> Guide {
    let mut g = Guide::default();
    g.open(
        5000,
        Ok(Library::empty([1; 16])),
        String::new(),
        vec![],
        mount(),
    );
    g
}
fn click(g: &mut Guide, name: &str) -> Option<Job> {
    let view = g.view().unwrap();
    let index = view
        .labels()
        .position(|label| label == name)
        .unwrap_or_else(|| panic!("Missing {name} on {}", view.title));
    g.choose(g.revision(), index, None, |_| panic!("unexpected write"))
        .unwrap()
}
fn capture(g: &mut Guide) -> Job {
    click(g, "Identify").unwrap()
}

#[test]
fn back_replays_clues_without_reusing_an_answer() {
    let mut g = guide();
    capture(&mut g).run(|| 0, || {});
    assert!(g.poll());
    let before = g.revision();
    assert!(g.view().unwrap().hint.contains("3 tied"));
    click(&mut g, "No such key");
    assert!(g.view().unwrap().hint.contains("No Guide"));
    assert!(g.choose(before, 0, None, |_| panic!()).is_err());
    click(&mut g, "Back");
    click(&mut g, "Skip");
    assert!(g.view().unwrap().hint.contains("Skipped"));
    click(&mut g, "Back");
    click(&mut g, "Yes");
    click(&mut g, "1. Luma Arc");
    assert!(g.view().unwrap().hint.contains("unknown"));
    click(&mut g, "End");
    assert!(!g.active());
}

#[test]
fn missing_pack_and_no_match_keep_one_manual_press() {
    let mut g = guide();
    let empty = Arc::new(None);
    g.session.as_mut().unwrap().mount = Arc::downgrade(&empty);
    click(&mut g, "Samples");
    click(&mut g, "Unknown");
    capture(&mut g).run(|| 0, || {});
    assert!(g.poll());
    assert_eq!(g.view().unwrap().detail, "No shared profile");
    click(&mut g, "Save Info");
    click(&mut g, "Review");
    assert_eq!(g.view().unwrap().detail, "Unknown / Info");
    click(&mut g, "Cancel");
    assert_eq!(g.view().unwrap().title, "Save candidate");
    click(&mut g, "End");
    g.open(
        5000,
        Ok(Library::empty([1; 16])),
        String::new(),
        vec![],
        mount(),
    );
    click(&mut g, "Samples");
    click(&mut g, "No catalog");
    click(&mut g, "By brand");
    click(&mut g, "Learn one").unwrap().run(|| 0, || {});
    assert!(g.poll());
    click(&mut g, "Save Info");
    click(&mut g, "Review");
    assert_eq!(g.view().unwrap().detail, "No catalog / Info");
}

#[test]
fn pending_and_finished_jobs_cannot_cross_replacement_or_expiry() {
    let mut g = guide();
    let job = capture(&mut g);
    assert!(g.busy());
    assert!(job.current(4999));
    assert!(!job.current(5000));
    assert!(g.expired(5000));
    click(&mut g, "Back");
    assert!(!g.busy());
    click(&mut g, "Samples");
    click(&mut g, "No catalog");
    assert_eq!(job.search(&|| 0), Err(Error::Unavailable));
    g.open(
        7000,
        Ok(Library::empty([1; 16])),
        String::new(),
        vec![],
        mount(),
    );
    capture(&mut g).run(|| 0, || {});
    g.close();
    g.open(
        9000,
        Ok(Library::empty([1; 16])),
        String::new(),
        vec![],
        mount(),
    );
    assert!(!g.poll());
    assert_eq!(g.view().unwrap().title, "IR practice");
}

#[test]
fn revocation_at_a_refill_abandons_the_search() {
    let mut g = guide();
    let mut job = capture(&mut g);
    job.batch = Arc::new(ir_history::fixture::capture(4, false, || true, |_| {}).unwrap());
    let calls = std::cell::Cell::new(0);
    let result = job.search(&|| {
        calls.set(calls.get() + 1);
        // First check, header, then the first payload block.
        if calls.get() == 3 {
            job.generation.fetch_add(1, Ordering::AcqRel);
        }
        0
    });
    assert_eq!(result, Err(Error::Unavailable));
}

#[test]
fn too_broad_reuses_original_batch_without_recapture() {
    let mut g = guide();
    click(&mut g, "Samples");
    click(&mut g, "Many ties");
    capture(&mut g).run(|| 0, || {});
    assert!(g.poll());
    click(&mut g, "Luma").unwrap().run(|| 0, || {});
    assert!(g.poll());
    assert!(g.view().unwrap().hint.contains("2 tied"));
    click(&mut g, "See profiles");
    assert_eq!(
        g.view().unwrap().labels().collect::<Vec<_>>(),
        ["1. Luma Arc", "2. Luma Glow", "Back", "End"]
    );
}

#[test]
fn media_replacement_retires_the_old_reader_even_for_identical_bytes() {
    let mut g = Guide::default();
    let volume = Arc::new(Some(sample::pack(Sample::Shared)));
    g.open(
        5000,
        Ok(Library::empty([1; 16])),
        String::new(),
        vec![],
        Arc::downgrade(&volume),
    );
    let job = capture(&mut g);
    let next = Arc::new(volume.as_ref().clone());
    drop(volume);
    assert!(!job.current(0));
    g.open(
        5000,
        Ok(Library::empty([1; 16])),
        String::new(),
        vec![],
        Arc::downgrade(&next),
    );
    job.run(|| 0, || {});
    assert!(!g.poll());
}

fn renamed_pack(names: &[(&str, &str)]) -> Arc<Option<Vec<u8>>> {
    let mut bytes = sample::pack(Sample::Shared);
    for &(before, after) in names {
        assert_eq!(before.len(), after.len());
        assert_ne!(before, after);
        for i in 64..=bytes.len() - before.len() {
            let part = &mut bytes[i..i + before.len()];
            if part == before.as_bytes() {
                part.copy_from_slice(after.as_bytes());
            }
        }
    }
    let crc = crc32fast::hash(&bytes[64..]);
    bytes[60..64].copy_from_slice(&crc.to_le_bytes());
    Arc::new(Some(bytes))
}

#[test]
fn usb_profile_without_recognized_names_still_matches_both_press_pairs() {
    // Same timings, external family names, no labels in our question vocabulary.
    let volume = renamed_pack(&[
        ("TV/Luma/Arc", "TV/Orca/Sea"),
        ("Info", "View"),
        ("Menu", "List"),
        ("Guide", "Clock"),
        ("Play", "Open"),
        ("Mute", "Hush"),
    ]);
    let mut g = guide();
    g.session.as_mut().unwrap().mount = Arc::downgrade(&volume);
    capture(&mut g).run(|| 0, || {});
    assert!(g.poll());
    let results = g.view().unwrap();
    assert_eq!(results.labels().count(), 5, "three hits plus Back and End");
    click(&mut g, "1. Orca Sea");
    assert_eq!(g.view().unwrap().detail, "TV/Orca/Sea");
    click(&mut g, "Next");
    assert_eq!(g.view().unwrap().detail, "View");
    click(&mut g, "Next");
    assert_eq!(g.view().unwrap().detail, "List");
    click(&mut g, "Back");
    assert_eq!(g.view().unwrap().title, results.title);
    assert_eq!(g.recorder.count, 0);
}

#[test]
fn preview_splits_long_names_without_losing_aliases_or_growing_history() {
    let mut g = guide();
    capture(&mut g).run(|| 0, || {});
    assert!(g.poll());
    click(&mut g, "See profiles");
    let session = g.session.as_mut().unwrap();
    let original_depth = session.back.len();
    let hit = &mut session.report.matches[0];
    let path = format!("TV/{}{}", "W".repeat(10), "\u{00e9}".repeat(249));
    hit.profile = path.clone();
    hit.buttons[0].groups = vec![vec!["X".repeat(256), "End".into()], vec!["Back".into()]];
    click(&mut g, "1. WWWWW...");
    let mut restored = String::new();
    while g.view().unwrap().title.starts_with("Profile") {
        let step = g.view().unwrap();
        assert!(step.detail.chars().count() <= 14);
        restored.push_str(&step.detail);
        click(&mut g, "Next");
    }
    assert_eq!(restored, path);
    for _ in 0..19 {
        click(&mut g, "Next");
    }
    let alias = g.view().unwrap();
    assert_eq!(alias.detail, "End");
    assert!(alias.hint.starts_with("Frame 1 name 2"));
    click(&mut g, "Next");
    let frame = g.view().unwrap();
    assert_eq!(frame.detail, "Back");
    assert!(frame.hint.starts_with("Frame 2 name 1"));
    assert!(g.turn(i32::MIN));
    let end = g.view().unwrap();
    assert_eq!(end.detail, "Menu");
    assert!(!end.labels().any(|label| label == "Next"));
    assert!(g.turn(i32::MAX));
    assert_eq!(
        g.view().unwrap().detail,
        path.chars().take(14).collect::<String>()
    );
    click(&mut g, "Back");
    assert_eq!(g.session.as_ref().unwrap().back.len(), original_depth);
    assert_eq!(g.recorder.count, 0);
}

#[test]
fn affirmative_answers_keep_narrowing_only_the_remaining_profiles() {
    let volume = renamed_pack(&[("Guide", "PAUSE"), ("Mute", "Stop")]);
    let mut g = guide();
    g.session.as_mut().unwrap().mount = Arc::downgrade(&volume);
    capture(&mut g).run(|| 0, || {});
    assert!(g.poll());
    assert_eq!(g.view().unwrap().detail, "Is there a Play key?");
    click(&mut g, "Yes");
    let follow_up = g.view().unwrap();
    assert_eq!(follow_up.detail, "Is there a Pause key?");
    click(&mut g, "Skip");
    assert_eq!(
        g.view().unwrap().labels().collect::<Vec<_>>(),
        ["1. Luma Arc", "3. Vale Peak", "Back", "End"]
    );
    click(&mut g, "Back");
    assert_eq!(g.view().unwrap().detail, follow_up.detail);
    click(&mut g, "Yes");
    assert_eq!(g.view().unwrap().title, "Possible profile");
    click(&mut g, "Back");
    click(&mut g, "Back");
    click(&mut g, "See profiles");
    assert_eq!(g.view().unwrap().title, "3 profiles");
    assert_eq!(g.recorder.count, 0);
}

#[test]
fn prefer_an_even_split_over_an_earlier_rare_key() {
    let mut g = guide();
    let mut job = capture(&mut g);
    job.batch = Arc::new(ir_history::fixture::capture(4, false, || true, |_| {}).unwrap());
    let mut report = job.search(&|| 0).unwrap();
    // Add a fourth family with no Guide, Play or Mute key. Only Play
    // splits the four families evenly, despite Guide coming first.
    let extra = renamed_pack(&[("Vale", "Sand"), ("Play", "Open")]);
    job.mount = Arc::downgrade(&extra);
    let mut more = job.search(&|| 0).unwrap();
    report.matches.push(more.matches.pop().unwrap());
    let session = g.session.as_mut().unwrap();
    session.report = report;
    session.page = session.ask();
    assert_eq!(g.view().unwrap().detail, "Is there a Play key?");
    click(&mut g, "Yes");
    assert_eq!(g.view().unwrap().detail, "Is there a Guide key?");
}

#[test]
fn turns_stay_inside_the_current_list_and_never_answer_or_save() {
    let mut g = guide();
    assert!(!g.turn(-1));
    let job = capture(&mut g);
    assert!(!g.turn(1));
    assert!(job.current(0));
    job.run(|| 0, || {});
    assert!(g.poll());
    assert!(!g.turn(1));
    assert_eq!(g.view().unwrap().title, "Which remote?");
    click(&mut g, "See profiles");
    click(&mut g, "1. Luma Arc");
    let original = g.revision();
    assert!(g.turn(i32::MAX));
    assert_eq!(g.revision(), original);
    assert!(g.turn(-2));
    assert_eq!(g.view().unwrap().detail, "Menu");
    assert!(g.choose(original, 0, None, |_| panic!()).is_err());
    assert!(g.turn(1));
    assert_eq!(g.view().unwrap().detail, "Info");
    click(&mut g, "Save Info");
    assert!(!g.turn(-4));
    click(&mut g, "Review");
    assert!(!g.turn(4));
    click(&mut g, "Cancel");
    click(&mut g, "Back");
    assert_eq!(g.view().unwrap().detail, "Info");
    click(&mut g, "Back");
    assert_eq!(g.view().unwrap().title, "3 profiles");
    assert_eq!(g.recorder.count, 0);
}

#[test]
fn brand_preview_turns_do_not_cross_into_another_brand() {
    let mut g = guide();
    click(&mut g, "By brand");
    click(&mut g, "Luma");
    click(&mut g, "Luma Arc");
    assert!(g.turn(i32::MIN));
    assert_eq!(g.view().unwrap().title, "Luma Glow");
    click(&mut g, "Back");
    assert_eq!(g.view().unwrap().title, "Luma");
    assert!(g.turn(i32::MIN));
    assert_eq!(g.view().unwrap().title, "Vale");
    click(&mut g, "Vale Peak");
    let previous = g.revision();
    assert!(g.turn(i32::MAX));
    assert_eq!(g.revision(), previous);
    click(&mut g, "Back");
    assert_eq!(g.view().unwrap().title, "Vale");
    assert_eq!(g.recorder.count, 0);
}
