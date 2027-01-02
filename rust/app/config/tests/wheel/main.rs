//! Public settings can arrive as USB files or a Webmin section. Apply
//! changes only after all links and derived controls have been validated.
use puck_config::{
    Edit, Installed, LocalEdit,
    files::{self, factory, render},
    local, pages, validation,
};
use puck_dial::model::Key;
use puck_policy::documents::{FILES, MAX_FILE, MAX_RECORD, Section, Writer};
use serde_json::{Value, json};

fn file(name: &str) -> usize {
    FILES.iter().position(|item| item.name == name).unwrap()
}

#[track_caller]
fn invalid(files: &[String], name: &str, text: &str, reason: &str) {
    let mut input = files.to_vec();
    input[file(name)] = text.into();
    let error = Installed::read(&input).unwrap_err();
    assert!(
        error.contains(reason),
        "{name} expected {reason}, got {error}"
    );
}

#[test]
fn every_live_file_and_template_round_trips_and_has_a_bound() {
    assert_eq!(FILES.len(), 23);
    let stock = &factory().wheel;
    let live = render(stock, false).unwrap();
    let templates = render(stock, true).unwrap();
    for files in [&live, &templates] {
        let installed = Installed::read(files).unwrap();
        assert_eq!(&installed.wheel, stock);
    }
    for (i, entry) in FILES.iter().enumerate() {
        assert!(live[i].starts_with("//"));
        assert!(templates[i].contains(entry.name));
        invalid(&live, entry.name, "{", entry.name);
        invalid(&live, entry.name, &" ".repeat(MAX_FILE + 1), "large");
    }
    assert_ne!(file("pages/scenes.jsonc"), file("scenes.jsonc"));
    invalid(
        &live,
        "pages/home.jsonc",
        r#"{"top":"dance"}"#,
        "pages.home.top",
    );
    invalid(
        &live,
        "pages/menu_ir.jsonc",
        &templates[file("pages/menu_pairing.jsonc")],
        "",
    );
}

#[test]
fn page_display_and_ceiling_changes_match_a_full_export_without_reload() {
    let installed = factory();
    let mut changed = (*installed.wheel).clone();
    let mut policy = installed.model.policy;
    policy.elapsed = !policy.elapsed;
    let cases = [
        Edit::local(
            installed,
            &LocalEdit {
                display: Some(policy),
                ..Default::default()
            },
        )
        .unwrap(),
        {
            changed["pages"]["home"]["center"] = json!("pause");
            Edit::pages(installed, &changed["pages"].to_string(), 1, 1).unwrap()
        },
        {
            changed["volume_ceiling_db"] = json!(-39.5);
            Edit::new(installed, &changed).unwrap()
        },
    ];
    let before = render(&installed.wheel, false).unwrap();
    for edit in cases {
        assert!(!edit.reload && !edit.writes.is_empty());
        let after = render(&edit.next.wheel, false).unwrap();
        for (i, file) in FILES.iter().enumerate() {
            let expected = (before[i] != after[i]).then_some(&after[i]);
            assert_eq!(edit.writes.get(file.name), expected, "{}", file.name);
        }
    }
}

