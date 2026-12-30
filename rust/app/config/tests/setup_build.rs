//! The compiler rejects malformed factory files before linking firmware.
#[path = "../build_support/setup.rs"]
mod setup;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

fn pages() -> BTreeMap<String, String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../src/defaults/pages/setup");
    let mut pages = BTreeMap::new();
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|s| s == "json") {
            pages.insert(
                path.file_stem().unwrap().to_str().unwrap().into(),
                fs::read_to_string(path).unwrap(),
            );
        }
    }
    pages
}

#[test]
fn all_screens_have_fixed_actions() {
    let mut source = pages();
    let mut rows: Value = serde_json::from_str(&source["menu"]).unwrap();
    rows[0]["label"] = json!("Local setup");
    rows[0]["center"] = json!([0, -52]);
    source.insert("menu".into(), rows.to_string());
    let data = setup::compile(&source).unwrap();
    assert!(data.contains("Local setup"));
    assert!(data.contains("Verify & install"));
    for name in ["menu", "login", "sharing", "details", "transfer", "failed"] {
        let mut changed = source.clone();
        let mut rows: Value = serde_json::from_str(&source[name]).unwrap();
        rows[0]["action"] = json!("approve");
        changed.insert(name.into(), rows.to_string());
        assert!(setup::compile(&changed).unwrap_err().contains("action"));
    }
    let mut review: Value = serde_json::from_str(&source["review"]).unwrap();
    review.as_array_mut().unwrap().remove(1);
    source.insert("review".into(), review.to_string());
    assert!(setup::compile(&source).unwrap_err().contains("cancel"));
}

#[test]
fn geometry_types_and_keys_are_checked_during_build() {
    let source = pages();
    for (field, value) in [
        ("center", json!([0, -15.5])),
        ("center", json!([true, 0])),
        ("size", json!([100])),
        ("label", json!("")),
        ("label", json!("x\ny")),
        ("label", json!("\u{1d11e}")),
        ("action", json!("usb")),
        ("extra", json!(null)),
    ] {
        let mut changed = source.clone();
        let mut rows: Value = serde_json::from_str(&source["menu"]).unwrap();
        rows[0][field] = value;
        changed.insert("menu".into(), rows.to_string());
        assert!(setup::compile(&changed).unwrap_err().contains("menu"));
    }
    let mut changed = source.clone();
    changed.insert("extra".into(), "[]".into());
    assert!(setup::compile(&changed).unwrap_err().contains("Unknown"));
    changed.remove("extra");
    changed.remove("failed");
    assert!(setup::compile(&changed).unwrap_err().contains("Missing"));
    changed = source.clone();
    changed.insert(
        "menu".into(),
        r#"[{"action":"lan","action":"room"}]"#.into(),
    );
    assert!(setup::compile(&changed).unwrap_err().contains("duplicate"));
    let mut rows: Value = serde_json::from_str(&source["details"]).unwrap();
    rows[0]["center"] = json!([0, 168]);
    changed = source;
    changed.insert("details".into(), rows.to_string());
    assert!(setup::compile(&changed).unwrap_err().contains("Back"));
}
