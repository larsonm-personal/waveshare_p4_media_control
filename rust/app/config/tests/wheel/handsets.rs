use super::*;
use puck_config::Button;

#[test]
fn picker_opens_by_role_and_keeps_a_way_back() {
    let mut pages = defaults();
    assert_eq!(
        pages["home"]["full_remote"],
        json!({"action":"page.open","page":"handsets"})
    );
    let shield = pages["handsets"]["bottom_right"].clone();
    pages["home"]["full_remote"] = shield.clone();
    pages["shortcuts"] =
        json!([{"key":"h","mods":["ctrl"],"bind":{"action":"handset.open","role":"tv"}}]);
    let picker = &mut pages["handsets"];
    picker["roles"]["shield"] = json!({"label":"Streamer","icon":"video"});
    picker["captions"]["back"] = json!("Done");
    picker["top_left"] = shield.clone();
    picker["bottom_left"] = json!("none");
    picker["bottom_right"] = json!("none");
    picker["regions"]["top_left"]["angle"] = json!([180, 0]);
    picker["regions"]["top_right"]["angle"] = json!([0, 180]);
    let saved = verify(&pages);
    let b = &saved.model.pages.bindings;
    assert_eq!(b.full_remote, Key::ShieldHandset);
    assert_eq!(b.handsets.tiles[0], Key::ShieldHandset);
    assert_eq!(b.layout.handsets.back, "Done");

    for (field, value) in [
        ("center", json!("none")),
        ("center", json!("mute")),
        ("center", shield),
        ("top_left", pages["handsets"]["top_right"].clone()),
        (
            "top_left",
            json!({"action":"handset.open","role":"unknown"}),
        ),
        (
            "top_left",
            json!({"action":"handset.open","role":"tv","key":"home"}),
        ),
        ("roles", json!({"tv":{"label":"LG","icon":"unknown"}})),
        ("regions", json!({"top_right":{"angle":[0,290]}})),
    ] {
        let mut doc = pages.clone();
        doc["handsets"][field] = value;
        reject(factory(), &doc, "pages.handsets");
    }
    pages["home"]["full_remote"]["role"] = json!("missing");
    reject(factory(), &pages, "pages.home.full_remote.role");
}

#[test]
fn handset_buttons_have_the_same_rules_on_home_and_keyboard() {
    let mut pages = defaults();
    let heart = json!({"action":"handset.press","role":"tv","button":"heart"});
    pages["home"]["right"] = heart.clone();
    pages["shortcuts"] = json!([{"key":"h","mods":["ctrl"],"bind":heart}]);
    let saved = verify(&pages);
    let model = &saved.model.pages;
    assert_eq!(model.bindings.home.ring[1], Key::EquipmentRight);
    assert_eq!(
        model.buttons[1],
        Button::Handset {
            role: "tv",
            button: "heart".into()
        }
    );
    assert_eq!(model.buttons[1], model.shortcuts[0].bind);
    let mut invalid = pages.clone();
    invalid["home"]["center"] = heart.clone();
    reject(factory(), &invalid, "pages.home.center");
    for edit in json!([{"role":"lg"},{"button":""},{"button":"Home"},
                                             {"button":1},{"button":"a/b"},{"x":3},{"button":null}])
    .as_array()
    .unwrap()
    {
        let mut bad = heart.clone();
        patch(&mut bad, edit);
        let mut draft = pages.clone();
        draft["home"]["right"] = bad.clone();
        reject(factory(), &draft, "pages.home.right");
        draft["home"]["right"] = heart.clone();
        draft["shortcuts"][0]["bind"] = bad;
        reject(factory(), &draft, "pages.shortcuts");
    }
}

#[test]
fn viewer_actions_can_swap_without_moving_out_of_reach() {
    let mut pages = defaults();
    let viewer = &mut pages["handset"];
    swap(viewer, "left", "right");
    viewer["captions"]["back"] = json!("Done");
    viewer["regions"]["header_height"] = json!(120);
    viewer["regions"]["track"] = json!({"center":[-200,0],"size":[10,180]});
    let saved = verify(&pages);
    let b = &saved.model.pages.bindings;
    assert_eq!(b.handset.left, Key::HandsetZoom);
    assert_eq!(b.handset.right, Key::PageBack);
    assert_eq!(b.layout.handset.back, "Done");
    assert_eq!(b.layout.handset.header_height, 120);
    assert_eq!(b.layout.handset.track.0, -200);
    invalid_options(
        &pages,
        "handset",
        json!([
            {"right":null}, {"right":"none"}, {"right":{"action":"handset.zoom"}},
            {"left":{"action":"page.back"}}, {"left":{"action":"player.home"}},
            {"regions":{"left":{"center":[90,-156]}}}, {"regions":{"header_height":90}},
            {"regions":{"track":{"center":[0,0]}}}, {"regions":{"track":{"size":[8,300]}}},
            {"regions":{"feedback":{"center":[0,-120]}}}, {"regions":{"feedback":{"center":[-80,0]}}},
            {"readouts":{"title":[50,-156,90]}}, {"regions":{"unknown":0}}
        ]),
    );
}

#[test]
fn bank_header_and_slots_must_agree() {
    use puck_policy::documents::assets::{BANK, HEADER, slots};
    let mut bytes = vec![0; HEADER + 7];
    bytes[4..8].copy_from_slice(b"RMT2");
    bytes[..4].copy_from_slice(&27u32.to_le_bytes());
    bytes[12..16].copy_from_slice(&7u32.to_le_bytes());
    bytes[HEADER..].copy_from_slice(b"payload");
    let [receiver, tv, disc, shield] = slots(&bytes).unwrap();
    assert!(receiver.is_empty() && disc.is_empty() && shield.is_empty());
    assert_eq!(tv, b"payload");
    for length in 0..HEADER {
        assert!(slots(&bytes[..length]).is_err());
    }
    for (offset, length) in [(12, 8u32), (12, 6), (12, 4), (12, u32::MAX), (0, 3), (4, 0)] {
        let mut bad = bytes.clone();
        bad[offset..offset + 4].copy_from_slice(&length.to_le_bytes());
        assert!(slots(&bad).is_err());
    }
    let mut large = bytes.clone();
    large.resize(BANK + 1, 0);
    large[..4].copy_from_slice(&((BANK - 3) as u32).to_le_bytes());
    large[12..16].copy_from_slice(&((BANK + 1 - HEADER) as u32).to_le_bytes());
    assert!(slots(&large).is_err());
    bytes.truncate(HEADER);
    bytes[0] = 20;
    bytes[12] = 0;
    assert!(slots(&bytes).unwrap().iter().all(|s| s.is_empty()));
}