#[test]
fn local_display_updates_match_reviewed_files_and_check_the_whole_candidate() {
    let base = factory();
    let mut settings = base.model.policy;
    settings.dark_after = 120_000;
    settings.show_video = !settings.show_video;
    let edit = |source: &Installed, display| {
        Edit::local(
            source,
            &LocalEdit {
                display: Some(display),
                ..Default::default()
            },
        )
    };
    let changed = edit(base, settings).unwrap();
    let reviewed = Edit::new(base, &changed.next.wheel).unwrap();
    assert_eq!(changed.writes, reviewed.writes);
    assert!(!changed.reload);
    assert_eq!(
        changed.next.wheel["display"]["theme"],
        base.wheel["display"]["theme"]
    );
    let repeated = edit(&changed.next, settings).unwrap();
    assert!(repeated.writes.is_empty() && !repeated.reload);
    assert_eq!(repeated.next.wheel, changed.next.wheel);

    settings.dark_after = 0;
    assert!(edit(base, settings).is_err());
    settings.dark_after = 120_000;
    let mut incomplete = base.clone();
    std::sync::Arc::make_mut(&mut incomplete.wheel)["pages"]
        .as_object_mut()
        .unwrap()
        .remove("home");
    assert!(edit(&incomplete, settings).is_err());

    // One extra timeout digit takes the combined record over the limit
    // even though the display file alone fits easily.
    let mut full = base.clone();
    let wheel = std::sync::Arc::make_mut(&mut full.wheel);
    wheel["display"]["dark_after_seconds"] = json!(60);
    wheel["scenes"][0]["label"] = json!("");
    let room = MAX_RECORD - wheel.to_string().len();
    wheel["scenes"][0]["label"] = json!("x".repeat(room));
    assert_eq!(wheel.to_string().len(), MAX_RECORD);
    settings.show_video = base.model.policy.show_video;
    assert_eq!(
        edit(&full, settings).err().as_deref(),
        Some("Settings file too large.")
    );
}

