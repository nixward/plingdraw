//! Stage 3 Verification Tests:
//! - Convert to path, compared with the same command in `!Draw` 1.47
//!
//! `data/draw147_to_path_before.aff` was written by hand, with text of each kind both
//! alone and in groups. In RPCEmu it was opened, converted with everything selected,
//! and saved as `data/draw147_to_path_after.aff`.

use kurbo::{Affine, BezPath, Rect, Shape};
use plingdraw::drawfile::*;
use plingdraw::selection::Selection;
use plingdraw::to_path::{can_convert, convert_to_path};
use plingdraw::transform::{FontMetrics, NoFonts, TextFlags};
use std::collections::HashMap;

fn load(bytes: &[u8]) -> Vec<DrawObject> {
    DrawDocument::parse(bytes).unwrap().objects
}

/// Leaves out the font table and options. `!Draw` only saves fonts that are used.
fn drawable(doc: Vec<DrawObject>) -> Vec<DrawObject> {
    let table = |object: &DrawObject| {
        matches!(
            object,
            DrawObject::FontTable(_)
                | DrawObject::Options(_)
                | DrawObject::Raw {
                    object_type: 17,
                    ..
                }
        )
    };
    doc.into_iter().filter(|object| !table(object)).collect()
}

fn before() -> Vec<DrawObject> {
    drawable(load(include_bytes!("data/draw147_to_path_before.aff")))
}

fn after() -> Vec<DrawObject> {
    drawable(load(include_bytes!("data/draw147_to_path_after.aff")))
}

fn select(objects: impl IntoIterator<Item = usize>) -> Selection {
    let mut selection = Selection::default();
    objects.into_iter().for_each(|i| selection.add(i));
    selection
}

fn group(object: &DrawObject) -> &GroupObject {
    match object {
        DrawObject::Group(group) => group,
        other => panic!("not a group: {other:?}"),
    }
}

fn outline(object: &DrawObject) -> BezPath {
    match object {
        DrawObject::Path(path) => path.path.clone(),
        other => panic!("not a path: {other:?}"),
    }
}

/// Bounding box of an object, for changing it.
fn bbox_mut(object: &mut DrawObject) -> &mut DrawBBox {
    match object {
        DrawObject::Path(path) => &mut path.bbox,
        DrawObject::Group(group) => &mut group.bbox,
        DrawObject::Text(text) => &mut text.bbox,
        other => panic!("not expected here: {other:?}"),
    }
}

/// Compares everything exactly, except that a box may differ by 15 units.
///
/// `!Draw` measures curves after flattening them, so its boxes are slightly smaller.
fn assert_same(mut ours: DrawObject, mut draw: DrawObject) {
    fn level(ours: &mut DrawObject, draw: &mut DrawObject) {
        let (a, b) = (bbox_mut(ours), bbox_mut(draw));
        for (a, b) in [(a.x0, b.x0), (a.y0, b.y0), (a.x1, b.x1), (a.y1, b.y1)] {
            assert!((a - b).abs() <= 15, "{a} is not close to {b}");
        }
        *a = *b;
        if let (DrawObject::Group(ours), DrawObject::Group(draw)) = (ours, draw) {
            for (a, b) in ours.children.iter_mut().zip(&mut draw.children) {
                level(a, b);
            }
        }
    }
    level(&mut ours, &mut draw);
    assert_eq!(ours, draw);
}

