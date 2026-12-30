use Visibility::{Fixed, Hidden, Visible};
use handset_artwork::{Button, Error, Placement, Visibility, compact};

fn drawing(content: &str) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="160" viewBox="0 0 100 160">{content}</svg>"#
    )
}

fn key(id: &str, top: i32, bottom: i32, visibility: Visibility) -> Button<'_> {
    Button {
        id,
        top,
        bottom,
        visibility,
    }
}

#[test]
fn a_rocker_keeps_the_two_rows_it_bridges() {
    let svg = drawing(r#"<g id="key-a"/><g id="key-b"/><g id="key-c"/>"#);
    let keys = [
        key("a", 10, 30, Hidden),
        key("b", 50, 70, Hidden),
        key("rocker", 20, 60, Fixed),
        key("c", 90, 110, Visible),
    ];
    let result = compact(&svg, 100, 160, &keys).unwrap().unwrap();
    assert_eq!(result.height, 160);
    assert_eq!(
        result.buttons,
        [
            Placement::Hidden,
            Placement::Hidden,
            Placement::Keep { shift: 0 },
            Placement::Keep { shift: 0 }
        ]
    );
    assert!(!result.svg.contains("key-a"));
    assert!(!result.svg.contains("key-b"));
    assert!(result.svg.contains("key-c"));
}

#[test]
fn every_gap_is_applied_once_in_original_button_order() {
    let svg =
        drawing(r#"<g id="key-a"/><g id="key-b"/><g id="key-c"/><g id="key-d"/><g id="key-e"/>"#);
    let result = compact(
        &svg,
        100,
        160,
        &[
            key("e", 130, 150, Visible),
            key("b", 40, 60, Hidden),
            key("c", 70, 90, Visible),
            key("a", 10, 30, Visible),
            key("d", 100, 120, Hidden),
        ],
    )
    .unwrap()
    .unwrap();
    assert_eq!(result.height, 100);
    assert_eq!(
        result.buttons,
        [
            Placement::Keep { shift: 60 },
            Placement::Hidden,
            Placement::Keep { shift: 30 },
            Placement::Keep { shift: 0 },
            Placement::Hidden,
        ]
    );
}

#[test]
fn a_custom_footer_keeps_the_original_drawing() {
    let svg = drawing(
        r#"<g id="case"/><g id="footer" transform="rotate(5)"><text y="140" font-size="8">Custom</text></g>"#,
    );
    assert!(
        compact(&svg, 100, 160, &[key("permanent", 5, 30, Fixed)])
            .unwrap()
            .is_none()
    );
}

#[test]
fn only_ordinary_single_line_footer_text_moves() {
    let svg =
        drawing(r#"<g id="case"/><g id="footer"><text y="140" font-size="8">A &amp; B</text></g>"#);
    let keys = [key("a", 10, 30, Fixed)];
    let first = compact(&svg, 100, 160, &keys).unwrap().unwrap();
    assert!(first.height < 160);
    assert!(first.svg.contains("A &amp; B"));
    assert!(
        compact(&first.svg, 100, first.height, &keys)
            .unwrap()
            .is_none()
    );
}

#[test]
fn ambiguous_or_missing_keys_fail_before_layout() {
    let svg = drawing(r#"<g id="key-a"/>"#);
    let a = key("a", 10, 30, Visible);
    assert_eq!(
        compact(&svg, 100, 160, &[a, a]).unwrap_err(),
        Error::ButtonId
    );
    assert_eq!(
        compact(&svg, 100, 160, &[key("b", 10, 30, Visible)]).unwrap_err(),
        Error::MissingKey("b".into())
    );
    assert_eq!(
        compact(&svg, 100, 160, &[key("a", 10, 160, Hidden)]).unwrap_err(),
        Error::Empty
    );
    assert_eq!(
        compact(&svg, 100, 160, &[key("a", 10, 161, Visible)]).unwrap_err(),
        Error::Span
    );
    assert_eq!(compact(&svg, 0, 160, &[a]).unwrap_err(), Error::Dimensions);
}

#[test]
fn nested_keys_and_foreign_content_are_rejected_even_without_changes() {
    for (data, expected) in [
        (r#"<g id="key-a"><g id="key-b"/></g>"#, Error::Key),
        (r#"<g id="key-a"/><path id="key-a"/>"#, Error::Key),
        (r#"<g xmlns="urn:other"/>"#, Error::Element),
        ("<g>", Error::InvalidSvg),
        (r#"<g href="file.svg"/>"#, Error::Attribute),
        (r#"<g fill="url(other)"/>"#, Error::Paint),
    ] {
        assert_eq!(
            compact(&drawing(data), 100, 160, &[key("a", 10, 20, Fixed)]).unwrap_err(),
            expected
        );
    }
}