#[test]
fn combined_edits_keep_the_original_model_and_only_dirty_the_changed_files() {
    let original = factory();
    let mut input = (*original.wheel).clone();
    input["pages"]["home"]["center"] = json!("pause");
    input["pages"]["keypad"]["keyboard"] = json!("off");
    assert_eq!(input["display"]["remote_min_button_px"], 58);
    input["display"]["remote_min_button_px"] = json!(72);
    input["display"]["theme"]["colors"]["accent"] = json!("#FF7799");
    input["scenes"][0]["id"] = json!("movie");
    input["scenes"][0]["label"] = json!("Movie // /* A */");
    input["demo"]["initial_scene"] = json!("movie");
    let mut copied = render(&input, true).unwrap();
    copied[0].insert_str(0, "\u{feff}/* Edited */\r\n");
    let saved = Installed::read(&copied).unwrap();
    let model = &saved.model;
    assert_eq!(model.initial, 1);
    assert_eq!(model.targets[1].label, "Movie // /* A */");
    assert_eq!(model.policy.remote_min_button_px, 72);
    assert_eq!(model.policy.theme.accent, 0xff7799);
    assert!(!model.pages.bindings.follow_player);
    assert_eq!(model.pages.bindings.home.center, Key::PauseOnly);
    assert_eq!(
        files::changes(&original.wheel, &saved.wheel, 7, 7).unwrap(),
        "display, pages, scenes, room"
    );

    let proposal = Edit::new(original, &input).unwrap();
    assert_eq!(proposal.next.wheel, saved.wheel);
    assert!(
        proposal.reload && proposal.matches(&original.wheel) && !proposal.matches(&saved.wheel)
    );
    let old = render(&original.wheel, false).unwrap();
    let new = render(&saved.wheel, false).unwrap();
    for (i, entry) in FILES.iter().enumerate() {
        assert_eq!(
            proposal.writes.get(entry.name),
            (old[i] != new[i]).then_some(&new[i])
        );
    }
    let repeated = Edit::new(&saved, &input).unwrap();
    assert!(!repeated.reload && repeated.writes.is_empty());

    let frozen = saved.wheel.to_string();
    let mut doc = saved.wheel["pages"].clone();
    doc["home"]["center"] = json!("play");
    let text = doc.to_string();
    let draft = saved.preview_pages(&text, 11, 11).unwrap();
    let edited = Edit::pages(&saved, &text, 11, 11).unwrap();
    assert_eq!(draft.write(), edited.next.wheel["pages"]);
    assert_eq!(edited.next.model.targets[1].id, "movie");
    assert_eq!(edited.next.model.policy.remote_min_button_px, 72);
    assert_eq!(edited.next.model.pages.bindings.home.center, Key::PlayOnly);
    assert!(!edited.reload && edited.matches(&saved.wheel));
    assert_eq!(
        edited.writes.keys().copied().collect::<Vec<_>>(),
        ["pages/home.jsonc"]
    );
    assert_eq!(
        saved.with_section("pages", &text, 11, 11).unwrap().wheel,
        edited.next.wheel
    );
    doc["home"]["center"] = json!("dance");
    for (bad, expected) in [(text, 12), (doc.to_string(), 11)] {
        assert!(saved.preview_pages(&bad, 11, expected).is_err());
        assert!(Edit::pages(&saved, &bad, 11, expected).is_err());
        assert!(saved.with_section("pages", &bad, 11, expected).is_err());
    }
    assert_eq!(saved.wheel.to_string(), frozen);
    assert_eq!(saved.model.pages.bindings.home.center, Key::PauseOnly);

    let defaults = render(&original.wheel, true).unwrap();
    let home = file("pages/home.jsonc");
    copied[home] = defaults[home].clone();
    let partial = Installed::read(&copied).unwrap();
    assert_eq!(
        partial.wheel["pages"]["home"],
        original.wheel["pages"]["home"]
    );
    assert_eq!(partial.wheel["pages"]["keypad"]["keyboard"], "off");
    assert_eq!(partial.wheel["scenes"][0]["id"], "movie");
    invalid(&copied, "scenes.jsonc", &defaults[file("scenes.jsonc")], "");
    invalid(
        &copied,
        "display.jsonc",
        r#"{"volume_ring":true,"volume_ring":false}"#,
        "",
    );
    invalid(
        &copied,
        "room.jsonc",
        r#"{"version":4,"home_assistant":{"token":"private"}}"#,
        "",
    );
    invalid(&copied, "room.jsonc", r#"{"version":4,"wifi":{}}"#, "");
}

#[test]
fn compare_the_whole_revision_and_check_sizes_before_parsing() {
    let stock = &factory().wheel;
    let base = 0x123456789;
    for (name, part) in files::split((**stock).clone()).as_object().unwrap() {
        let mut input = part.to_string();
        let limit = if name == "pages" {
            MAX_RECORD
        } else {
            MAX_FILE
        };
        input.push_str(&" ".repeat(limit - input.len()));
        assert_eq!(
            files::replace(stock, name, &input, base, base).unwrap(),
            **stock
        );
        input.push(' ');
        assert!(files::replace(stock, name, &input, base, base).is_err());
        assert!(
            files::replace(stock, name, "[", base, base as u32 as u64)
                .unwrap_err()
                .contains("changed")
        );
    }
    let mut next = (**stock).clone();
    next["volume_ceiling_db"] = json!(-34.5);
    next["display"]["show_video"] = json!(!stock["display"]["show_video"].as_bool().unwrap());
    assert_eq!(
        files::changes(stock, &next, base, base).unwrap(),
        "display, room"
    );
    assert!(files::changes(stock, &next, base, base + 1).is_err());
}

#[test]
fn replacement_owns_only_the_edited_section_and_discards_omissions() {
    let base = json!({"version":4,"display":{},"pages":{"a":1,"b":2},"scenes":[0,1],"demo":{}});
    let room = files::replace(&base, "room", r#"{"version":4}"#, 12, 12).unwrap();
    assert_eq!(
        room,
        json!({"display":{},"pages":{"a":1,"b":2},"scenes":[0,1],"version":4})
    );
    for extra in ["setup", "wifi", "pages"] {
        let mut bad = json!({"version":4});
        bad[extra] = json!({});
        assert!(files::replace(&base, "room", &bad.to_string(), 12, 12).is_err());
    }
    assert!(files::replace(&base, "other", "{}", 12, 12).is_err());
    assert!(files::replace(&base, "pages", r#"{"a":1,"a":2}"#, 12, 12).is_err());
    assert!(files::replace(&json!({"version":4}), "pages", "{}", 12, 12).is_err());

    // Check the combined record, even when the patch fits in isolation.
    let empty = files::replace(&base, "pages", r#"{"label":""}"#, 12, 12).unwrap();
    let exact = MAX_RECORD - empty.to_string().len();
    for length in [exact, exact + 1] {
        let edit = json!({"label": "a".repeat(length)}).to_string();
        assert!(edit.len() < MAX_RECORD);
        let next = files::replace(&base, "pages", &edit, 12, 12);
        assert_eq!(next.is_ok(), length == exact);
    }
    assert_eq!(base["pages"]["a"], 1);
    assert!(base.get("demo").is_some());
}

#[test]
fn single_section_validation_reports_the_same_error_as_installation() {
    for (part, path, value, accepted) in [
        ("display", "/show_video", json!(1), false),
        ("display", "/remote_min_button_px", json!(466), true),
        ("display", "/remote_min_button_px", json!(467), false),
        ("display", "/dark_after_seconds", json!(0), false),
        ("display", "/deep_sleep_after_minutes", json!(1441), false),
        ("display", "/dark_after_seconds", json!(3600), true),
        ("display", "/theme/fonts/readout", json!(48.0), false),
        ("display", "/theme/fonts/scene", json!(26), false),
        ("display", "/theme/colors/button", json!("#a0F310"), true),
        ("display", "/theme/colors/text", json!("#333"), false),
        ("display", "/theme/colors/other", json!("#123456"), false),
        ("display", "/theme/button_radius", json!(28), false),
        ("display", "/theme/progress_height", json!(1), false),
        ("display", "/unknown", json!(false), false),
        ("room", "/wifi", json!({}), false),
        ("room", "/scene_worker/timeout_ms", json!(124), false),
        ("room", "/scene_worker/max_attempts", json!(20), true),
        ("room", "/scene_worker/max_attempts", json!(21), false),
        ("room", "/volume_ceiling_db", json!(-79.5), true),
        ("room", "/volume_ceiling_db", json!(-80), false),
        ("room", "/volume_ceiling_db", json!(-40.25), false),
        ("room", "/volume_ceiling_db", json!("-40"), false),
        ("room", "/demo/volume/max_db", json!(-80), false),
        ("room", "/demo/volume/min_db", json!(-42.25), false),
        ("room", "/demo/volume/max_db", json!(-1.5), true),
    ] {
        let mut input = files::split((*factory().wheel).clone())[part].take();
        let (parent, field) = path.rsplit_once('/').unwrap();
        input.pointer_mut(parent).unwrap()[field] = value;
        let whole = factory().with_section(part, &input.to_string(), 9, 9);
        let section = if part == "display" {
            Section::Display
        } else {
            Section::Room
        };
        let check = validation::check(section, &input);
        assert_eq!(
            whole.is_ok(),
            accepted,
            "{part}{path} {:?}",
            whole.as_ref().err()
        );
        assert_eq!(whole.err(), check.err(), "{part}{path}");
    }
}

#[test]
fn compact_input_can_expand_to_several_complete_files() {
    let mut wheel = (*factory().wheel).clone();
    let digits = |count| Value::Array((0..count).map(|i| json!(i % 10)).collect());
    for (key, child) in wheel["pages"].as_object_mut().unwrap() {
        if key == "menus" {
            for menu in child.as_array_mut().unwrap() {
                *menu = json!({"source":menu["source"]});
            }
        } else {
            *child = json!({});
        }
    }
    for entry in &FILES[3..9] {
        wheel["pages"][entry.key] = digits(1024);
    }
    assert!(wheel.to_string().len() <= MAX_RECORD);
    let wide = render(&wheel, false).unwrap();
    assert!(wide.iter().map(String::len).sum::<usize>() > 4 * MAX_FILE);
    for text in &wide[3..9] {
        assert_eq!(local(text, true).unwrap(), digits(1024));
    }
    let mut bad = wheel.clone();
    bad["pages"]["menus"][0]["source"] = json!("invalid");
    assert!(render(&bad, false).is_err());
    bad = wheel.clone();
    bad["private_account"] = json!("local only");
    assert!(render(&bad, false).is_err());
    for entry in &FILES[3..9] {
        wheel["pages"][entry.key] = json!({});
    }
    wheel["pages"]["menus"][0]["large"] = json!("a".repeat(MAX_FILE));
    assert!(wheel.to_string().len() <= MAX_RECORD);
    assert!(render(&wheel, false).is_err());
    let encode = |i, doc: &Value| {
        validation::inspect(doc, |v| {
            let mut bytes = vec![0; MAX_FILE];
            let mut w = Writer::new(&mut bytes);
            let result = w.render(i, v, false);
            validation::validate(&w, result)?;
            Ok(w.written().to_vec())
        })
    };
    let expanded = digits(1600);
    let compact = encode(3, &expanded).unwrap();
    assert_eq!(local(&compact, true).unwrap(), expanded);
    assert!(encode(0, &expanded).is_err());
    assert!(encode(3, &json!("x".repeat(MAX_FILE))).is_err());
}

#[test]
fn editor_choices_reflect_the_installed_schema() {
    let choices = pages::choices(&[], &[]);
    let pages = &factory().wheel["pages"];
    assert_eq!(choices["settings"]["rows"], pages["settings"]["rows"]);
    assert_eq!(
        choices["home"]["center"],
        json!(["play/pause", "play", "pause", "none"])
    );
    assert_eq!(
        choices["scenes"]["top"],
        json!([pages["scenes"]["top"], pages["scenes"]["bottom"]])
    );
    assert_eq!(
        choices["keypad"]["keyboard"],
        json!(["follow player", "off"])
    );
}

fn defaults() -> Value {
    factory().wheel["pages"].clone()
}

#[track_caller]
fn verify(doc: &Value) -> Installed {
    let saved = factory()
        .with_section("pages", &doc.to_string(), 1, 1)
        .unwrap();
    assert_eq!(saved.wheel["pages"], *doc);
    let usb = Installed::read(&render(&saved.wheel, false).unwrap()).unwrap();
    assert_eq!(saved.wheel, usb.wheel);
    assert_eq!(saved.model.pages, usb.model.pages);
    saved
}

#[track_caller]
fn reject(source: &Installed, doc: &Value, path: &str) {
    let text = doc.to_string();
    let error = source.with_section("pages", &text, 1, 1).unwrap_err();
    assert!(error.contains(path), "expected {path}, got {error}");
    assert!(
        source.preview_pages(&text, 1, 1).is_err(),
        "preview accepted {path}"
    );
    assert!(
        Edit::pages(source, &text, 1, 1).is_err(),
        "save accepted {path}"
    );
}

fn swap(doc: &mut Value, a: &str, b: &str) {
    let old = doc[a].take();
    doc[a] = doc[b].take();
    doc[b] = old;
}

// Field patches below use null to delete a field.
fn patch(doc: &mut Value, changes: &Value) {
    if let Some(fields) = changes.as_object() {
        for (name, value) in fields {
            if value.is_null() {
                if let Some(map) = doc.as_object_mut() {
                    map.remove(name);
                }
            } else {
                patch(&mut doc[name], value);
            }
        }
    } else {
        doc.clone_from(changes);
    }
}

#[track_caller]
fn invalid_options(doc: &Value, page: &str, changes: Value) {
    for change in changes.as_array().unwrap() {
        let mut draft = doc.clone();
        patch(&mut draft[page], change);
        reject(factory(), &draft, &format!("pages.{page}"));
    }
}

mod controls;
mod handsets;
mod layout;
mod properties;
