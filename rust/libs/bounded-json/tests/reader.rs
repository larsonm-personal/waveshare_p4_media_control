use bounded_json::{Error, Kind, Options, Problem, Slot, parse};

fn check(s: &[u8]) -> Result<Kind, Error> {
    parse(
        s,
        &mut [0; 512],
        &mut [Slot::default(); 256],
        Options {
            comments: true,
            ..Options::default()
        },
    )
    .map(|v| v.kind())
}

#[test]
fn consecutive_values_share_only_unused_storage() {
    let mut data = [0; 5];
    let mut slots = [Slot::default(); 6];
    let scratch = bounded_json::Scratch {
        data: &mut data,
        slots: &mut slots,
    };
    let (first, tail) = scratch.parse(br#"{"a":123}"#, Options::default()).unwrap();
    assert_eq!((tail.data.len(), tail.slots.len()), (1, 3));
    let (next, tail) = tail.parse(br#"[true,"b"]"#, Options::default()).unwrap();
    assert_eq!((tail.data.len(), tail.slots.len()), (0, 0));
    assert!(tail.parse(b"false", Options::default()).is_err());
    assert_eq!(first.get("a").unwrap().integer(), Some(123));
    assert_eq!(next.at(1).unwrap().text(), Some("b"));
}

#[test]
fn exact_types_order_and_nested_siblings() {
    let mut bytes = [0; 64];
    let mut slots = [Slot::default(); 24];
    let o = parse(
        br#"{"x":[null,true,{"x":"line\n\uD834\uDD1E"}],"a":1e2,"b":-79.5,"c":-7,"d":false}"#,
        &mut bytes,
        &mut slots,
        Options::default(),
    )
    .unwrap();
    assert_eq!(o.kind(), Kind::Object);
    assert_eq!(
        o.members().map(|(k, _)| k).collect::<Vec<_>>(),
        ["x", "a", "b", "c", "d"]
    );
    assert_eq!(o.count(), 5);
    assert_eq!(o.elements().count(), 0);
    let x = o.get("x").unwrap();
    assert_eq!(x.kind(), Kind::Array);
    assert_eq!(x.count(), 3);
    assert_eq!(x.records(), 6);
    assert_eq!(x.at(0).unwrap().kind(), Kind::Null);
    assert_eq!(x.at(1).unwrap().as_bool(), Some(true));
    assert_eq!(
        x.at(2).unwrap().get("x").unwrap().text(),
        Some("line\n\u{1d11e}")
    );
    assert!(x.at(3).is_none());
    assert_eq!(o.get("a").unwrap().number(), Some("1e2"));
    assert_eq!(o.get("a").unwrap().integer(), None);
    assert_eq!(o.get("a").unwrap().real(), Some(100.));
    assert_eq!(o.get("b").unwrap().real(), Some(-79.5));
    assert_eq!(o.get("c").unwrap().integer(), Some(-7));
    assert_eq!(o.get("d").unwrap().as_bool(), Some(false));
}
#[test]
fn duplicate_keys_use_decoded_bytes_and_local_object_scope() {
    let e = check(br#"{"a":{},"\u0061":[]}"#).unwrap_err();
    assert_eq!(
        e,
        Error {
            at: 8,
            problem: Problem::Duplicate
        }
    );
    assert_eq!(check(br#"[{"a":1},{"a":{"a":2}}]"#), Ok(Kind::Array));
    assert_eq!(
        check(br#"{"":true,"":false}"#).unwrap_err().problem,
        Problem::Duplicate
    );
}
#[test]
fn reject_malformed_values_and_invisible_suffixes() {
    for s in [
        "",
        "[",
        "{",
        "}",
        "true false",
        "{\"x\":1,}",
        "[1,]",
        "/**",
        "1//comment\n2",
        "[1 2]",
        "01",
        "+1",
        ".5",
        "1.",
        "1e",
        "-",
        "-01",
        "1e+",
        "1e500",
        "NaN",
        "{}\\u0000",
        "{}\0ignored",
        "//\0\n0",
        r#""\ud800""#,
        r#""\ud800\u2000""#,
        r#""\udfff""#,
        r#""\x34""#,
        "\"a\n\"",
        "[\"truncated",
    ] {
        assert!(check(s.as_bytes()).is_err(), "{s:?}");
    }
    assert_eq!(
        check(b"\"\xc0\x80\"").unwrap_err().problem,
        Problem::Encoding
    );
    assert_eq!(check(b"//\xff\n0").unwrap_err().problem, Problem::Encoding);
    for s in [
        "\u{feff}1",
        "0.5E-2",
        "-0",
        "-13.2",
        "//test\rnull",
        r#""a\\\"\/\b\f\u0000""#,
        "/* a */[1,true]//tail",
        "{}",
        "[{}]",
    ] {
        assert!(check(s.as_bytes()).is_ok(), "{s:?}");
    }
    assert!(parse(b"/*a*/0", &mut [0], &mut [[0; 4]], Options::default()).is_err());
}
#[test]
fn depth_and_capacity_are_explicit() {
    for d in 1..=35 {
        let s = format!("{}1{}", "[".repeat(d), "]".repeat(d));
        assert_eq!(check(s.as_bytes()).is_ok(), d <= 16);
        let empty = s.replace('1', "");
        assert_eq!(check(empty.as_bytes()).is_ok(), d <= 17);
        let limit = Options {
            comments: false,
            max_depth: 32,
        };
        assert_eq!(
            parse(s.as_bytes(), &mut [0], &mut [[0; 4]; 40], limit).is_ok(),
            d <= 32
        );
    }
    let s = br#"{"key":"test"}"#;
    for n in 0..=8 {
        for k in 0..=4 {
            let r = parse(
                s,
                &mut [0; 8][..n],
                &mut [[0; 4]; 4][..k],
                Options::default(),
            )
            .map(|x| x.records());
            if n >= 7 && k >= 3 {
                assert_eq!(r, Ok(3));
            } else {
                assert!(matches!(
                    r.unwrap_err().problem,
                    Problem::NeedSlots | Problem::NeedBytes
                ));
            }
        }
    }
}

#[test]
fn allocation_bound_covers_dense_trees_and_extra_punctuation() {
    for input in [
        "0",
        "[[[[[[0]]]]]]",
        "[0,1,2,3,4,5,6,7]",
        r#"{"":[{},[],0],"a":3,"b":{}}"#,
        r#"/* ] */ {"head":"[][],:{","items":[null,true,false]}"#,
    ] {
        let mut data = vec![0; input.len()];
        let mut slots = vec![Slot::default(); bounded_json::slot_capacity(input.as_bytes())];
        let options = Options {
            comments: true,
            ..Options::default()
        };
        parse(input.as_bytes(), &mut data, &mut slots, options).unwrap();
        assert!(slots.len() <= input.len() / 2 + 1);
    }
}
