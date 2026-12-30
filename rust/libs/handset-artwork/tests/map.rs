#![cfg(feature = "map")]

use handset_artwork::map::{prepare, selected_art};
use serde_json::{Value, json};

const SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="60" height="100" viewBox="0 0 60 100"><polygon id="key-first"/><text>Top</text><g id="key-ok"><path transform="rotate(10)"/></g></svg>"#;

fn buttons() -> Value {
    json!({
        "image":{"width":60,"height":100,"source":"sample"},
        "buttons":[
            {"id":"first","tags":["extra"],"polygon":[[5,5],[50,5],[50,25]]},
            {"id":"ok","tags":["main"],"polygon":[[5,65],[5,45],[45,45]],"label":"Select"}
        ]
    })
}

#[test]
fn hidden_key_and_caption_leave_the_same_gap_in_both_outputs() {
    let mut data = buttons();
    let mut svg = SVG.to_string();
    assert!(prepare(&mut data, &mut svg, &json!(["extra"])).unwrap());
    assert_eq!(
        data["image"],
        json!({"width":60,"height":60,"source":"sample"})
    );
    assert_eq!(
        data["buttons"],
        json!([{"id":"ok","tags":["main"],"polygon":[[5,25],[5,5],[45,5]],"label":"Select"}])
    );
    assert!(!svg.contains("Top"));
    assert!(!svg.contains("key-first"));
    assert!(svg.contains("translate(0 -40) rotate(10)"));
    let old = (data.clone(), svg.clone());
    assert!(!prepare(&mut data, &mut svg, &json!(["extra"])).unwrap());
    assert_eq!((data, svg), old);
}

#[test]
fn invalid_last_vertex_leaves_every_input_unchanged() {
    for bad in [
        json!(null),
        json!({"x":0,"y":50}),
        json!([0]),
        json!([0, 40, 1]),
        json!([61, 40]),
        json!([0, -1]),
        json!([0, "55"]),
    ] {
        let mut original = buttons();
        original["buttons"][1]["polygon"][2] = bad;
        let mut doc = original.clone();
        let mut svg = SVG.to_string();
        assert!(selected_art(&mut doc, &mut svg, &[true, false]).is_err());
        assert_eq!(doc, original);
        assert_eq!(svg, SVG);
    }
}

#[test]
fn a_fixed_button_cannot_be_hidden_by_a_stale_selection() {
    let mut doc = buttons();
    doc["buttons"][0]["tags"] = json!([]);
    let original = doc.clone();
    let mut svg = SVG.to_string();
    for hide in [&[true, false][..], &[true], &[]] {
        assert!(selected_art(&mut doc, &mut svg, hide).is_err());
        assert_eq!(doc, original);
        assert_eq!(svg, SVG);
    }
}
