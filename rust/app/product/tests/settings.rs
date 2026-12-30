//! Exercise the same settings projections used by Webmin, FAT and the device.
use puck_config::{local, settings};
use puck_webmin::Style;
use serde_json::json;

#[test]
fn css_and_dial_use_the_same_theme_including_explicit_zeroes() {
    let example = include_str!("../../../../display.example.json");
    let display = &local(example, false).unwrap()["display"];
    let theme = settings::display(display, false).unwrap().theme;
    let css = Style::from(theme).css();
    let doc = settings::theme(theme);
    assert_eq!(doc, display["theme"]);
    for (name, value) in doc["colors"].as_object().unwrap() {
        let key = match name.as_str() {
            "text" => "fg",
            "secondary" => "dim",
            "border" => "line",
            "on_accent" => "on-accent",
            other => other,
        };
        let rgb = value.as_str().unwrap();
        assert!(css.contains(&format!("--{key}:{rgb};")));
    }
    for (name, value) in doc["fonts"].as_object().unwrap() {
        assert!(css.contains(&format!("--{name}:{value}px;")));
    }
    assert!(css.contains(&format!("--radius:{}px;", theme.button_radius)));
    assert!(css.contains(&format!("--meter:{}px;", theme.progress_height)));

    let custom = json!({"theme":{"colors":{"button":"#000000"},"button_radius":0}});
    let sparse = Style::from(settings::display(&custom, false).unwrap().theme);
    let defaults = Style::from(puck_dial::model::Theme::default());
    assert_eq!(sparse.button, 0);
    assert!(sparse.css().contains("--radius:0px;"));
    assert_eq!(sparse.background, defaults.background);
    assert_eq!(sparse.dial.accent, defaults.dial.accent);
}
