//! Exercise panel and full viewer projection into reusable Rust storage.
use puck_policy::picture::*;
use std::num::NonZeroU16;

fn label(row: u32, offset: u32, follows: Option<NonZeroU16>) -> Operation {
    let style = Font {
        pixels: 16,
        ..Font::default()
    };
    Operation {
        row: row as u16,
        width: 60,
        element: Element::Text(Label {
            offset,
            bytes: 1,
            style,
            follows,
        }),
        ..Operation::default()
    }
}

fn list(rows: u32) -> Vec<Operation> {
    let mut ops = vec![Operation {
        width: 320,
        element: Element::List(List {
            height: 240,
            limit: rows.saturating_sub(4) * 60,
            children: rows * 2,
            position: 0,
        }),
        ..Operation::default()
    }];
    for row in 1..=rows {
        let at = ops.len() as u32;
        ops.push(label(row, at - 1, None));
        ops.push(label(row, at, NonZeroU16::new(1)));
    }
    ops
}

fn scroll(op: &mut Operation, position: u32) {
    let Element::List(list) = &mut op.element else {
        panic!("expected a list")
    };
    list.position = position;
}

fn project(source: Source<'_>, surface: Surface, expected: Counts, projection: Projection) {
    let checked = source.validate(0).unwrap();
    assert_eq!(checked.projection(), projection);
    assert_eq!(checked.required(surface), expected);
    let mut ops = vec![Operation::default(); 2];
    let mut text = vec![0; 2];
    let mut points = vec![Default::default()];
    let mut images = vec![Image::default()];
    // Reuse the same four vectors. Each projection must overwrite any
    // earlier frame, including when the incoming result is shorter.
    let other = match surface {
        Surface::Panel => Surface::Viewer,
        Surface::Viewer => Surface::Panel,
    };
    for target in [other, surface] {
        checked.write(target, &mut ops, &mut text, &mut points, &mut images);
        let need = checked.required(target);
        assert_eq!(ops.len(), need.ops as usize);
        assert_eq!(text.len(), need.text as usize);
        assert_eq!(points.len(), need.points as usize);
        assert_eq!(images.len(), need.info as usize);
        for (i, op) in ops.iter().enumerate() {
            assert_eq!(op.row, 0);
            if let Element::Text(label) = op.element {
                assert!(label.raw_range().end <= text.len());
                if let Some(back) = label.follows {
                    assert_eq!(back.get(), 1);
                    assert!(ops[i - 1].label().is_some());
                }
            }
        }
    }
}

#[test]
fn empty_static_scrolled_and_partially_visible_rows() {
    for n in [0, 1, 4, 5, 6, 11, MAX_ROWS] {
        let mut ops = list(n);
        let text = vec![b'x'; n as usize * 2];
        let mode = match n {
            0 => Projection::Direct,
            1..=4 => Projection::Shared,
            _ => Projection::Scroll,
        };
        for pos in
            (0..=n.saturating_sub(4) * 60).filter(|p| n < MAX_ROWS || matches!(p % 60, 0 | 1 | 59))
        {
            scroll(&mut ops[0], pos);
            let src = Source {
                ops: &ops,
                text: &text,
                ..Source::default()
            };
            let counts = |rows: u32| Counts {
                ops: rows * 2 + 1,
                text: rows * 2,
                ..Counts::default()
            };
            // Compare pixel intervals independently of the production index calculation.
            let visible = (0..n)
                .filter(|i| i * 60 < pos + 240 && (i + 1) * 60 > pos)
                .count() as u32;
            project(src, Surface::Panel, counts(visible), mode);
            project(src, Surface::Viewer, counts(n), mode);
        }
    }
}

#[test]
fn independent_lists_rebase_following_labels() {
    let mut ops = list(7);
    scroll(&mut ops[0], 180);
    for mut op in list(4) {
        if let Element::Text(label) = &mut op.element {
            label.offset += 14;
        }
        ops.push(op);
    }
    ops.push(label(0, 22, None));
    ops.push(label(0, 23, NonZeroU16::new(1)));
    let src = Source {
        ops: &ops,
        text: &[b'a'; 24],
        ..Source::default()
    };
    project(
        src,
        Surface::Panel,
        Counts {
            ops: 20,
            text: 18,
            ..Counts::default()
        },
        Projection::Scroll,
    );
    project(
        src,
        Surface::Viewer,
        Counts {
            ops: 26,
            text: 24,
            ..Counts::default()
        },
        Projection::Scroll,
    );
}

#[test]
fn invalid_or_oversize_pictures_cannot_obtain_write_authority() {
    let mut ops = list(5);
    let bad = |ops: &[Operation], text: &[u8]| {
        assert!(
            Source {
                ops,
                text,
                ..Source::default()
            }
            .validate(0)
            .is_err()
        )
    };
    bad(&ops, &[0xff; 10]);
    bad(&ops, &[0; 10]);
    bad(&ops, &[b'x'; 9]);
    bad(&ops, &[b'x'; MAX_TEXT as usize + 1]);
    bad(&vec![Operation::default(); MAX_OPS as usize + 1], b"");
    let Element::List(valid) = ops[0].element else {
        unreachable!()
    };
    for broken in [
        List {
            position: 61,
            ..valid
        },
        List { limit: 61, ..valid },
        List { height: 0, ..valid },
        List {
            children: u32::MAX,
            ..valid
        },
        List {
            children: 9,
            ..valid
        },
    ] {
        let mut tmp = ops.clone();
        tmp[0].element = Element::List(broken);
        bad(&tmp, b"0123456789");
    }
    scroll(&mut ops[0], 60);
    let Element::Text(first) = &mut ops[1].element else {
        unreachable!()
    };
    first.bytes = u16::MAX;
    bad(&ops, b"0123456789");
    ops[1] = label(1, 0, None);
    ops[3] = label(2, 2, NonZeroU16::new(2));
    bad(&ops, b"0123456789");
    ops[3] = label(2, 1, None);
    bad(&ops, b"0123456789");
}

#[test]
fn labels_can_follow_an_earlier_label_only_within_their_own_group() {
    let mut ops = list(5);
    scroll(&mut ops[0], 60);
    let Element::List(list) = &mut ops[0].element else {
        unreachable!()
    };
    list.children += 1;
    ops.push(label(5, 10, NonZeroU16::new(2)));
    let mut out = Vec::new();
    let mut text = Vec::new();
    let source = |ops: &[Operation]| {
        Source {
            ops,
            text: b"abcdefghijk",
            ..Source::default()
        }
        .validate(0)
        .is_ok()
    };
    let checked = Source {
        ops: &ops,
        text: b"abcdefghijk",
        ..Source::default()
    }
    .validate(0)
    .unwrap();
    checked.write(
        Surface::Panel,
        &mut out,
        &mut text,
        &mut Vec::new(),
        &mut Vec::new(),
    );
    assert_eq!(text, b"cdefghijk");
    let last = out.last().unwrap().label().unwrap();
    let base = out[out.len() - 1 - usize::from(last.follows.unwrap().get())]
        .label()
        .unwrap();
    assert_eq!(&text[base.raw_range()], b"i");
    for distance in [3, 10, u16::MAX] {
        ops[11] = label(5, 10, NonZeroU16::new(distance));
        assert!(!source(&ops));
    }
}
