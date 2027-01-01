//! Stage 3 Verification Tests:
//! - Dragging the selection, compared with the same drags made in `!Draw` 1.47
//!
//! `!Draw` in RPCEmu moved everything in `data/draw147_transform_0.aff` and saved
//! `draw147_move_1.aff`. It then rotated everything (`_2`), locked the grid and moved
//! everything again (`_3`). One screen pixel is 512 Draw units.

use kurbo::BezPath;
use plingdraw::drawfile::*;
use plingdraw::grid::GridSettings;
use plingdraw::path_entry::Coord;
use plingdraw::selection::{Drag, HitScale, Part, Selection};
use plingdraw::transform::{MoveDrag, translate};

const PLAIN: &[u8] = include_bytes!("data/draw147_transform_0.aff");
const PLAIN_MOVED: &[u8] = include_bytes!("data/draw147_move_1.aff");
const ROTATED: &[u8] = include_bytes!("data/draw147_move_2.aff");
const ROTATED_MOVED: &[u8] = include_bytes!("data/draw147_move_3.aff");

/// Before this are the tables and options, which cannot be selected.
const FIRST: usize = 3;
/// The object under the pointer at the start of both drags.
const TRIANGLE: usize = 4;

fn load(bytes: &[u8]) -> Vec<DrawObject> {
    DrawDocument::parse(bytes).unwrap().objects
}

/// Converts a pointer position in the reference session to Draw units.
fn px(x: i32, y: i32) -> Coord {
    ((x - 49) * 512, (1059 - y) * 512)
}

fn select(objects: impl IntoIterator<Item = usize>) -> Selection {
    let mut selection = Selection::default();
    objects.into_iter().for_each(|i| selection.add(i));
    selection
}

/// Drags everything, starting from the triangle.
fn drag_all(
    before: &[u8],
    from: Coord,
    to: Coord,
    snap: impl Fn(Coord) -> Coord,
) -> Vec<DrawObject> {
    let mut doc = load(before);
    let all = select(FIRST..doc.len());
    let scale = HitScale {
        zoom: 1.0,
        pixel: (512, 512),
    };
    let body = Drag::Transform {
        object: TRIANGLE,
        part: Part::Body,
    };
    assert_eq!(all.drag(&doc, from, scale), body);
    let drag = MoveDrag::new(snap(from));
    translate(&mut doc, &all, drag.offset(snap(to)));
    doc
}

#[test]
fn stage3_move_matches_draw() {
    let moved = drag_all(PLAIN, px(530, 540), px(747, 483), |at| at);
    assert_eq!(moved[FIRST..], load(PLAIN_MOVED)[FIRST..]);
}

#[test]
fn stage3_moving_rotated_objects_on_a_locked_grid_matches_draw() {
    let grid = GridSettings::default().resolve(1.0);
    let (from, to) = (px(750, 480), px(613, 531));
    let moved = drag_all(ROTATED, from, to, |(x, y)| grid.snap(x, y));
    assert_eq!(moved[FIRST..], load(ROTATED_MOVED)[FIRST..]);

    // The drag was chosen so that the grid makes a difference.
    let unsnapped = drag_all(ROTATED, from, to, |at| at);
    assert_ne!(unsnapped[FIRST..], load(ROTATED_MOVED)[FIRST..]);
}

#[test]
fn stage3_a_move_only_affects_selected_objects() {
    let mut doc = load(PLAIN);
    let before = doc.clone();
    translate(&mut doc, &select([TRIANGLE]), (512, -512));
    for (index, (after, before)) in doc.iter().zip(&before).enumerate() {
        assert_eq!(after == before, index != TRIANGLE, "object {index}");
    }
}

#[test]
fn stage3_moving_back_restores_the_drawing() {
    for file in [PLAIN, ROTATED] {
        let mut doc = load(file);
        let all = select(0..doc.len());
        translate(&mut doc, &all, (-700_001, 33));
        translate(&mut doc, &all, (700_001, -33));
        assert_eq!(doc, load(file));
    }
}

