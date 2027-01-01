//! Infrared menu coverage runs against the interactive simulator.
use super::*;
use puck_desktop::infrared::Catalog;
#[cfg(feature = "beamhound")]
use puck_desktop::infrared::Guided;

fn navigation(rig: &mut Rig<'_>, cfg: &Arc<Config>) {
    let mut room = demo(cfg);
    let mut catalog = json!({"version":1,"source":"OpenInfrared","title":"IR remotes","items":[]});
    for i in 1..=6 {
        catalog["items"]
            .as_array_mut()
            .unwrap()
            .push(json!({"title":format!("Family {i}"),
            "items":[{"title":format!("Details for Family {i}")}]}));
    }
    catalog["items"][0] = json!({"title":"Missing index","offset":0});
    let browser = || Box::new(Catalog::read(&catalog).unwrap());
    room.browse(browser());
    let before = room.snapshot(0).face;
    assert!(before.view == View::Browser && before.list.last() == 2);
    room.press(Key::Row1, 0);
    assert!(room.snapshot(0).face.menu.rows[0].title == "Index unavailable");
    room.press(Key::Back, 0);
    rig.render(&room.snapshot(0));
    assert!(rig.display.touch(CX, CY - 90, true).dial_key() == Key::None);
    room.turn(-1, 1);
    rig.render(&room.snapshot(1));
    assert!(rig.display.touch(CX, CY - 90, false).dial_key() == Key::None); // Wheel moved the row under a finger.
    room.turn(-10, 2);
    rig.render(&room.snapshot(2));
    room.press(rig.key(CX, CY + 90), 3);
    let detail = room.snapshot(3).face;
    assert!(detail.menu.rows[0].title == "Details for Family 6" && detail.list.first == 0);
    rig.render(&room.snapshot(3));
    assert!(rig.key(CX, CY - 90) == Key::None && rig.key(CX, CY + 30) == Key::None);
    room.press(rig.key(CX, CY + 177), 4);
    assert!(room.snapshot(4).face.list.first == 2 && room.snapshot(4).face.volume == before.volume);
    room.press(Key::Back, 5);
    assert!(room.snapshot(5).face.view == View::Settings);
    rig.render(&room.snapshot(5));
    room.press(rig.key(CX, CY + 90), 6);
    assert!(
        room.snapshot(6).face.view == View::Browser
            && room.snapshot(6).face.active == before.active
    );
    let mut custom = cfg.as_ref().clone();
    let bindings = Arc::make_mut(&mut custom.pages.bindings);
    bindings.settings.sections.fill(Key::None);
    bindings.settings.sections[..2].copy_from_slice(&[Key::Remotes, Key::DisplayRows]);
    bindings.menus[MenuSource::Ir as usize].back = Key::CloseMenu;
    let mut nested = demo(&Arc::new(custom.clone()));
    nested.browse(browser());
    nested.press(Key::Row2, 1);
    rig.render(&nested.snapshot(1));
    let exit = rig.key(CX, CY + 177);
    assert!(exit == Key::CloseMenu);
    nested.press(exit, 2);
    rig.render(&nested.snapshot(2));
    let open = rig.key(CX, CY - 90);
    assert!(open == Key::Remotes);
    nested.press(open, 3);
    assert!(nested.snapshot(3).face.menu.title == before.menu.title);
    Arc::make_mut(&mut custom.pages.bindings).menus[MenuSource::Ir as usize].select = false;
    let mut labels = demo(&Arc::new(custom));
    labels.browse(browser());
    rig.render(&labels.snapshot(0));
    assert!(rig.key(CX, CY - 30) == Key::None);
    assert!(rig.key(CX, CY + 177) == Key::CloseMenu);
}

