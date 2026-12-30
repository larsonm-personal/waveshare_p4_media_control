mod pack {
    include!(concat!(env!("OUT_DIR"), "/fixture.local.rs"));
}
use pack::{BUTTONS, HOME, find, home};

pub fn check() {
    assert_eq!(BUTTONS.len(), 3);
    assert!(find("other.unused").is_none() && find("unknown").is_none());
    let info = find("disc.info").unwrap();
    assert_eq!(
        (info.trial, info.carrier_hz, info.timings_us.len()),
        (1, 38000, 67)
    );
    assert_eq!(
        (info.source, info.revision, info.license),
        ("Example", "abc123", "Test only")
    );
    assert_eq!(
        (info.profile, info.key),
        ("Player/\"D\u{e9}monstration\"", "INFO")
    );
    assert_eq!(
        (info.warning, info.aliases),
        ("Check aliases", "DISPLAY / Info\\Menu")
    );
    let back = find("disc.back").unwrap();
    assert_eq!(
        (back.source, back.timings_us.len(), back.revision.len()),
        ("local", 99, 64)
    );
    for (slot, label, name) in [(0, "Menu", "disc.menu"), (3, "Back", "disc.back")] {
        let binding = home(slot).unwrap();
        assert_eq!(binding.label, label);
        assert!(std::ptr::eq(binding.button, find(name).unwrap()));
        #[cfg(target_os = "espidf")]
        {
            flash(std::ptr::from_ref(binding).cast());
            flash(binding.label.as_ptr());
        }
    }
    assert!(home(1).is_none() && home(2).is_none() && home(HOME.len()).is_none());
    for button in &BUTTONS {
        assert!(std::ptr::eq(button, find(button.name).unwrap()));
        assert_eq!(button.timings_us[1], -70000);
        assert_eq!(button.timings_us.last(), Some(&510));
        #[cfg(target_os = "espidf")]
        {
            flash(std::ptr::from_ref(button).cast());
            flash(button.timings_us.as_ptr().cast());
            flash(button.name.as_ptr());
        }
    }
}

#[cfg(feature = "ir-home")]
pub fn home_taps() {
    use puck_panel::{
        Area, Edge,
        lvgl::{Display, Runtime, Screen},
    };
    use puck_policy::model::{Face, Key};
    let runtime = Runtime::init();
    let screen = Screen::panel(&runtime, 466);
    let mut face = Face::default();
    for slot in 0..HOME.len() {
        if let Some(entry) = home(slot) {
            face.set_ir(slot, entry.label);
        }
    }
    // SAFETY: screen and runtime stay alive through the last touch and widget drop.
    let mut view = unsafe { Display::new(Area::FULL, None) };
    view.show(&face);
    screen.refresh();
    assert_ne!(screen.stats().bands, 0);
    for (x, y, key, name) in [
        (233, 55, Key::IrTop, "disc.menu"),
        (55, 233, Key::IrLeft, "disc.back"),
        (233, 411, Key::Scenes, ""),
    ] {
        let mut pressed = Key::None;
        for down in [true, false] {
            screen.send(x, y, down);
            while let Some((edge, p)) = view.widget.take() {
                let result = view.surface.pointer(edge, p);
                if result.key != Key::None {
                    assert_eq!(pressed, Key::None);
                    assert!(matches!(edge, Edge::Up | Edge::Down));
                    pressed = result.key;
                }
            }
        }
        assert_eq!(pressed, key);
        if let Some(slot) = pressed.ir_slot() {
            let entry = home(slot).unwrap();
            assert_eq!(face.pages.home.labels[slot], entry.label);
            assert!(std::ptr::eq(entry.button, find(name).unwrap()));
        }
    }
}

#[cfg(target_os = "espidf")]
fn flash(p: *const u8) {
    unsafe extern "C" {
        fn probe_in_drom(p: *const u8) -> bool;
    }
    // SAFETY: only classifies the address, never dereferences it.
    assert!(unsafe { probe_in_drom(p) });
}
#[cfg(target_os = "espidf")]
#[unsafe(no_mangle)]
pub extern "C" fn app_main() {
    unsafe extern "C" {
        fn esp_get_free_heap_size() -> u32;
    }
    // SAFETY: the read-only SDK query takes no arguments.
    let free = || unsafe { esp_get_free_heap_size() };
    let before = free();
    check();
    let after = free();
    let bytes: usize = BUTTONS.iter().map(|b| size_of_val(b.timings_us)).sum();
    println!(
        "IR pack: {bytes} timing bytes, {} table bytes, {} Home bytes, free heap {before} -> {after}",
        size_of_val(&BUTTONS),
        size_of_val(&HOME)
    );
    println!("IR pack checks passed");
}
