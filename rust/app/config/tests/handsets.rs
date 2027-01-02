use handset_artwork::map::prepare;
use json_values::{Json, JsonExt, json};
use puck_config::{
    handsets::{self, *},
    local,
    settings::choices,
};
use puck_policy::bindings::TAGS;
use std::{fs, path::Path};
use touch_regions::Projection;

fn sample() -> Json {
    local(r#"{
        // A U and a center button, plus a rocker
        "version":1,"id":"pad","device":"tv","revision":1,"name":"Sample",
        "image":{"file":"face.svg","width":100,"height":100,"source":"Test",
            "sha256":"0000000000000000000000000000000000000000000000000000000000000000"},
        "buttons":[
            {"id":"up","label":"Up","polygon":[[0,0],[60,0],[60,60],[50,60],[50,12],[10,12],[10,60],[0,60]],
                "action":{"action":"remote.key","key":"up"}},
            {"id":"ok","label":"OK","polygon":[[12,14],[48,14],[48,60],[12,60]],
                "action":{"action":"remote.key","key":"select"}},
            {"id":"plus","label":"Louder","polygon":[[70,0],[100,0],[100,50],[70,50]],
                "action":{"action":"remote.key","key":"volume_up"}},
            {"id":"minus","label":"Quieter","polygon":[[70,50],[100,50],[100,100],[70,100]],
                "unavailable":"No assignment"}
        ]
    }"#,true).unwrap()
}

