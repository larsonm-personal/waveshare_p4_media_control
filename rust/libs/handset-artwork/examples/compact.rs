use handset_artwork::{Button, Placement, Visibility, compact};

fn main() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="120" viewBox="0 0 80 120">
<rect id="key-start" y="10" width="50" height="20"/>
<rect id="key-extra" y="50" width="50" height="20"/>
<rect id="key-stop" y="90" width="50" height="20"/>
</svg>"#;
    let buttons = [
        Button {
            id: "start",
            top: 10,
            bottom: 30,
            visibility: Visibility::Fixed,
        },
        Button {
            id: "extra",
            top: 50,
            bottom: 70,
            visibility: Visibility::Hidden,
        },
        Button {
            id: "stop",
            top: 90,
            bottom: 110,
            visibility: Visibility::Visible,
        },
    ];
    let result = compact(svg, 80, 120, &buttons).unwrap().unwrap();
    assert_eq!(result.height, 80);
    assert_eq!(
        result.buttons,
        [
            Placement::Keep { shift: 0 },
            Placement::Hidden,
            Placement::Keep { shift: 40 },
        ]
    );
    assert!(result.svg.contains("translate(0 -40)"));
    println!("{}", result.svg);
}