fn raw(object_type: u32, words: &[i32]) -> DrawObject {
    DrawObject::Raw {
        object_type,
        bbox: Some(DrawBBox {
            x0: words[0],
            y0: words[1],
            x1: words[2],
            y1: words[3],
        }),
        payload: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
    }
}

/// From the code only: neither type was tried in `!Draw`.
#[test]
fn stage3_jpegs_and_text_areas_move_as_a_whole() {
    let jpeg = |x, y| {
        let one = 65_536;
        raw(
            16,
            &[x, y, x + 9, y + 5, 9, 5, 90, 90, one, 0, 0, one, x, y, 0],
        )
    };
    let area = |x, y| {
        raw(
            9,
            &[
                x,
                y,
                x + 20,
                y + 5, // The area, then two columns
                10,
                24,
                x,
                y,
                x + 10,
                y + 5, //
                10,
                24,
                x + 10,
                y,
                x + 20,
                y + 5, //
                0,
                0,
                0,
                0,
            ],
        )
    };
    let mut doc = vec![jpeg(100, 200), area(300, 400)];
    translate(&mut doc, &select([0, 1]), (7, -11));
    assert_eq!(doc, [jpeg(107, 189), area(307, 389)]);
}

/// `!Draw` lets a tagged object be selected, but has nothing to move it with (`0x202b8`).
#[test]
fn stage3_tagged_objects_move_with_their_contents() {
    // A sprite in a tagged object in another one, each with data after the object in it.
    let nested = |x, y| {
        let area = [x, y, x + 9, y + 5];
        let mut inner = area.to_vec();
        inner.extend([1, 5, 28]);
        inner.extend(area);
        inner.extend([77, 88]);
        let mut outer = area.to_vec();
        outer.extend([2, 7, 8 + 4 * inner.len() as i32]);
        outer.extend(inner);
        outer.push(99);
        raw(7, &outer)
    };
    let mut doc = vec![nested(100, 200)];
    translate(&mut doc, &select([0]), (512, -50));
    assert_eq!(doc, [nested(612, 150)]);

    // What is in this one is cut short.
    let damaged = |x| raw(7, &[x, 0, x + 9, 9, 1, 5, 99, 0, 0, 9, 9]);
    let mut doc = vec![damaged(0)];
    translate(&mut doc, &select([0]), (512, 0));
    assert_eq!(doc, [damaged(512)]);
}

/// The remaining objects of a damaged or hand-made file must not cause a panic.
#[test]
fn stage3_moving_objects_with_missing_data_does_not_panic() {
    let empty = |object_type| DrawObject::Raw {
        object_type,
        bbox: Some(DrawBBox {
            x0: 0,
            y0: 0,
            x1: 9,
            y1: 9,
        }),
        payload: Vec::new().into(),
    };
    let original: Vec<_> = [5, 9, 12, 13, 16].map(empty).into();
    let mut doc = original.clone();
    let all = select(0..doc.len());
    translate(&mut doc, &all, (512, 512));
    assert_eq!(doc, original);
}

#[test]
fn stage3_all_points_of_a_curve_move() {
    let curve = |x: f64, y: f64| {
        let mut path = BezPath::new();
        path.move_to((x, y));
        path.curve_to((x + 1.0, y + 4.0), (x + 5.0, y + 4.0), (x + 6.0, y));
        path.line_to((x + 3.0, y - 9.0));
        path.close_path();
        DrawObject::Path(PathObject {
            bbox: DrawBBox::from_kurbo_rect(kurbo::Shape::bounding_box(&path)),
            fill: DrawColor::TRANSPARENT,
            outline: DrawColor::BLACK,
            outline_width: 0,
            style: PathStyle::default(),
            path,
        })
    };
    let mut doc = vec![curve(0.0, 0.0)];
    translate(&mut doc, &select([0]), (-20, 30));
    assert_eq!(doc, [curve(-20.0, 30.0)]);
}
