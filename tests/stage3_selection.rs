//! Stage 3 Verification Tests:
//! - Click and box selection, replaying actions checked in `!Draw` 1.47

use plingdraw::drawfile::*;
use plingdraw::path_entry::Coord;
use plingdraw::selection::{BoxRule, Drag, HitScale, Part, Selection};

const SCALE: HitScale = HitScale {
    zoom: 1.0,
    pixel: (512, 512),
};

// Object indexes in the reference file, after its options and type 17 objects.
const OPEN: usize = 2;
const CIRCLE: usize = 3;
const MIXED: usize = 4;
const RECTANGLE: usize = 5;

/// The reference drawing as it was when selection was tried in `!Draw`.
fn drawing() -> Vec<DrawObject> {
    let bytes = include_bytes!("data/draw147_path_entry.aff");
    let mut objects = DrawDocument::parse(bytes).unwrap().objects;
    objects.truncate(RECTANGLE + 1);
    objects
}

/// Converts a pointer position in the reference session to Draw units.
fn px(x: i32, y: i32) -> Coord {
    ((x - 49) * 512, (908 - y) * 512)
}

fn bbox(x0: i32, y0: i32, x1: i32, y1: i32) -> DrawBBox {
    DrawBBox { x0, y0, x1, y1 }
}

fn raw(object_type: u32, b: DrawBBox) -> DrawObject {
    DrawObject::Raw {
        object_type,
        bbox: Some(b),
        payload: Vec::new().into(),
    }
}

fn text(font_id: u8, b: DrawBBox) -> DrawObject {
    DrawObject::Text(TextObject {
        bbox: b,
        fill: DrawColor::BLACK,
        background_hint: DrawColor::WHITE,
        font_id,
        font_size_x: 7680,
        font_size_y: 7680,
        baseline_x: b.x0,
        baseline_y: b.y0,
        text: "x".into(),
    })
}

fn selected(indexes: &[usize]) -> Selection {
    let mut selection = Selection::default();
    indexes.iter().for_each(|&i| selection.add(i));
    selection
}

/// The clicks and drags made in `!Draw`, with the selection it showed after each.
#[test]
fn stage3_selection_session_matches_draw() {
    let doc = drawing();
    let mut selection = Selection::default();

    // Both boxes contain this point; the rectangle is on top.
    selection.click(&doc, px(310, 810), SCALE);
    assert_eq!(selection.objects(), [RECTANGLE]);
    selection.click(&doc, px(310, 810), SCALE);
    selection.double_click(&doc, px(310, 810), SCALE);
    assert_eq!(selection.objects(), [CIRCLE]);

    // Inside the box but well away from the line itself.
    selection.adjust_click(&doc, px(90, 850), SCALE);
    assert_eq!(selection.objects(), [CIRCLE, MIXED]);

    // Dragging from empty space clears the selection, then the box adds to it.
    selection.click(&doc, px(380, 630), SCALE);
    assert!(selection.is_empty());
    assert_eq!(selection.drag(&doc, px(380, 630), SCALE), Drag::Box);
    selection.add_in_box(&doc, px(380, 630), px(310, 715), BoxRule::Touching);
    assert_eq!(selection.objects(), [RECTANGLE]);

    selection.adjust_click(&doc, px(60, 625), SCALE);
    assert!(selection.adjust_drag(&doc, px(60, 625), SCALE));
    selection.add_in_box(&doc, px(60, 625), px(320, 680), BoxRule::Touching);
    assert_eq!(selection.objects(), [OPEN, RECTANGLE]);
}

#[test]
fn stage3_double_click_wraps_from_the_bottom_to_the_top() {
    let doc = [2, 9, 5].map(|t| raw(t, bbox(0, 0, 9000, 9000)));
    let doc = [doc.to_vec(), vec![text(1, bbox(0, 0, 9000, 9000))]].concat();
    // Raw type 2 is a path that could not be decoded; it can still be picked.
    let at = (4000, 4000);
    let mut selection = Selection::default();
    selection.click(&doc, at, SCALE);
    let mut seen = vec![selection.objects().to_vec()];
    for _ in 0..4 {
        selection.double_click(&doc, at, SCALE);
        seen.push(selection.objects().to_vec());
    }
    assert_eq!(seen, [[3], [2], [1], [0], [3]]);
}

#[test]
fn stage3_clicking_a_selected_object_keeps_the_selection() {
    let doc = drawing();
    let mut selection = selected(&[CIRCLE, MIXED]);
    selection.click(&doc, px(90, 850), SCALE);
    assert_eq!(selection.objects(), [CIRCLE, MIXED]);
    selection.adjust_click(&doc, px(90, 850), SCALE);
    assert_eq!(selection.objects(), [CIRCLE]);
}

