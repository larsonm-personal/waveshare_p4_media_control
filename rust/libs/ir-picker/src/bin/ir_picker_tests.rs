//! Run the guided picker against fictional data or a trusted local
//! collection. None of the tests connect to a receiver or transmitter.
use ir_picker::{Action, Capture, Database, Picker, example};
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    path::Path,
    process::ExitCode,
};
type Result<T> = std::result::Result<T, String>;
fn pick(p: &mut Picker, name: &str) -> Result<()> {
    let i = p.rows().iter().position(|r| r.title == name && r.enabled());
    if i.is_some_and(|n| p.choose(n)) {
        Ok(())
    } else {
        Err(format!("Missing {name} under {}", p.title()))
    }
}
fn rotating_recordings() -> Result<()> {
    let mut db = example();
    db.demo = false;
    let mut power = db
        .captures
        .iter()
        .find(|c| c.name == "Sample Power")
        .unwrap()
        .clone();
    let mut volume = db
        .captures
        .iter()
        .find(|c| c.name == "Sample Vol +")
        .unwrap()
        .clone();
    power.name = "Press 1".into();
    power.identity = Some((40, 1));
    let mut renamed = power.clone();
    renamed.name = "Same press".into();
    let mut fresh = power.clone();
    fresh.identity = Some((41, 1));
    volume.name = "Press 10".into();
    let noise = |n| Capture::recorded(format!("Press {n}"), vec![500; 3]);
    let mut batches = [
        Ok(vec![power.clone(), noise(2)]),
        Ok((3..=10).map(noise).collect()),
        Ok(vec![volume.clone(), renamed, fresh]),
        Err("Disconnected".into()),
        Ok(vec![volume]),
    ]
    .into_iter();
    db.recordings(move || batches.next().unwrap())?;
    let mut picker = Picker::new(db);
    pick(&mut picker, "Start with Power")?;
    pick(&mut picker, "Press 1")?;
    assert_eq!(picker.title(), "Press Vol +");
    assert!(!picker.choose(0));
    let names = |p: &Picker| {
        p.rows()
            .iter()
            .filter_map(|row| matches!(row.action, Action::Capture(_)).then_some(row.title.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(&picker),
        (3..=10)
            .rev()
            .map(|n| format!("Press {n}"))
            .collect::<Vec<_>>()
    );
    // Replace a noise capture under the same name. Do not offer the
    // already-used Power frame as the answer to a different question.
    assert!(!picker.choose(0));
    // Renaming the original must not let it answer twice. A new boot
    // may legitimately reuse its number, name and waveform.
    assert_eq!(names(&picker), ["Press 1", "Press 10"]);
    pick(&mut picker, "Press 10")?;
    assert_eq!(picker.title(), "Device type");
    assert!(picker.back());
    assert_eq!(picker.title(), "Press Vol +");
    assert!(!picker.choose(0));
    assert!(names(&picker).is_empty());
    assert!(picker.rows()[0].note.contains("Cannot read"));
    assert!(!picker.choose(0));
    assert_eq!(names(&picker), ["Press 10"]);
    pick(&mut picker, "Press 10")?;
    pick(&mut picker, "TV")?;
    assert!(picker.back());
    assert_eq!(picker.title(), "Device type");
    Ok(())
}

fn exercise() -> Result<()> {
    rotating_recordings()?;
    let mut fresh = example();
    fresh.demo = false;
    let presses = std::mem::take(&mut fresh.captures);
    fresh.recordings(move || Ok(presses.clone()))?;
    let mut recording = Picker::new(fresh);
    pick(&mut recording, "Start with Power")?;
    assert!(!recording.choose(0));
    pick(&mut recording, "Sample Power")?;
    assert!(!recording.choose(0));
    pick(&mut recording, "Sample Vol +")?;
    assert_eq!(recording.title(), "Device type");
    assert!(recording.back());
    assert_eq!(recording.rows().len(), 5);
    assert!(!recording.rows().iter().any(|r| r.title == "Sample Power"));

    let mut db = example();
    db.demo = false;
    db.captures.push(Capture::recorded("Noise", vec![500; 3]));
    db.captures.push(Capture::nec("Wrong remote", 0x11, 53));
    let mut p = Picker::new(db);
    pick(&mut p, "Start with Power")?;
    for title in ["Noise", "Wrong remote"] {
        pick(&mut p, title)?;
        assert_eq!(p.title(), "No match");
        assert!(p.back());
    }
    pick(&mut p, "Sample Power")?;
    for (row, title) in [
        ("Noise", "Press Vol +"),
        ("No such button", "Device type"),
        ("Skip question", "Device type"),
    ] {
        pick(&mut p, row)?;
        assert_eq!(p.title(), title);
        assert!(p.back());
    }
    pick(&mut p, "Wrong remote")?;
    assert_eq!(p.rows()[0].title, "Press not matched");
    assert!(p.back());
    for row in ["Sample Vol +", "TV", "Aster"] {
        pick(&mut p, row)?;
    }
    assert_eq!(p.title(), "Possible match");
    assert!(p.back());
    assert!(
        p.rows()
            .iter()
            .any(|r| r.title == "Aster" && matches!(r.action, Action::ChooseBrand(_)))
    );
    assert!(p.back());
    assert!(
        p.rows()
            .iter()
            .any(|r| r.title == "TV" && matches!(r.action, Action::ChooseGroup(_)))
    );
    pick(&mut p, "TV")?;
    pick(&mut p, "Aster")?;
    assert_eq!(p.title(), "Possible match");
    pick(&mut p, "Start again")?;
    assert!(!p.back());
    for row in ["Choose by brand", "Aster", "TV"] {
        pick(&mut p, row)?;
    }
    assert_eq!(p.title(), "Test suggested");
    pick(&mut p, "Skip test")?;
    assert!(p.back());
    assert_eq!(p.title(), "Test suggested");
    pick(&mut p, "See candidates")?;
    assert_eq!(p.rows()[0].title, "4 profiles  /  3 sets");
    pick(&mut p, "Filter by button")?;
    assert_eq!(p.rows().len(), 2);
    assert_eq!(p.rows()[0].note, "Listed in 2 of 3 sets");
    pick(&mut p, "Play")?;
    pick(&mut p, "Add a button")?;
    assert_eq!(p.rows().len(), 1);
    assert_eq!(p.rows()[0].note, "Listed in 1 of 2 sets");
    pick(&mut p, "Menu")?;
    assert_eq!(p.rows().len(), 4);
    assert_eq!(p.rows()[1].title, "Panel 100");
    pick(&mut p, "Panel 100")?;
    assert_eq!(p.rows()[2].title, "Play");
    assert_eq!(p.rows()[3].title, "Menu");
    assert_eq!(p.rows()[4].title, "Panel 100S");
    assert!(p.back());
    pick(&mut p, "Clear filters")?;
    assert_eq!(p.rows()[0].title, "4 profiles  /  3 sets");
    assert!(p.back());
    assert_eq!(p.rows()[0].title, "Play and Menu");
    for row in [
        "Start again",
        "Choose by brand",
        "Aster",
        "TV",
        "See candidates",
    ] {
        pick(&mut p, row)?;
    }
    assert_eq!(p.title(), "Candidates");
    Ok(())
}

fn survey_buttons(index: &Path) -> Result<()> {
    let mut db = Database::load(index)?;
    let mut groups = BTreeSet::new();
    let (mut eligible, mut single, mut pair) = (0, 0, 0);
    for id in 0..db.profiles() {
        let p = db.profile(id).unwrap();
        if p.group == 0 || !groups.insert((p.brand_id, p.group)) {
            continue;
        }
        db.match_group(id);
        let all = db.filter(&[]);
        if all.total < 2 {
            continue;
        }
        eligible += 1;
        if all.choices.is_empty() {
            continue;
        }
        single += 1;
        for (&first, &n) in &all.choices {
            if n < 2 {
                continue;
            }
            if db
                .filter(&[first])
                .choices
                .iter()
                .any(|(key, &count)| count < all.choices[key])
            {
                pair += 1;
                break;
            }
        }
    }
    println!(
        "{eligible} brand/type lists with multiple decoded sets, {single} narrowed by a button, {pair} narrowed further than either key alone"
    );
    Ok(())
}

fn questions(folder: &Path, file: &Path) -> Result<()> {
    let mut db = Database::build(folder)?;
    let source = (0..db.profiles())
        .find(|&id| Path::new(&db.profile(id).unwrap().path) == file)
        .ok_or("Choose an indexed .ir path relative to the catalog folder")?;
    let remote = db.profile(source).unwrap();
    let mut expected = BTreeSet::from([source]);
    if !remote.raw {
        for id in 0..db.profiles() {
            if db.profile(id).unwrap().set == remote.set {
                expected.insert(id);
            }
        }
    }
    db.demo = true;
    db.captures = Database::signals(&folder.join(file))?;
    db.captures.reverse();
    let mut p = Picker::new(db);
    pick(&mut p, "Start with Power")?;
    let mut answered = BTreeSet::new();
    loop {
        if p.title() == "No match"
            || p.rows()
                .first()
                .is_some_and(|r| r.title == "Press not matched")
        {
            return Err("Catalog press did not match".into());
        }
        let Some(i) = p.rows().iter().position(|row| match row.action {
            Action::Capture(_) => true,
            Action::ChooseGroup(group) => group == remote.group,
            Action::ChooseBrand(brand) => brand == remote.brand_id,
            _ => false,
        }) else {
            break;
        };
        if !answered.insert(p.title().to_owned()) {
            return Err("Picker repeated a question".into());
        }
        println!("{} -> {}", p.title(), p.rows()[i].title);
        assert!(p.choose(i));
    }
    if answered.is_empty() {
        return Err("No Power recording".into());
    }
    if p.rows().iter().any(|r| r.action == Action::Shortlist) {
        println!("{} -> See candidates", p.title());
        pick(&mut p, "See candidates")?;
    }
    if !p
        .rows()
        .iter()
        .any(|r| matches!(r.action, Action::Inspect(id) if expected.contains(&id)))
    {
        return Err("Shortlist lost the source handset or code set".into());
    }
    println!(
        "{} answer{}, {}",
        answered.len(),
        if answered.len() == 1 { "" } else { "s" },
        p.rows()[0].title
    );
    for r in p.rows() {
        if matches!(r.action, Action::Inspect(_)) {
            println!("{}  /  {}", r.title, r.note);
        }
    }
    Ok(())
}
fn survey(folder: &Path) -> Result<()> {
    let mut db = Database::build(folder)?;
    let r = db.report();
    println!(
        "{} files, {} indexed, {} decoded power, {} raw power only, {} missing power, {} universal",
        r.files,
        db.profiles(),
        r.decoded,
        r.raw,
        r.missing,
        r.universal
    );
    let mut summary = BTreeMap::new();
    for id in 0..db.profiles() {
        let p = db.profile(id).unwrap();
        let (n, raw, recovered) = summary.entry(p.brand).or_insert((0, 0, 0));
        *n += 1;
        if p.raw {
            *raw += 1;
        }
        for signal in Database::signals(&folder.join(p.path))? {
            if signal.power() && db.recover(&signal.timings).contains(&id) {
                *recovered += 1;
                break;
            }
        }
    }
    for (brand, (n, raw, recovered)) in summary {
        println!(
            "{brand}: {n} indexed, {raw} without decoded keys, {recovered} retained by at least one of their own power frames"
        );
    }
    Ok(())
}
fn run() -> Result<()> {
    exercise()?;
    let args = env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [] => Ok(()),
        [folder] => survey(Path::new(folder)),
        [flag, index] if flag == "--buttons" => survey_buttons(Path::new(index)),
        [flag, folder, file] if flag == "--questions" => {
            questions(Path::new(folder), Path::new(file))
        }
        _ => Err(
            "Usage: ir_picker_tests [FOLDER | --buttons INDEX.bin | --questions FOLDER PROFILE.ir]"
                .into(),
        ),
    }
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => {
            println!("Picker checks passed");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
