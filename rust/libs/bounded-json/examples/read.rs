use bounded_json::{Options, Slot, parse};
fn main() {
    let mut bytes = [0; 48];
    let mut slots = [Slot::default(); 8];
    let options = Options {
        comments: true,
        ..Options::default()
    };
    let object = parse(
        br#"/* config */ {"channel":17,"active":true}"#,
        &mut bytes,
        &mut slots,
        options,
    )
    .unwrap();
    assert_eq!(object.get("channel").and_then(|v| v.integer()), Some(17));
    assert_eq!(object.get("active").and_then(|v| v.as_bool()), Some(true));
}