#[test]
fn stage3_handles_are_16_os_units_and_ignore_zoom_on_screen() {
    let doc = [raw(5, bbox(0, 0, 50_000, 50_000))];
    let selection = selected(&[0]);
    for (zoom, size) in [(1.0, 4096), (2.0, 2048), (0.5, 8192)] {
        let scale = HitScale { zoom, ..SCALE };
        let hit = |x, y| selection.hit(&doc, (x, y), scale).map(|(_, part)| part);
        assert_eq!(hit(50_000 + size, 50_000 + size), Some(Part::Rotate));
        assert_eq!(hit(50_000 + size + 1, 50_000 + size), None);
        assert_eq!(hit(50_000 + size, -size), Some(Part::Stretch));
        assert_eq!(hit(50_000 + size, -size - 1), None);
        assert_eq!(hit(50_001, 25_000), None);
        assert_eq!(hit(50_000, 50_000), Some(Part::Body));
    }
}

#[test]
fn stage3_clicks_on_handles_do_not_change_the_selection() {
    let doc = [
        raw(5, bbox(0, 0, 90_000, 90_000)),
        raw(5, bbox(0, 0, 50_000, 50_000)),
    ];
    // Over the lower object, but the handle takes precedence.
    let handle = (51_000, 51_000);
    let mut selection = selected(&[1]);
    selection.click(&doc, handle, SCALE);
    selection.adjust_click(&doc, handle, SCALE);
    assert_eq!(selection.objects(), [1]);
    assert_eq!(
        selection.drag(&doc, handle, SCALE),
        Drag::Transform {
            object: 1,
            part: Part::Rotate
        }
    );
    assert!(!selection.adjust_drag(&doc, handle, SCALE));
}

#[test]
fn stage3_some_objects_have_no_rotate_handle() {
    let area = bbox(0, 0, 50_000, 50_000);
    let group = |children| {
        DrawObject::Group(GroupObject {
            bbox: area,
            name: *b"            ",
            children,
        })
    };
    for (object, rotates) in [
        (text(0, area), false),
        (text(1, area), true),
        (raw(9, area), false),
        (raw(13, area), true),
        (group(vec![text(0, area)]), false),
        (group(vec![text(0, area), raw(5, area)]), true),
    ] {
        let expected = rotates.then_some((0, Part::Rotate));
        assert_eq!(
            selected(&[0]).hit(&[object], (51_000, 51_000), SCALE),
            expected
        );
    }
}

#[test]
fn stage3_thin_objects_are_widened_to_be_hit() {
    let mut selection = Selection::default();
    let mut hits = |b: DrawBBox, x| {
        selection.clear();
        selection.click(&[raw(5, b)], (x, 5000), SCALE);
        !selection.is_empty()
    };
    // No width: a pixel either side.
    let empty = bbox(1000, 0, 1000, 9000);
    assert!(hits(empty, 488) && hits(empty, 1512));
    assert!(!hits(empty, 487) && !hits(empty, 1513));
    // Under a pixel: widened to the left only.
    let thin = bbox(1000, 0, 1100, 9000);
    assert!(hits(thin, 488) && !hits(thin, 1101));
    // Exactly a pixel: widened to the right only.
    let pixel = bbox(1000, 0, 1512, 9000);
    assert!(hits(pixel, 2024) && !hits(pixel, 999));
}

#[test]
fn stage3_shift_box_needs_whole_objects() {
    let doc = drawing();
    let mut selection = Selection::default();
    let (from, to) = (px(60, 625), px(320, 750));
    selection.add_in_box(&doc, from, to, BoxRule::Enclosed);
    assert_eq!(selection.objects(), [OPEN]);
    selection.add_in_box(&doc, to, from, BoxRule::Touching);
    assert_eq!(selection.objects(), [OPEN, CIRCLE, RECTANGLE]);
}

#[test]
fn stage3_adjust_drag_needs_a_selection() {
    assert!(!Selection::default().adjust_drag(&drawing(), px(380, 630), SCALE));
}

#[test]
fn stage3_tagged_objects_are_picked_by_their_contents() {
    let mut payload = Vec::new();
    // Outer box, tag, then the inner path's type, size and box.
    for word in [0, 0, 90_000, 90_000, 1, 2, 40, 0, 0, 9000, 9000] {
        payload.extend_from_slice(&i32::to_le_bytes(word));
    }
    let doc = [DrawObject::Raw {
        object_type: 7,
        bbox: Some(bbox(0, 0, 90_000, 90_000)),
        payload: payload.into(),
    }];
    let mut selection = Selection::default();
    selection.click(&doc, (50_000, 50_000), SCALE);
    assert!(selection.is_empty());
    selection.click(&doc, (5000, 5000), SCALE);
    assert_eq!(selection.objects(), [0]);
}