fn change(doc: &Json, changes: Json) {
    for (path, value) in changes.fields() {
        let mut bad = doc.clone();
        let (at, field) = path.rsplit_once('/').unwrap();
        bad.pointer_mut(at).unwrap()[field] = value.clone();
        assert!(handsets::parse(&bad).is_err(), "{path} accepted");
    }
}
#[test]
fn schema_and_polygons() {
    let doc = sample();
    change(
        &doc,
        json!({
            "/version":2,"/revision":0,"/device":"other","/buttons/0/id":"ok",
            "/image/file":"face.png","/image/width":0,"/image/sha256":"broken",
            "/buttons/0/action/key":"top_menu","/buttons/1/action/action":"script",
            "/buttons/0/action/url":"host","/buttons/1/unavailable":"also set",
            "/buttons/3/unavailable":"","/buttons/3/host":"private"
        }),
    );
    assert!(local(r#"{"a":1,"a":2}"#, true).is_err());
    let mut bad = doc.clone();
    for invalid in json!([
        [[12, 14], [12, 20]],
        [[12, 14], [12, 20], [12, 21]],
        [[12, 14], [12, 20], [12, 20], [20, 14]],
        [[12, 14], [50, 60], [50, 14], [12, 60]],
        [[12, 14], [12, 20], [12, 18], [25, 20], [22, 14]],
        [[-1, 0], [20, 0], [10, 5]],
        [[12, 14.1], [12, 20], [15, 16]],
        [[12, 14], [101, 14], [12, 60]],
        [[12, 14], [12, 101], [15, 16]],
        [[2, 2], [2, 8], [8, 8]],
        [[40, 25], [65, 25], [65, 30], [40, 30]],
        [[70, 25], [85, 50], [100, 25], [85, 0]]
    ])
    .entries()
    .iter()
    .chain([&doc["buttons"][0]["polygon"]])
    {
        bad["buttons"][1]["polygon"] = invalid.clone();
        assert!(handsets::parse(&bad).is_err(), "{invalid}");
        assert!(handsets::installed(bad.to_string().as_bytes()).is_err());
    }
    bad["buttons"][1]["polygon"] = json!([[10, 12], [10, 60], [50, 60], [50, 12]]);
    assert_eq!(handsets::parse(&bad).unwrap().hit(10., 39.), None);
}

#[test]
fn guarded_commands() {
    let mut doc = sample();
    doc["ip"] = json!({"protocol":"lg_webos"});
    doc["ir"] =
        json!({"database":"OpenInfrared","revision":"a".repeat(40),"profile":"TV/LG/NEC-04"});
    let ok = &mut doc["buttons"][1];
    ok.as_object_mut().unwrap().remove("action");
    ok["ip"] = json!({"command":"ENTER"});
    ok["ir"] = json!({"button":"OK","profile":"TV/LG/Example"});
    let p = handsets::parse(&doc).unwrap();
    assert_eq!(
        (p.buttons[1].action, p.buttons[1].value.as_str()),
        (Action::Key, "select")
    );
    change(
        &doc,
        json!({"/ip/protocol":"android_tv",
        "/buttons/1/ip/command":"DPAD_CENTER",
        "/buttons/1/ip/url":"elsewhere",
        "/buttons/1/action":{"action":"remote.ir"},
        "/buttons/1/unavailable":"disabled",
        "/ir/database":"unknown",
        "/ir/revision":"latest",
        "/ir/profile":"TV/../Escape",
        "/buttons/1/ir/profile":"/TV/LG",
        "/buttons/1/ir/button":"",
        "/buttons/1/ir/revision":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        "/buttons/1/ir/uncertainty":"",
        "/buttons/1/ir/allowed":true,
        "/buttons/2/ir_allowed":true}),
    );
    change(
        &doc,
        json!({"/buttons/1/ip/command":"POWER","/buttons/1/ir/uncertainty":true}),
    );
    doc["buttons"][2]["ir"] = json!({"button":"LOUDER"});
    doc["buttons"][3]["ir"] = json!({"button":"QUIETER","uncertainty":"From an earlier handset."});
    let mut preview = doc.clone();
    describe(&mut preview).unwrap();
    for i in 1..=3 {
        assert_eq!(preview["buttons"][i]["ir_allowed"], i == 1);
    }
    for name in ["ip", "ir"] {
        let mut bad = doc.clone();
        bad.as_object_mut().unwrap().remove(name);
        assert!(handsets::parse(&bad).is_err());
    }
    let mut choice = json!({"profile":"pad","revision":1,"mode":"ip_first",
        "ir":{"destination":"infrared.closet","device":"TV","commands":{"ok":"verified","plus":"verified","minus":"verified"}}});
    let mut installed = doc.clone();
    bind(&mut installed, "tv", &choice, false).unwrap();
    assert!(!installed.contains("ir") && !installed.contains("ip"));
    assert!(
        installed["buttons"]
            .entries()
            .iter()
            .all(|b| !b.contains("ir") && !b.contains("ip") && !b.contains("ir_allowed"))
    );
    assert_eq!(
        handsets::installed(installed.to_string().as_bytes())
            .unwrap()
            .buttons[1]
            .value,
        "select"
    );
    choice["overrides"]["ok"] = json!({"unavailable":"disabled"});
    for preview in [true, false] {
        let mut copy = doc.clone();
        bind(&mut copy, "tv", &choice, preview).unwrap();
        let b = &copy["buttons"][1];
        assert!(!b.contains("ip") && !b.contains("ir") && !b.contains("ir_allowed"));
        assert_eq!(b["unavailable"], "disabled");
        if !preview {
            assert_eq!(
                handsets::parse(&copy).unwrap().buttons[1].action,
                Action::Unavailable
            );
        }
    }
}

#[test]
fn selection_and_emitter() {
    let mut choice = json!({"profile":"pad","revision":1,"mode":"ip_first",
        "ir":{"destination":"remote.wardrobe","device":"TV","commands":{"minus":"Quieter"}},
        "overrides":{"minus":{"action":{"action":"remote.key","key":"volume_down"}},"ok":{"unavailable":"Unassigned"}}});
    let verify = |selection: &Json| choices(&json!({ "tv": selection }), None);
    verify(&choice).unwrap();
    let mut doc = sample();
    bind(&mut doc, "tv", &choice, false).unwrap();
    let p = handsets::parse(&doc).unwrap();
    assert_eq!(p.buttons[1].action, Action::Unavailable);
    assert_eq!(p.buttons[3].value, "volume_down");
    assert!(bind(&mut sample(), "disc", &choice, false).is_err());
    for (path,value) in json!({"/ir/commands/absent":"Unknown","/overrides/absent":{"unavailable":"Unknown"},"/revision":2,"/profile":"other"}).fields(){
        let mut bad=choice.clone();let (at,k)=path.rsplit_once('/').unwrap();
        bad.pointer_mut(at).unwrap()[k]=value.clone();assert!(bind(&mut sample(),"tv",&bad,false).is_err());
    }
    choice["mode"] = json!("ir_only");
    choice["ir"]["destination"] = json!("infrared.closet");
    for tags in [json!([]), json!(["app_shortcut", "voice"])] {
        choice["hide_tags"] = tags;
        verify(&choice).unwrap();
    }
    for field in [
        "/hide_tags",
        "/mode",
        "/ir/destination",
        "/ir/device",
        "/ir/commands/minus",
    ] {
        let mut bad = choice.clone();
        *bad.pointer_mut(field).unwrap() = json!("script/invalid");
        assert!(verify(&bad).is_err(), "{field}");
    }
    choice.as_object_mut().unwrap().remove("ir");
    assert!(verify(&choice).is_err());
}

#[test]
fn role_commands() {
    let selected = |role: &str, action: &Json| {
        choices(
            &json!({ (role): {
                "profile": "pad",
                "revision": 1,
                "mode": "ip_first",
                "ir": {
                    "destination": "remote.closet",
                    "device": "Fixture",
                    "commands": { "up": "Up" }
                },
                "overrides": { "up": { "action": action } }
            } }),
            None,
        )
    };
    let check = |device: &str, action: &Json| {
        let mut doc = sample();
        doc["device"] = json!(device);
        doc["buttons"][0]["action"] = action.clone();
        handsets::parse(&doc).map(|p| p.buttons[0].clone())
    };
    for (name, kind, value) in [
        ("tv.input", Action::TvInput, "HDMI_2"),
        ("receiver.input", Action::ReceiverInput, "BD"),
    ] {
        let action = json!({"action":name,"value":value});
        let b = check("receiver", &action).unwrap();
        assert_eq!((b.action, b.value.as_str()), (kind, value));
        for device in Device::ALL {
            selected(device.role(), &action).unwrap();
        }
    }
    assert!(check("tv", &json!({"action":"tv.input","value":"Living room"})).is_err());
    for key in ["wheel_up", "wheel_down", "tv_cc"] {
        let action = json!({"action":"remote.key","key":key});
        check("tv", &action).unwrap();
        assert!(check("receiver", &action).is_err());
    }
    for key in [
        "captions_toggle",
        "subtitles_on",
        "subtitles_off",
        "KEYCODE_MENU",
        "power",
    ] {
        let action = json!({"action":"remote.key","key":key});
        assert_eq!(
            selected("shield", &action).is_ok(),
            key == "captions_toggle"
        );
        if key == "captions_toggle" {
            assert!(selected("tv", &action).is_err());
        }
    }
    for (name, kind, k, values) in [
        (
            "receiver.volume",
            Action::ReceiverVolume,
            "key",
            &["volume_up", "volume_down", "mute"][..],
        ),
        (
            "receiver.compression",
            Action::ReceiverCompression,
            "value",
            &["off", "low", "medium", "high", "auto"][..],
        ),
    ] {
        for value in values {
            let mut action = json!({ "action": name, (k): value });
            selected("shield", &action).unwrap();
            let b = check("tv", &action).unwrap();
            assert_eq!((b.action, b.value.as_str()), (kind, *value));
            action.set("zone", 2);
            assert!(selected("shield", &action).is_err());
        }
    }
    for action in json!([{"action":"receiver.input","value":"BD","zone":2},{"action":"receiver.volume","key":"power"},{"action":"receiver.compression","value":"toggle"}]).entries(){
        assert!(selected("shield",action).is_err());
    }
    for value in ["HDMI_2", "TV;echo", "power"] {
        assert!(selected("shield", &json!({"action":"receiver.input","value":value})).is_err());
    }
}
#[test]
fn visibility() {
    let source = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100" viewBox="0 0 100 100">
        <g id="key-up"><path/><text>Top</text></g>
        <polygon id="key-ok"/><text>Center</text>
        <g id="key-plus"/><g id="key-minus"/></svg>"#;
    let mut doc = sample();
    doc["buttons"][0]["tags"] = json!(["voice", "app_shortcut"]);
    doc["buttons"][1]["tags"] = json!(["color_key"]);
    let mut choice = json!({"profile":"pad","revision":1,"hide_tags":["voice","color_key"],"overrides":{"up":{"unavailable":"Disabled"}}});
    let mut copy = doc.clone();
    let mut svg = source.to_owned();
    let mask = bind(&mut copy, "tv", &choice, false).unwrap();
    assert_eq!(mask, [true, true, false, false]);
    assert!(prepare(&mut copy, &mut svg, &choice["hide_tags"]).unwrap());
    let p = handsets::parse(&copy).unwrap();
    assert_eq!(p.buttons.len(), 2);
    assert_eq!(p.hit(20., 20.), None);
    assert!(!svg.contains("Top") && !svg.contains("Center") && svg.contains("key-plus"));
    for bad in [
        json!("voice"),
        json!(["typo"]),
        json!(["voice", "voice"]),
        json!([4]),
    ] {
        doc["buttons"][0]["tags"] = bad.clone();
        assert!(handsets::parse(&doc).is_err());
        choice["hide_tags"] = bad;
        assert!(choices(&json!({ "tv": choice }), None).is_err());
    }
    for b in doc["buttons"].as_array_mut().unwrap() {
        b["tags"] = json!(["voice"]);
    }
    assert!(prepare(&mut doc, &mut source.to_string(), &json!(["voice"])).is_err());
    assert!(prepare(&mut doc, &mut source.replace("key-up", "other"), &json!([])).is_err());
}

// Independent reference using nonzero winding. Edges are open.
fn hit(p: &Profile, x: f64, y: f64) -> Option<usize> {
    for i in 0..p.buttons.len() {
        let poly = p.polygon(i);
        let mut turns = 0;
        let mut a = *poly.last().unwrap();
        for &b in poly {
            let (ax, ay, bx, by) = (a.x as f64, a.y as f64, b.x as f64, b.y as f64);
            let cross = (bx - ax) * (y - ay) - (by - ay) * (x - ax);
            if cross == 0. && (x - ax) * (x - bx) <= 0. && (y - ay) * (y - by) <= 0. {
                return None;
            }
            if ay <= y && by > y && cross > 0. {
                turns += 1;
            }
            if ay > y && by <= y && cross < 0. {
                turns -= 1;
            }
            a = b;
        }
        if turns != 0 {
            return Some(i);
        }
    }
    None
}

fn compare(p: &Profile, stock: bool) {
    let point = |x, y| assert_eq!(p.hit(x, y), hit(p, x, y), "{} tap {x} {y}", p.id);
    let mut bounds = Bounds {
        left: p.image.width,
        right: 0,
        top: p.image.height,
        bottom: 0,
        smallest_span: p.image.width,
    };
    for i in 0..p.buttons.len() {
        let poly = p.polygon(i);
        let (mut x, mut y) = (0., 0.);
        let (mut lo, mut hi) = (poly[0], poly[0]);
        for &v in poly {
            lo.x = lo.x.min(v.x);
            lo.y = lo.y.min(v.y);
            hi.x = hi.x.max(v.x);
            hi.y = hi.y.max(v.y);
            point(v.x as f64, v.y as f64);
            x += v.x as f64;
            y += v.y as f64;
        }
        bounds.left = bounds.left.min(lo.x);
        bounds.right = bounds.right.max(hi.x);
        bounds.top = bounds.top.min(lo.y);
        bounds.bottom = bounds.bottom.max(hi.y);
        bounds.smallest_span = bounds.smallest_span.min(hi.x - lo.x).min(hi.y - lo.y);
        let n = poly.len() as f64;
        point(x / n, y / n);
        if stock {
            assert_eq!(p.hit(x / n, y / n), Some(i));
        }
        let (a, b) = (poly[0], poly[1]);
        point((a.x + b.x) as f64 * 0.5, (a.y + b.y) as f64 * 0.5);
        point(a.x as f64 + 0.125, a.y as f64 + 0.375);
        for pixels in [466, 699, 932] {
            let proj = Projection::new(Point { x: -173, y: -2134 }, p.image.width, pixels).unwrap();
            let ratio = pixels as f64 / p.image.width as f64;
            proj.outline(poly, |out, _| {
                assert_eq!(poly.len(), out.len());
                for (v, t) in poly.iter().zip(out) {
                    assert_eq!(t.x, -173 + (v.x as f64 * ratio).round() as i32);
                    assert_eq!(t.y, -2134 + (v.y as f64 * ratio).round() as i32);
                }
            })
            .unwrap();
        }
    }
    assert_eq!(p.bounds(), bounds);
    for i in 0..50 {
        point(
            ((i * 461 % 53) * p.image.width) as f64 / 53.,
            ((i * 83 % 59) * p.image.height) as f64 / 59.,
        );
    }
    assert!(p.hit(f64::INFINITY, 0.).is_none());
    let proj = Projection::new(
        Point {
            x: i32::MAX,
            y: i32::MAX,
        },
        p.image.width,
        932,
    )
    .unwrap();
    assert!(
        proj.outline(p.polygon(0), |_, _| panic!("Partial outline escaped"))
            .is_err()
    );
}

#[test]
fn taps() {
    let mut doc = sample();
    let p = handsets::parse(&doc).unwrap();
    compare(&p, false);
    assert_eq!(p.bounds().smallest_span, 30);
    for (x, y, key) in [
        (4., 45., Some(0)),
        (55., 45., Some(0)),
        (11., 25., None),
        (30., 25., Some(1)),
        (85., 49.99, Some(2)),
        (85., 50., None),
        (0., 0., None),
        (100., 50., None),
        (85., 50.01, Some(3)),
    ] {
        assert_eq!(p.hit(x, y), key);
    }
    assert_eq!(p.buttons[1].value, "select");
    assert_eq!(p.buttons[3].action, Action::Unavailable);
    doc["buttons"] = json!([doc["buttons"][1]]);
    let b = handsets::parse(&doc).unwrap().bounds();
    assert_eq!((b.left, b.right, b.top, b.bottom), (12, 48, 14, 60));
}
fn packed(mut doc: Json, corrupt: bool) {
    let choice = json!({ "profile": doc["id"], "revision": doc["revision"], "hide_tags": [] });
    let role = doc["device"].string();
    bind(&mut doc, &role, &choice, false).unwrap();
    strip_tags(&mut doc);
    let text = doc.to_string();
    assert_eq!(
        handsets::parse(&doc).unwrap(),
        handsets::installed(text.as_bytes()).unwrap()
    );
    if corrupt {
        let last = doc["buttons"].entries().len() - 1;
        for field in ["id", "polygon", "tags"] {
            let mut bad = doc.clone();
            bad["buttons"][last][field] = if field == "tags" {
                json!(["app_shortcut"])
            } else {
                doc["buttons"][0][field].clone()
            };
            assert!(handsets::installed(bad.to_string().as_bytes()).is_err());
        }
        assert!(handsets::installed(&text.as_bytes()[..text.len() - 1]).is_err());
        assert!(handsets::installed(format!("{{\"version\":1,{}", &text[1..]).as_bytes()).is_err());
        assert!(handsets::installed(&vec![b' '; 65537]).is_err());
    }
}

#[test]
fn illustrations() {
    let mut count = 0;
    let profiles =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../modules/image_remote/profiles");
    for folder in fs::read_dir(profiles).unwrap() {
        let dir = folder.unwrap().path();
        if !dir.is_dir() {
            continue;
        }
        count += 1;
        let doc = local(fs::read(dir.join("profile.jsonc")).unwrap(), true).unwrap();
        let svg = fs::read_to_string(dir.join("face.svg")).unwrap();
        let p = handsets::parse(&doc).unwrap();
        compare(&p, true);
        packed(doc.clone(), count == 1);
        let mut invalid = svg.replace("viewBox", "badView");
        assert!(prepare(&mut doc.clone(), &mut invalid, &json!([])).is_err());
        for addition in [
            "<image/>",
            "<script/>",
            "<g onload='run'/>",
            "<g onLoad='run'/>",
            "<g fill='url(elsewhere)'/>",
            "<style>.a{fill:u<!--split-->rl(elsewhere)}</style>",
            "<g xmlns='urn:foreign'/>",
            "<style>u<![CDATA[rl(elsewhere)]]></style>",
        ] {
            invalid = svg.replace("</svg>", &format!("{addition}</svg>"));
            assert!(
                prepare(&mut doc.clone(), &mut invalid, &json!(["app_shortcut"])).is_err(),
                "{addition}"
            );
        }
        let mut sets = vec![
            json!([]),
            json!(["app_shortcut", "numeric_keypad", "voice"]),
            json!([
                "handset_only",
                "secondary_device",
                "multi_zone",
                "sound_mode"
            ]),
            json!(TAGS),
        ];
        sets.extend(TAGS.iter().map(|tag| json!([tag])));
        let mut fitted = 0;
        for hide in sets {
            let visible: Vec<_> = doc["buttons"]
                .entries()
                .iter()
                .filter(|b| {
                    !b["tags"]
                        .entries()
                        .iter()
                        .any(|t| hide.entries().contains(t))
                })
                .map(|b| b["id"].text())
                .collect();
            let mut copy = doc.clone();
            let mut drawing = svg.clone();
            let changed = prepare(&mut copy, &mut drawing, &hide);
            if visible.is_empty() {
                assert!(changed.is_err());
                continue;
            }
            assert!(changed.unwrap(), "{} {hide}", p.id);
            let filtered = handsets::parse(&copy).unwrap();
            assert_eq!(
                filtered
                    .buttons
                    .iter()
                    .map(|k| k.id.as_str())
                    .collect::<Vec<_>>(),
                visible
            );
            assert!(drawing.contains(&format!(
                "viewBox=\"0 0 {} {}\"",
                filtered.image.width, filtered.image.height
            )));
            let before = (copy.clone(), drawing.clone());
            assert!(!prepare(&mut copy, &mut drawing, &hide).unwrap());
            assert_eq!((&copy, &drawing), (&before.0, &before.1));
            if hide == json!([]) {
                assert_eq!(copy["buttons"], doc["buttons"]);
                fitted = filtered.image.height;
                assert!(fitted < p.image.height);
            } else if hide == json!(["numeric_keypad"]) {
                if p.id == "lg-mr23gn-us" {
                    assert_eq!(filtered.image.height, fitted - 333);
                    for s in [
                        "viewBox=\"0 0 480 1648\"",
                        "translate(0 -333)",
                        "y=\"1493\"",
                        "y=\"1555\"",
                        "y=\"1596\"",
                    ] {
                        assert!(drawing.contains(s), "{s}");
                    }
                    for (x, y, k) in [(108., 231., "guide"), (173., 113., "power")] {
                        assert_eq!(filtered.buttons[filtered.hit(x, y).unwrap()].id, k);
                    }
                } else if p.id == "panasonic-n2qayb001206" {
                    assert_eq!(filtered.image.height, fitted);
                }
            } else if hide == json!(["app_shortcut"]) && visible.len() < p.buttons.len() {
                assert!(!drawing.contains("key-netflix") && !drawing.contains("NETFLIX"));
            }
            compare(&filtered, false);
            packed(copy, false);
        }
    }
    assert_eq!(count, 6);
}

/// Measure geometry only. Loading, projection, rendering and dispatch are
/// outside the timer. The same subpixel grid exercises both lookup paths.
#[test]
#[ignore = "release-mode handset lookup comparison"]
fn lookup_cost() {
    use std::{hint::black_box, time::Instant};
    use touch_regions::{Region, hit_prepared};

    fn median(samples: &[(f64, f64)], hit: impl Fn(f64, f64) -> Option<usize>) -> u128 {
        let mut times = [0; 5];
        for elapsed in &mut times {
            let start = Instant::now();
            for _ in 0..8 {
                for &(x, y) in black_box(samples) {
                    black_box(hit(x, y));
                }
            }
            *elapsed = start.elapsed().as_nanos() / (8 * samples.len() as u128);
        }
        times.sort_unstable();
        times[2]
    }

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../modules/image_remote/profiles");
    let mut folders = fs::read_dir(root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect::<Vec<_>>();
    folders.sort();
    for dir in folders {
        if !dir.is_dir() {
            continue;
        }
        let doc = local(fs::read(dir.join("profile.jsonc")).unwrap(), true).unwrap();
        let profile = handsets::parse(&doc).unwrap();
        let mut regions = Vec::new();
        let mut points = Vec::new();
        for i in 0..profile.buttons.len() {
            points.extend_from_slice(profile.polygon(i));
            regions.push(Region {
                id: i as u32 + 1,
                end: points.len() as u32,
            });
        }
        let original = |x, y| {
            hit_prepared(&regions, &points, x, y)
                .unwrap()
                .map(|slot| slot as usize - 1)
        };
        let indexed = |x, y| profile.hit(x, y);
        let mut samples = Vec::new();
        for row in 0..64 {
            for col in 0..32 {
                let x = (f64::from(col) + 0.5) * f64::from(profile.image.width) / 32.;
                let y = (f64::from(row) + 0.5) * f64::from(profile.image.height) / 64.;
                assert_eq!(original(x, y), indexed(x, y), "{} ({x},{y})", profile.id);
                samples.push((x, y));
            }
        }
        let before = median(&samples, original);
        let after = median(&samples, indexed);
        println!(
            "{} {} buttons {before} -> {after} ns per lookup",
            profile.id,
            regions.len()
        );
    }
}

#[cfg(feature = "ir-practice")]
#[test]
fn recorder_is_manual_or_an_exact_info_backup() {
    let mut choice = json!({"profile":"pad","revision":1,"mode":"ip_first",
        "ir":{"destination":"practice.recorder","device":"tv","commands":{"up":"a".repeat(48)}}});
    let valid = |c: &Json| bind(&mut sample(), "tv", c, false).is_ok();
    assert!(!valid(&choice));
    choice["mode"] = json!("ir_only");
    assert!(valid(&choice));
    choice["mode"] = json!("ip_first");
    choice["overrides"] = json!({"up":{"action":{"action":"remote.key","key":"info"}}});
    assert!(valid(&choice));
    choice["overrides"] = json!({"up":{"action":{"action":"remote.ir"}}});
    assert!(valid(&choice));
    choice["ir"]["device"] = json!("shield");
    assert!(!valid(&choice));
    assert!(puck_config::settings::emitter(&choice["ir"]).is_err());
}
