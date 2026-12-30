use bounded_json::{MAX_DEPTH, Options, parse, quoted};
use core::fmt;

#[test]
fn compact_and_indented_subtree() {
    let text = br#"{"outer":[{},{"a\u0000":"\b\f\n\r\t\"\\\u001a","b":1e2,"c":[true,false,null]}],"more":[]}"#;
    let mut bytes = [0; 128];
    let mut slots = [[0; 4]; 64];
    let tree = parse(text, &mut bytes, &mut slots, Options::default()).unwrap();
    let mut compact = String::new();
    tree.write_json(&mut compact, false).unwrap();
    assert_eq!(compact.as_bytes(), text);
    let mut pretty = String::new();
    tree.get("outer")
        .unwrap()
        .at(1)
        .unwrap()
        .write_json(&mut pretty, true)
        .unwrap();
    assert_eq!(
        pretty,
        r#"{
  "a\u0000": "\b\f\n\r\t\"\\\u001a",
  "b": 1e2,
  "c": [
    true,
    false,
    null
  ]
}"#
    );
    pretty.clear();
    quoted(&mut pretty, "\u{1d11e}\n/\u{e9}").unwrap();
    assert_eq!(pretty, "\"\u{1d11e}\\n/\u{e9}\"");
}

#[test]
fn selected_members_keep_nesting_and_numeric_spelling() {
    let text = br#"{"skip":0,"a\"b":{"skip":[1e-4,{}]},"omit":true,"c":-0}"#;
    let mut bytes = [0; 128];
    let mut slots = [[0; 4]; 64];
    let tree = parse(text, &mut bytes, &mut slots, Options::default()).unwrap();
    let pick = |name: &str| !matches!(name, "omit" | "skip");
    let mut out = String::new();
    tree.write_object(&mut out, false, pick).unwrap();
    assert_eq!(out, r#"{"a\"b":{"skip":[1e-4,{}]},"c":-0}"#);
    out.clear();
    tree.write_object(&mut out, true, pick).unwrap();
    assert_eq!(
        out,
        r#"{
  "a\"b": {
    "skip": [
      1e-4,
      {}
    ]
  },
  "c": -0
}"#
    );
    out.clear();
    tree.write_object(&mut out, true, |_| false).unwrap();
    assert!(
        tree.get("c")
            .unwrap()
            .write_object(&mut out, true, pick)
            .is_err()
    );
    assert_eq!(out, "{}");
}

#[test]
fn depth_boundary_and_short_sink() {
    let text = format!("{}0{}", "[".repeat(MAX_DEPTH), "]".repeat(MAX_DEPTH));
    let mut bytes = [0; 1];
    let mut slots = [[0; 4]; MAX_DEPTH + 1];
    let tree = parse(
        text.as_bytes(),
        &mut bytes,
        &mut slots,
        Options {
            comments: false,
            max_depth: MAX_DEPTH,
        },
    )
    .unwrap();
    let mut pretty = String::new();
    tree.write_json(&mut pretty, true).unwrap();
    assert!(pretty.contains(&format!("{}0", "  ".repeat(MAX_DEPTH))));
    struct Limited(usize);
    impl fmt::Write for Limited {
        fn write_str(&mut self, text: &str) -> fmt::Result {
            self.0 = self.0.checked_sub(text.len()).ok_or(fmt::Error)?;
            Ok(())
        }
    }
    assert!(
        tree.write_json(&mut Limited(pretty.len() - 1), true)
            .is_err()
    );
    tree.write_json(&mut Limited(pretty.len()), true).unwrap();
}