/// Gives the outlines that the RISC OS Font Manager did, if asked for the right text.
struct RiscOsFonts(HashMap<&'static str, Asked>);

/// Font, size, matrix and outlines.
type Asked = (u8, (i32, i32), [f64; 6], Vec<BezPath>);

impl RiscOsFonts {
    fn new() -> Self {
        let doc = after();
        let letters = |index: usize| group(&doc[index]).children.iter().map(outline).collect();
        let mixed = group(&doc[7]);
        let turn = 46340.0 / 65536.0;
        let square = (12_800, 12_800);
        let upright = |x, y| [1.0, 0.0, 0.0, 1.0, x, y];
        // A space comes back as an empty path.
        let mut spaced: Vec<BezPath> = letters(2);
        spaced.insert(1, BezPath::new());
        Self(HashMap::from([
            ("Agp", (1, square, upright(20e3, 140e3), letters(0))),
            (
                "O",
                (1, square, upright(60e3, 140e3), vec![outline(&doc[1])]),
            ),
            ("A b", (2, (6_400, 12_800), upright(100e3, 140e3), spaced)),
            (
                "ij",
                (
                    1,
                    square,
                    [turn, turn, -turn, turn, 30e3, 100e3],
                    letters(4),
                ),
            ),
            (
                "L",
                (
                    2,
                    square,
                    [1.0, 0.0, 20000.0 / 65536.0, 1.0, 70e3, 100e3],
                    vec![outline(&doc[5])],
                ),
            ),
            (
                "Hi",
                (
                    2,
                    square,
                    upright(20e3, 60e3),
                    group(&mixed.children[0])
                        .children
                        .iter()
                        .map(outline)
                        .collect(),
                ),
            ),
            (
                "x",
                (
                    1,
                    square,
                    upright(40e3, 60e3),
                    vec![outline(&group(&mixed.children[2]).children[0])],
                ),
            ),
        ]))
    }
}

impl FontMetrics for RiscOsFonts {
    fn text_box(&self, _: u8, _: (i32, i32), _: Affine, _: TextFlags, _: &str) -> Option<Rect> {
        None
    }

    fn outlines(
        &self,
        font_id: u8,
        size: (i32, i32),
        transform: Affine,
        _: TextFlags,
        text: &str,
    ) -> Option<Vec<BezPath>> {
        let (font, expected_size, matrix, outlines) = &self.0[text];
        assert_eq!((font_id, size), (*font, *expected_size), "{text}");
        assert_eq!(transform.as_coeffs(), *matrix, "{text}");
        Some(outlines.clone())
    }
}

#[test]
fn stage3_convert_to_path_matches_draw() {
    let mut doc = before();
    let everything = select(0..doc.len());
    convert_to_path(&mut doc, &everything, &RiscOsFonts::new());
    let expected = after();
    assert_eq!(doc.len(), expected.len());
    for (ours, draw) in doc.into_iter().zip(expected) {
        assert_same(ours, draw);
    }
}

#[test]
fn stage3_convert_to_path_only_changes_the_selection() {
    let mut doc = before();
    convert_to_path(&mut doc, &select([1]), &RiscOsFonts::new());
    assert_same(doc[1].clone(), after()[1].clone());
    assert_eq!(doc[0], before()[0]);
    assert_eq!(doc[2..], before()[2..]);
}

/// Text whose characters have no ink.
struct Blank;

impl FontMetrics for Blank {
    fn text_box(&self, _: u8, _: (i32, i32), _: Affine, _: TextFlags, _: &str) -> Option<Rect> {
        None
    }

    fn outlines(
        &self,
        _: u8,
        _: (i32, i32),
        _: Affine,
        _: TextFlags,
        text: &str,
    ) -> Option<Vec<BezPath>> {
        Some(vec![BezPath::new(); text.chars().count()])
    }
}

fn text(font_id: u8, bbox: DrawBBox) -> DrawObject {
    DrawObject::Text(TextObject {
        bbox,
        fill: DrawColor::BLACK,
        background_hint: DrawColor::WHITE,
        font_id,
        font_size_x: 12_800,
        font_size_y: 12_800,
        baseline_x: 50_000,
        baseline_y: 100_000,
        text: " ".into(),
    })
}

/// A quirk, listed in `docs/quirks.md`.
#[test]
fn stage3_converted_spaces_leave_an_empty_group_like_draw() {
    let expected = drawable(load(include_bytes!("data/draw147_to_path_spaces.aff")));
    let mut doc = vec![text(1, group(&expected[0]).bbox)];
    convert_to_path(&mut doc, &select([0]), &Blank);
    assert_eq!(doc[0], expected[0]);
}

/// A fix, listed in `docs/fixes.md`. The file had this text and a triangle.
#[test]
fn stage3_text_in_a_missing_font_is_not_deleted() {
    let draw = drawable(load(include_bytes!(
        "data/draw147_to_path_missing_font.aff"
    )));
    assert!(matches!(draw[..], [DrawObject::Path(_)]), "Draw deleted it");

    let bbox = DrawBBox {
        x0: 50_000,
        y0: 98_400,
        x1: 62_800,
        y1: 111_200,
    };
    let mut doc = vec![text(1, bbox)];
    convert_to_path(&mut doc, &select([0]), &NoFonts);
    assert_eq!(doc, [text(1, bbox)]);

    let mut doc = before();
    let transformed = doc[4].clone();
    convert_to_path(&mut doc, &select([4]), &NoFonts);
    let (DrawObject::Raw { payload: new, .. }, DrawObject::Raw { payload: old, .. }) =
        (&doc[4], &transformed)
    else {
        panic!("the transformed text changed type");
    };
    assert_eq!(new[16..], old[16..]);
}

#[test]
fn stage3_quadratic_outlines_become_the_same_cubic_curves() {
    struct Quadratic;
    impl Quadratic {
        fn letter() -> BezPath {
            BezPath::from_svg("M0 0 Q3000 6000 6000 0 Z Q-3000 -6000 -6000 0 Z").unwrap()
        }
    }
    impl FontMetrics for Quadratic {
        fn text_box(&self, _: u8, _: (i32, i32), _: Affine, _: TextFlags, _: &str) -> Option<Rect> {
            None
        }
        fn outlines(
            &self,
            _: u8,
            _: (i32, i32),
            _: Affine,
            _: TextFlags,
            _: &str,
        ) -> Option<Vec<BezPath>> {
            Some(vec![Self::letter()])
        }
    }
    let empty = DrawBBox {
        x0: 0,
        y0: 0,
        x1: 0,
        y1: 0,
    };
    let mut doc = vec![text(1, empty)];
    convert_to_path(&mut doc, &select([0]), &Quadratic);
    let path = outline(&doc[0]);
    assert!(
        !path
            .elements()
            .iter()
            .any(|el| matches!(el, kurbo::PathEl::QuadTo(..)))
    );
    assert_eq!(path.bounding_box(), Quadratic::letter().bounding_box());
}

#[test]
fn stage3_convert_to_path_is_offered_like_draw() {
    let doc = before();
    let offered: Vec<_> = (0..doc.len())
        .map(|index| can_convert(&doc, &select([index])))
        .collect();
    // System font text and the triangle are the ones that cannot be converted.
    assert_eq!(offered, [true, true, true, false, true, true, false, true]);
    assert!(can_convert(&doc, &select([3, 4])));
    assert!(!can_convert(&doc, &Selection::default()));
}
