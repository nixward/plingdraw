//! Stage 3 Verification Tests:
//! - Numbers typed into the Transform menu, compared with the same ones in `!Draw` 1.47
//!
//! Everything in `data/draw147_transform_0.aff` was selected, and
//! `data/draw147_transform_menu_N.aff` was saved by `!Draw` in RPCEmu after entry N. Each
//! step starts from the file saved before it, so one wrong step cannot hide another.

use plingdraw::drawfile::*;
use plingdraw::selection::Selection;
use plingdraw::transform::{NoFonts, TooLarge, TransformEntry, transform};

const STEPS: [&[u8]; 7] = [
    include_bytes!("data/draw147_transform_0.aff"),
    include_bytes!("data/draw147_transform_menu_1.aff"),
    include_bytes!("data/draw147_transform_menu_2.aff"),
    include_bytes!("data/draw147_transform_menu_3.aff"),
    include_bytes!("data/draw147_transform_menu_4.aff"),
    include_bytes!("data/draw147_transform_menu_5.aff"),
    include_bytes!("data/draw147_transform_menu_6.aff"),
];

fn step(number: usize) -> Vec<DrawObject> {
    DrawDocument::parse(STEPS[number]).unwrap().objects
}

fn everything(doc: &[DrawObject]) -> Selection {
    let mut all = Selection::default();
    (3..doc.len()).for_each(|i| all.add(i));
    all
}

fn apply(doc: &mut [DrawObject], entry: TransformEntry) -> Result<(), TooLarge> {
    let all = everything(doc);
    transform(doc, &all, entry, &NoFonts)
}

/// An object's words, without its bounding boxes.
fn words(objects: &[DrawObject]) -> Vec<i32> {
    fn walk(bytes: &[u8], out: &mut Vec<i32>) {
        let word = |at: usize| i32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let mut at = 0;
        while at < bytes.len() {
            let (kind, size) = (word(at), word(at + 4) as usize);
            out.extend([kind, size as i32]);
            let own_end = if kind == 6 { 36 } else { size };
            // A plain sprite has no position but its box.
            let start = if kind == 5 { 8 } else { 24 };
            out.extend((at + start..at + own_end).step_by(4).map(word));
            walk(&bytes[at + own_end..at + size], out);
            at += size;
        }
    }
    let none = DrawBBox {
        x0: 0,
        y0: 0,
        x1: 0,
        y1: 0,
    };
    let bytes = DrawDocument {
        major_version: 201,
        minor_version: 0,
        creator: [0; 12],
        bbox: none,
        objects: objects[3..].to_vec(),
    }
    .to_bytes();
    let mut out = Vec::new();
    walk(&bytes[40..], &mut out);
    out
}

/// Pairs of words, ours and then `!Draw`'s, that differ after entry `number`.
///
/// Where the exact result is whole, RPCEmu's extended precision can leave `!Draw`'s a
/// unit lower.
fn differences(number: usize, entry: TransformEntry) -> Vec<(i32, i32)> {
    let mut doc = step(number - 1);
    apply(&mut doc, entry).unwrap();
    let (ours, draw) = (words(&doc), words(&step(number)));
    assert_eq!(ours.len(), draw.len());
    ours.into_iter().zip(draw).filter(|(a, b)| a != b).collect()
}

#[test]
fn stage3_typed_line_scale_matches_draw() {
    assert_eq!(differences(1, TransformEntry::ScaleLines(2.5)), []);
}

#[test]
fn stage3_typed_y_scale_matches_draw() {
    assert_eq!(
        differences(2, TransformEntry::ScaleY(0.7)),
        [(10_752, 10_751), (5376, 5375), (7168, 7167), (5376, 5375)]
    );
}

#[test]
fn stage3_typed_angle_matches_draw() {
    assert_eq!(differences(3, TransformEntry::Rotate(30.0)), []);
}

#[test]
fn stage3_typed_negative_x_scale_matches_draw() {
    assert_eq!(differences(4, TransformEntry::ScaleX(-1.5)), []);
}

#[test]
fn stage3_typed_negative_magnify_matches_draw() {
    assert_eq!(
        differences(5, TransformEntry::Magnify(-0.8)),
        [(302_188, 302_187), (85_586, 85_585)]
    );
}

/// `!Draw` was given an empty box for this file, and used 0. The port does that only if 0
/// is typed: see `docs/fixes.md`.
#[test]
fn stage3_an_empty_scale_does_not_flatten_the_selection() {
    assert_eq!(TransformEntry::typed(TransformEntry::ScaleX, ""), None);
    let zero = TransformEntry::typed(TransformEntry::ScaleX, "0").unwrap();
    assert_eq!(differences(6, zero), []);
}

#[test]
fn stage3_transform_boxes_need_a_number() {
    let typed = |text| TransformEntry::typed(TransformEntry::Magnify, text);
    for text in ["", " ", "-", ".", "-.", "--1"] {
        assert_eq!(typed(text), None, "{text:?}");
    }
    for (text, number) in [
        ("1.5", 1.5),
        ("-.8", -0.8),
        ("2.", 2.0),
        ("0", 0.0),
        // The rest is ignored.
        ("1.2.3", 1.2),
        ("3-4", 3.0),
    ] {
        assert_eq!(
            typed(text),
            Some(TransformEntry::Magnify(number)),
            "{text:?}"
        );
    }
}

/// `!Draw` refused to magnify by 9999, and gave 13.19 as the maximum.
#[test]
fn stage3_a_scale_that_is_too_large_reports_the_maximum_like_draw() {
    let mut doc = step(5);
    let error = apply(&mut doc, TransformEntry::Magnify(9999.0)).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Scale factor too big for this selection (maximum is 13.19)"
    );
    assert_eq!(doc, step(5));
}

/// From the code only.
#[test]
fn stage3_line_widths_have_their_own_limit() {
    let mut doc = step(0);
    // The widest line is 2560 units.
    let error = apply(&mut doc, TransformEntry::ScaleLines(3000.0)).unwrap_err();
    assert_eq!(error.maximum, 7_339_776.0 / 2560.0);
    assert_eq!(doc, step(0));
}

#[test]
fn stage3_typing_the_starting_values_changes_nothing() {
    let mut doc = step(0);
    for entry in [
        TransformEntry::Rotate(0.0),
        TransformEntry::ScaleX(1.0),
        TransformEntry::ScaleY(1.0),
        TransformEntry::ScaleLines(1.0),
        TransformEntry::Magnify(1.0),
    ] {
        apply(&mut doc, entry).unwrap();
        assert_eq!(doc, step(0), "{entry:?}");
    }
}