struct MenuDriver<'a, 'b> {
    rig: &'a mut Rig<'b>,
    room: Dial,
    now: u64,
    taps: u32,
    detents: u32,
}
impl<'a, 'b> MenuDriver<'a, 'b> {
    fn new(
        rig: &'a mut Rig<'b>,
        cfg: &Arc<Config>,
        browser: impl puck_sim::Browser + 'static,
    ) -> Self {
        let mut room = demo(cfg);
        room.browse(Box::new(browser));
        room.refresh(0);
        Self {
            rig,
            room,
            now: 0,
            taps: 0,
            detents: 0,
        }
    }
    fn capture(&mut self, name: &str) {
        self.rig.capture(&self.room.snapshot(self.now), name);
    }
    fn tap(&mut self, y: i32) {
        self.rig.render(&self.room.snapshot(self.now));
        let key = self.rig.key(CX, CY + y);
        assert_ne!(key, Key::None, "{} at {y}", self.room.face.menu.title);
        self.now += 1;
        self.taps += 1;
        self.room.press(key, self.now);
    }
    fn turn(&mut self, steps: i32) {
        self.now += 1;
        self.detents += steps.unsigned_abs();
        self.room.turn(steps, self.now);
    }
    fn back(&mut self, n: usize) {
        for _ in 0..n {
            self.tap(177);
        }
    }
    fn choose(&mut self, title: &str) {
        loop {
            let face = &self.room.face;
            if let Some(i) = face.menu.rows.iter().position(|row| row.title == title) {
                self.tap(-90 + i as i32 * 60);
                return;
            }
            let first = face.list.first;
            assert!(
                first < face.list.last(),
                "Missing {title} under {}",
                face.menu.title
            );
            self.turn(-1);
            assert!(self.room.face.list.first > first, "menu did not scroll");
        }
    }
    #[cfg(feature = "beamhound")]
    fn browse(&mut self, brand: &str, kind: &str) {
        self.candidates(brand, kind);
        self.choose("Filter by button");
    }
    #[cfg(feature = "beamhound")]
    fn candidates(&mut self, brand: &str, kind: &str) {
        self.choose("Choose by brand");
        self.choose(&brand[..1]);
        self.choose(brand);
        self.choose(kind);
        if self.room.face.menu.title == "Test suggested" {
            self.choose("See candidates");
        }
    }
}

// A repeatable lower bound for a careful, one-direction search. Use the
// same four visible rows and LVGL touch targets for both paths. Never send.
#[cfg(feature = "beamhound")]
impl MenuDriver<'_, '_> {
    fn inspect_keys(&mut self, keys: [&str; 2]) -> Vec<String> {
        let mut hits = Vec::new();
        let count = self.room.face.list.count;
        for row in 0..count {
            if row >= self.room.face.list.first + ListWindow::VISIBLE {
                self.turn(-1);
            }
            let window = self.room.face.list;
            let slot = row - window.first;
            let item = &self.room.face.menu.rows[slot];
            if !item.opens
                || matches!(
                    item.title.as_str(),
                    "Filter by button" | "Clear filters" | "Start again"
                )
                || item.note.ends_with("Raw Power only")
            {
                continue;
            }
            let model = item.title.clone();
            self.tap(-90 + slot as i32 * 60);
            assert_eq!(self.room.face.menu.title, "Profile preview");
            assert_eq!(self.room.face.menu.rows[1].title, "Candidate only");
            let mut seen = [false; 2];
            loop {
                let rows = &self.room.face.menu.rows;
                for item in rows {
                    if item.note == "Indexed button" {
                        for (key, found) in keys.iter().zip(&mut seen) {
                            *found |= item.title == *key;
                        }
                    }
                }
                if seen == [true, true] {
                    hits.push(model.clone());
                    break;
                }
                if self.room.face.list.first == self.room.face.list.last() {
                    break;
                }
                self.turn(-1);
            }
            self.back(1);
            assert_eq!(self.room.face.list, window, "Lost place after {model}");
            assert_eq!(self.room.face.menu.rows[slot].title, model);
        }
        hits
    }

    fn travel(&mut self, brand: &str, kind: &str, keys: [&str; 2], expected: usize) {
        let volume = self.room.face.volume.clone();
        self.candidates(brand, kind);
        let common = (self.detents, self.taps);
        self.detents = 0;
        self.taps = 0;
        let all = self.inspect_keys(keys);
        let browse = (self.detents, self.taps);
        self.choose("Start again");
        self.candidates(brand, kind);
        self.detents = 0;
        self.taps = 0;
        self.choose("Filter by button");
        self.choose(keys[0]);
        self.choose("Add a button");
        self.choose(keys[1]);
        let filter = (self.detents, self.taps);
        let filtered = self.inspect_keys(keys);
        assert_eq!(filtered.len(), expected);
        assert_eq!(all, filtered);
        // All remaining scroll must be on the results list, with no
        // extra detents needed inside any filtered profile.
        assert_eq!(self.detents - filter.0, self.room.face.list.last() as u32);
        assert!(self.detents < browse.0 && self.taps < browse.1);
        assert_eq!(self.room.face.volume, volume);
        println!(
            "{brand} travel (detents, taps) to list {common:?}, browse {browse:?}, filter {filter:?}, filter and check ({}, {}), {expected} sets",
            self.detents, self.taps
        );
    }
}

#[cfg(feature = "beamhound")]
fn first_recording(rig: &mut Rig<'_>, cfg: &Arc<Config>) {
    let scope = scratch("ir");
    let root = &scope.0;
    let db = root.join("db");
    let mailbox = root.join("presses.json");
    fs::create_dir_all(db.join("TVs/Example")).unwrap();
    fs::write(db.join("TVs/Example/Sample.ir"),
        "Filetype: IR signals file\nVersion: 1\n#\nname: Power\ntype: raw\nfrequency: 38000\ndata: 9000 4500 560\n").unwrap();
    fs::write(&mailbox, br#"{"version":1,"commands":{}}"#).unwrap();
    let guided = Guided::load(Some(&db), Some(mailbox.clone())).unwrap();
    let mut menu = MenuDriver::new(rig, cfg, guided);
    menu.choose("Start with Power");
    assert!(menu.room.face.list.count == 1);
    fs::write(
        &mailbox,
        br#"{"version":1,"commands":{"Press 1":{"timings_us":[9000,-4500,560]}}}"#,
    )
    .unwrap();
    menu.choose("Refresh presses");
    assert!(menu.room.face.list.count == 2 && menu.room.face.menu.rows[1].opens);
    menu.choose("Press 1");
    assert!(menu.room.face.menu.title != "Power press");
    menu.tap(177);
    assert!(menu.room.face.menu.title == "Power press" && menu.room.face.list.count == 2);
    menu.tap(177);
    assert!(menu.room.face.menu.title == "Identify remote");
}
#[cfg(feature = "beamhound")]
fn guided(rig: &mut Rig<'_>, cfg: &Arc<Config>) {
    let mut menu = MenuDriver::new(rig, cfg, Guided::load(None, None).unwrap());
    let before = menu.room.face.clone();
    menu.capture("picker-start");
    menu.choose("Start with Power");
    menu.choose("Sample Power");
    assert!(menu.room.face.menu.title == "Press Vol +");
    menu.capture("picker-press");
    menu.choose("No such button");
    assert!(menu.room.face.menu.title != "Press Vol +");
    menu.tap(177);
    menu.choose("Sample Vol +");
    assert!(menu.room.face.menu.title == "Device type");
    menu.capture("picker-category");
    menu.choose("TV");
    assert!(menu.room.face.menu.title == "Which brand?");
    menu.capture("picker-brand");
    menu.choose("Aster");
    assert!(menu.room.face.menu.rows[0].title == "2 profiles  /  1 set");
    menu.capture("picker-match");
    assert!(menu.rig.key(CX, CY - 90) == Key::None);
    menu.choose("Panel 100");
    assert!(menu.room.face.menu.rows[2].title == "Panel 100S");
    menu.capture("picker-profile");
    menu.turn(-8);
    assert!(
        menu.room.face.list.first == menu.room.face.list.last() && menu.room.face.list.first > 0
    );
    menu.tap(177);
    menu.tap(177);
    menu.choose("Birch");
    assert!(menu.room.face.menu.rows[0].title == "1 profile  /  1 set");
    menu.choose("Start again");
    menu.choose("Choose by brand");
    menu.choose("Aster");
    menu.choose("TV");
    assert!(menu.room.face.menu.title == "Test suggested");
    menu.capture("picker-test");
    menu.choose("See candidates");
    assert!(menu.room.face.menu.title == "Candidates");
    menu.choose("Filter by button");
    assert!(menu.room.face.menu.rows[0].note == "Listed in 2 of 3 sets");
    menu.capture("picker-buttons");
    menu.choose("Play");
    assert!(menu.room.face.menu.rows[0].title == "Play");
    menu.capture("picker-filter");
    menu.choose("Add a button");
    menu.choose("Menu");
    assert!(menu.room.face.menu.rows[0].title == "Play and Menu");
    assert!(menu.room.face.menu.rows[1].title == "Panel 100");
    menu.capture("picker-pair");
    menu.tap(177);
    assert!(menu.room.face.menu.title == "Second button");
    menu.tap(177);
    assert!(menu.room.face.menu.rows[0].title == "Play");
    menu.choose("Clear filters");
    assert!(menu.room.face.menu.rows[0].title == "4 profiles  /  3 sets");
    assert!(before.volume == menu.room.face.volume && before.active == menu.room.face.active);
}

#[cfg(feature = "beamhound")]
fn indexed(rig: &mut Rig<'_>, cfg: &Arc<Config>, path: &Path) {
    for (brand, category, keys, count) in [
        ("Panasonic", "Disc player / VCR", ["Menu", "Next"], 3),
        ("Denon", "AV receiver / amp", ["Menu", "Info"], 1),
        ("LG", "TV", ["Home", "Info"], 5),
    ] {
        let mut trial = MenuDriver::new(rig, cfg, Guided::load(Some(path), None).unwrap());
        trial.travel(brand, category, keys, count);
    }
    let mut menu = MenuDriver::new(rig, cfg, Guided::load(Some(path), None).unwrap());
    menu.browse("Panasonic", "Disc player / VCR");
    menu.choose("Menu");
    assert!(menu.room.face.menu.rows[0].note == "10 of 12 sets  /  Unverified");
    menu.choose("Add a button");
    menu.choose("Next");
    assert!(menu.room.face.menu.rows[0].note == "3 of 12 sets  /  Unverified");
    menu.capture("picker-panasonic");
    menu.tap(177);
    assert!(menu.room.face.list.first > 0);
    menu.tap(177);
    menu.choose("Start again");
    menu.browse("Denon", "AV receiver / amp");
    menu.choose("Menu");
    menu.choose("Add a button");
    menu.choose("Info");
    assert!(menu.room.face.menu.rows[0].note == "1 of 5 sets  /  Unverified");
    assert!(menu.room.face.menu.rows[1].title == "Denon 143 kk 8 143 7979");
    menu.capture("picker-denon");
    menu.choose("Clear filters");
    assert!(menu.room.face.menu.rows[0].title == "10 profiles");
    assert!(menu.room.face.menu.rows[1].note == "Excludes raw-only profiles");
    menu.choose("Start again");
    menu.browse("LG", "TV");
    menu.choose("Home");
    assert!(menu.room.face.menu.rows[0].note == "14 of 29 sets  /  Unverified");
    menu.choose("Add a button");
    menu.choose("Info");
    assert!(menu.room.face.menu.rows[0].note == "5 of 29 sets  /  Unverified");
}

fn generated_catalog(rig: &mut Rig<'_>, cfg: &Arc<Config>, path: &Path) {
    let mut menu = MenuDriver::new(rig, cfg, Catalog::load(path).unwrap());
    menu.capture("ir-remotes");
    menu.choose("Denon AVR");
    menu.capture("ir-profiles");
    menu.choose("DNK-04-01");
    menu.capture("ir-groups");
    menu.choose("Power");
    menu.choose("POWER ON");
    assert!(menu.room.face.menu.rows[1].title == "Check 44-bit frame");
    menu.capture("ir-denon");
    menu.back(3);
    menu.choose("Find by function");
    menu.capture("ir-functions");
    menu.choose("Inputs and presets");
    menu.choose("INPUT...");
    menu.choose("INPUT B...");
    menu.capture("ir-inputs");
    menu.choose("INPUT BD");
    assert!(
        menu.room.face.menu.rows[0].note == "DNK-04-01"
            && menu.room.face.menu.rows[1].title == "Check 44-bit frame"
    );
    menu.back(6);

    menu.choose("Panasonic disc");
    menu.choose("Find by function");
    menu.choose("Info and menus");
    menu.choose("TOP MENU...");
    menu.choose("TOP MENU/DIRECT NAV");
    assert!(menu.room.face.menu.rows[0].note == "PAN-B0-00");
    menu.back(2);
    assert!(menu.room.face.list.first > 0 && menu.room.face.menu.rows[3].title == "TOP MENU...");
    menu.back(3);

    menu.choose("LG TV");
    menu.choose("Find by function");
    menu.choose("Power on / off");
    assert!(menu.room.face.list.count == 2 && menu.room.face.menu.rows[0].title == "POWER OFF");
    assert!(menu.room.face.menu.rows[1].title == "POWER ON");
    menu.back(1);
    menu.choose("Toggle or unclear");
    menu.choose("power_on");
    assert!(menu.room.face.menu.rows[1].title == "Power toggle alias");
    assert!(menu.room.face.menu.rows[3].title == "POWER TOGGLE");
    menu.capture("ir-alias");
    menu.back(4);

    menu.choose("Browse by brand");
    menu.choose("AV Receiver");
    menu.choose("D");
    menu.choose("Brand missing?");
    assert!(!menu.room.face.menu.rows[0].opens);
    menu.back(1);
    menu.turn(100);
    menu.choose("Denon");
    menu.capture("ir-brand");
    menu.choose("DNK-04-01");
    menu.choose("Power");
    menu.choose("POWER OFF");
    menu.back(7);
    menu.choose("Recent buttons");
    menu.capture("ir-recent");
    assert!(menu.room.face.list.count == 4 && menu.room.face.menu.rows[3].title == "INPUT BD");
    menu.choose("POWER OFF"); // Retained after unloading the brand page.
    assert!(menu.room.face.menu.rows[0].note == "DNK-04-01");
    menu.back(1);
    menu.choose("INPUT BD");
    menu.back(2);
    menu.choose("Recent buttons");
    assert!(
        menu.room.face.menu.rows[0].title == "INPUT BD"
            && menu.room.face.menu.rows[1].title == "POWER OFF"
    );
    assert!(menu.room.face.menu.rows[3].title == "TOP MENU/DIRECT NAV");
    menu.back(1);

    menu.choose("Match examples");
    menu.capture("ir-examples");
    menu.choose("Denon keys");
    assert!(
        menu.room.face.menu.rows[0].title == "Candidate only" && !menu.room.face.menu.rows[0].opens
    );
    menu.choose("DNK-04-01");
    assert!(
        menu.room.face.menu.rows[0].note == "INFO / OSD"
            && menu.room.face.menu.rows[1].note == "RETURN / BACK"
    );
    menu.capture("ir-match");
    menu.choose("Button A / 8 us");
    menu.choose("INFO / OSD");
    assert!(menu.room.face.menu.rows[1].title == "Check 44-bit frame");
    menu.back(4);
    menu.choose("Shared LG keys");
    assert!(menu.room.face.menu.rows[0].title == "Tied families");
    assert!(
        menu.room.face.menu.rows[1].title == "LG_32LF650V"
            && menu.room.face.menu.rows[2].title == "NEC-04"
    );
    menu.capture("ir-tie");
    menu.choose("NEC-04");
    menu.choose("Button A / 8 us");
    assert!(
        menu.room.face.menu.rows[0].title == "INFO"
            && menu.room.face.menu.rows[1].title == "INFORMATION"
    );
    menu.back(3);
    menu.choose("Mixed families");
    assert!(menu.room.face.menu.rows[0].title == "No match" && menu.room.face.list.count == 2);
    menu.capture("ir-mixed");
    menu.choose("Press details");
    assert!(
        menu.room.face.menu.rows[1].title == "A1   91 timings"
            && !menu.room.face.menu.rows[1].opens
    );
    menu.capture("ir-evidence");
    menu.back(3);
    menu.choose("Trial examples");
    menu.capture("ir-trials");
    menu.choose("3. Back");
    assert!(
        menu.room.face.menu.rows[0].title == "Wrong effect"
            && menu.room.face.menu.rows[0].note == "Setup menu opened"
    );
    assert!(!menu.room.face.menu.rows[0].opens && !menu.room.face.menu.rows[2].opens);
    menu.capture("ir-outcome");
    menu.rig.display.touch(CX, CY - 90, true);
    assert!(menu.rig.display.touch(CX, CY - 90, false).dial_key() == Key::None);
    menu.choose("Button details");
    assert!(menu.room.face.menu.rows[2].note == "demo.back" && !menu.room.face.menu.rows[2].opens);
    menu.back(3);
    menu.choose("Update examples");
    assert!(
        menu.room.face.menu.rows[0].note == "New alias"
            && menu.room.face.menu.rows[3].note == "Unchanged"
    );
    menu.capture("ir-updates");
    menu.choose("demo.power");
    assert!(
        menu.room.face.menu.rows[0].note == "POWER TOGGLE" && !menu.room.face.menu.rows[0].opens
    );
    assert!(menu.room.face.menu.rows[1].title == "Same signal");
    menu.capture("ir-update-alias");
    menu.back(1);
    menu.choose("demo.menu");
    assert!(menu.room.face.menu.rows[0].note == "Timings");
    menu.back(1);
    menu.choose("demo.info");
    assert!(
        menu.room.face.menu.rows[0].title == "Old signal now"
            && menu.room.face.menu.rows[0].note == "DISPLAY"
    );
    menu.back(3);
    menu.capture("ir-settings");
    assert!(menu.room.face.view == View::Settings);
    assert!(menu.room.face.volume == "-32.0" && menu.room.face.active == Scene::Shield);
}

pub fn check(rig: &mut Rig<'_>, cfg: &Arc<Config>, args: &[&str]) -> Result<()> {
    navigation(rig, cfg);
    #[cfg(feature = "beamhound")]
    {
        guided(rig, cfg);
        first_recording(rig, cfg);
    }
    match args {
        [] => (),
        ["--ir-catalog", path] => generated_catalog(rig, cfg, Path::new(path)),
        #[cfg(feature = "beamhound")]
        ["--ir-picker", path] => indexed(rig, cfg, Path::new(path)),
        _ => return Err("Expected --ir-catalog FILE or --ir-picker INDEX".into()),
    }
    Ok(())
}
