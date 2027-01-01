//! Stage 3 Verification Tests:
//! - Picking and dragging the points of paths, replaying a session in `!Draw` 1.47
//!
//! `!Draw` in RPCEmu loaded `data/draw147_path_entry.aff`, and after the actions below
//! saved `draw147_path_edit.aff`. One screen pixel is 512 Draw units.

use kurbo::{BezPath, PathEl, Point};
use plingdraw::drawfile::*;
use plingdraw::path_edit::{PathEdit, PathPoint, PointKind, point_at};
use plingdraw::path_entry::Coord;
use plingdraw::selection::HitScale;

const BEFORE: &[u8] = include_bytes!("data/draw147_path_entry.aff");
const AFTER: &[u8] = include_bytes!("data/draw147_path_edit.aff");

const SCALE: HitScale = HitScale {
    zoom: 1.0,
    pixel: (512, 512),
};
/// How far a point can be from the pointer at 1:1.
const REACH: i32 = 16 * 256;

/// `!Draw` measures curves after flattening them, so its boxes are slightly smaller.
const BOX_SLACK: i32 = 16;

// Object indexes in the reference files, after the options and type 17 objects.
const FIRST: usize = 2;
const CIRCLE: usize = 3;
const MIXED: usize = 4;
const RECTANGLE: usize = 5;

fn load(bytes: &[u8]) -> Vec<DrawObject> {
    DrawDocument::parse(bytes).unwrap().objects
}

/// Converts a pointer position in the reference session to Draw units.
fn px(x: i32, y: i32) -> Coord {
    ((x - 49) * 512, (908 - y) * 512)
}

fn picked(element: usize, kind: PointKind) -> Option<PathPoint> {
    Some(PathPoint { element, kind })
}

fn drag(edit: &mut PathEdit, doc: &mut [DrawObject], from: Coord, to: Coord, paired: bool) {
    let drag = edit.drag(doc, from, SCALE, paired).expect("on a point");
    drag.pointer_moved(doc, to);
}

/// The second control point of the last segment.
fn last_control_mut(object: &mut DrawObject) -> &mut Point {
    let DrawObject::Path(path) = object else {
        panic!("not a path");
    };
    match path.path.elements_mut().last_mut() {
        Some(PathEl::CurveTo(_, control, _)) => control,
        other => panic!("not a curve: {other:?}"),
    }
}

fn last_control(object: &DrawObject) -> Point {
    *last_control_mut(&mut object.clone())
}

fn path_object(path: BezPath) -> DrawObject {
    DrawObject::Path(PathObject {
        bbox: DrawBBox::from_kurbo_rect(kurbo::Shape::bounding_box(&path)),
        fill: DrawColor::TRANSPARENT,
        outline: DrawColor::BLACK,
        outline_width: 0,
        style: PathStyle::default(),
        path,
    })
}

fn elements(object: &DrawObject) -> &[PathEl] {
    match object {
        DrawObject::Path(path) => path.path.elements(),
        _ => panic!("not a path"),
    }
}

fn square(x: f64, y: f64) -> DrawObject {
    let size = 50_000.0;
    let mut path = BezPath::new();
    path.move_to((x, y));
    path.line_to((x + size, y));
    path.line_to((x + size, y + size));
    path.line_to((x, y + size));
    path.line_to((x, y));
    path.close_path();
    path_object(path)
}

#[test]
fn stage3_path_edit_session_matches_draw() {
    use PointKind::*;
    let mut doc = load(BEFORE);

    // A tool was active, and this is the end of the circle's second curve.
    let mut edit = PathEdit::enter(&doc, px(421, 760), SCALE).unwrap();
    assert_eq!((edit.object(), edit.picked()), (CIRCLE, picked(2, End)));
    drag(&mut edit, &mut doc, px(421, 760), px(430, 750), false);
    // The node where the path closes.
    drag(&mut edit, &mut doc, px(290, 850), px(285, 858), false);
    assert_eq!(edit.picked(), picked(4, End));
    // Both control points with Shift. The second is paired across the closing node.
    drag(&mut edit, &mut doc, px(406, 716), px(400, 722), true);
    assert_eq!(edit.picked(), picked(2, Control2));
    drag(&mut edit, &mut doc, px(263, 828), px(266, 815), true);
    assert_eq!(edit.picked(), picked(1, Control1));
    // Inside the circle but on no point.
    assert_eq!(edit.drag(&doc, px(360, 800), SCALE, false), None);
    assert_eq!(edit.picked(), picked(1, Control1));

    assert!(edit.adjust_click(&mut doc, px(150, 781), SCALE));
    assert_eq!((edit.object(), edit.picked()), (MIXED, picked(2, End)));
    // Line to line, then line to curve, then one control point alone.
    drag(&mut edit, &mut doc, px(150, 781), px(155, 775), false);
    drag(&mut edit, &mut doc, px(177, 860), px(183, 866), false);
    drag(&mut edit, &mut doc, px(228, 786), px(224, 790), false);
    // Shift makes no difference to a node.
    drag(&mut edit, &mut doc, px(70, 880), px(75, 884), true);
    // The first control point of an open path. `!Draw` also turns the last one.
    let last = last_control(&doc[MIXED]);
    drag(&mut edit, &mut doc, px(81, 854), px(90, 850), true);
    assert_eq!(last_control(&doc[MIXED]), last);

    assert!(edit.adjust_click(&mut doc, px(310, 810), SCALE));
    assert_eq!((edit.object(), edit.picked()), (RECTANGLE, None));
    edit.adjust_double_click(&mut doc, px(310, 810), SCALE);
    assert_eq!((edit.object(), edit.picked()), (CIRCLE, None));
    drag(&mut edit, &mut doc, px(400, 873), px(405, 869), false);

    assert!(edit.leave(&mut doc).is_empty());
    let mut expected = load(AFTER);
    assert_eq!(doc.len(), expected.len());
    // The port does not copy this mistake: see `docs/fixes.md`.
    assert_ne!(last_control(&expected[MIXED]), last);
    *last_control_mut(&mut expected[MIXED]) = last;
    if let DrawObject::Path(path) = &mut expected[MIXED] {
        path.bbox = DrawBBox::from_kurbo_rect(kurbo::Shape::bounding_box(&path.path));
    }
    for index in FIRST..doc.len() {
        let (DrawObject::Path(ours), DrawObject::Path(theirs)) = (&doc[index], &expected[index])
        else {
            panic!("object {index} is not a path");
        };
        assert_eq!(ours.path, theirs.path, "object {index}");
        let (a, b) = (ours.bbox, theirs.bbox);
        for (a, b) in [(a.x0, b.x0), (a.y0, b.y0), (a.x1, b.x1), (a.y1, b.y1)] {
            assert!((a - b).abs() <= BOX_SLACK, "object {index}: {a} and {b}");
        }
    }
}

#[test]
fn stage3_only_points_can_be_picked() {
    let mut path = BezPath::new();
    path.move_to((0.0, 0.0));
    path.line_to((40_000.0, 0.0));
    // On the line, but nowhere near either end.
    assert_eq!(point_at(&path, (20_000, 0), SCALE), None);

    let end = picked(1, PointKind::End);
    assert_eq!(point_at(&path, (40_000 + REACH, REACH), SCALE), end);
    assert_eq!(point_at(&path, (40_000 + REACH + 1, 0), SCALE), None);
    assert_eq!(point_at(&path, (40_000, -REACH - 1), SCALE), None);

    // The area is the same size on screen at any zoom.
    let zoomed = HitScale { zoom: 4.0, ..SCALE };
    assert_eq!(point_at(&path, (40_000 + REACH / 4, 0), zoomed), end);
    assert_eq!(point_at(&path, (40_000 + REACH / 4 + 1, 0), zoomed), None);
}

#[test]
fn stage3_the_nearest_point_is_picked_then_the_last() {
    let near = Point::new(100.0, 100.0);
    let far = Point::new(90_000.0, 0.0);
    let mut path = BezPath::new();
    path.move_to(near);
    assert_eq!(point_at(&path, (0, 0), SCALE), picked(0, PointKind::End));
    path.curve_to(far, far, near);
    assert_eq!(point_at(&path, (0, 0), SCALE), picked(1, PointKind::End));
    path.curve_to(near, far, near);
    assert_eq!(
        point_at(&path, (0, 0), SCALE),
        picked(2, PointKind::Control1)
    );
    path.curve_to(near, near, near);
    assert_eq!(
        point_at(&path, (100, 100), SCALE),
        picked(3, PointKind::Control2)
    );
    path.close_path();
    assert_eq!(
        point_at(&path, (0, 0), SCALE),
        picked(3, PointKind::Control2)
    );

    // Both ends are within reach of both places.
    let mut line = BezPath::new();
    line.move_to((0.0, 0.0));
    line.line_to((1000.0, 0.0));
    assert_eq!(point_at(&line, (300, 0), SCALE), picked(0, PointKind::End));
    assert_eq!(point_at(&line, (700, 0), SCALE), picked(1, PointKind::End));
}

#[test]
fn stage3_adjust_click_away_from_paths_leaves_path_edit() {
    let mut doc = vec![square(0.0, 0.0)];
    let mut edit = PathEdit::open(&doc, 0, true).unwrap();
    // In the box: stays, and keeps the point that was picked.
    assert!(edit.adjust_click(&mut doc, (50_000, 0), SCALE));
    assert!(edit.adjust_click(&mut doc, (25_000, 25_000), SCALE));
    assert_eq!(edit.picked(), picked(1, PointKind::End));

    assert!(!edit.adjust_click(&mut doc, (200_000, 0), SCALE));
    assert_eq!(edit.leave(&mut doc).objects(), [0]);

    // Something that is not a path hides one underneath it.
    let hidden = square(100_000.0, 0.0);
    let DrawObject::Path(path) = &hidden else {
        unreachable!()
    };
    let bbox = path.bbox;
    doc.push(hidden);
    doc.push(DrawObject::Group(GroupObject {
        bbox,
        name: [b' '; 12],
        children: Vec::new(),
    }));
    let mut edit = PathEdit::open(&doc, 0, false).unwrap();
    assert!(!edit.adjust_click(&mut doc, (125_000, 25_000), SCALE));
    assert!(PathEdit::enter(&doc, (125_000, 25_000), SCALE).is_none());
    assert!(PathEdit::open(&doc, 2, false).is_none());
}

#[test]
fn stage3_double_click_goes_through_all_the_paths() {
    let mut doc = vec![square(0.0, 0.0), square(0.0, 0.0), square(0.0, 0.0)];
    let at = (25_000, 25_000);
    let mut edit = PathEdit::open(&doc, 0, false).unwrap();
    for expected in [2, 1, 0, 2, 1] {
        edit.adjust_double_click(&mut doc, at, SCALE);
        assert_eq!(edit.object(), expected);
    }

    let mut from_select = PathEdit::open(&doc, 0, true).unwrap();
    from_select.adjust_double_click(&mut doc, at, SCALE);
    assert_eq!(from_select.object(), 0);
}

#[test]
fn stage3_paired_control_points_keep_their_angle_and_ratio() {
    let curves = |handle: (f64, f64), opposite: (f64, f64)| {
        let mut path = BezPath::new();
        path.move_to((-90_000.0, 0.0));
        path.curve_to((-80_000.0, 50_000.0), handle, (0.0, 0.0));
        path.curve_to(opposite, (80_000.0, 50_000.0), (90_000.0, 0.0));
        vec![path_object(path)]
    };
    let opposite = |doc: &[DrawObject]| match elements(&doc[0])[2] {
        PathEl::CurveTo(c1, ..) => c1,
        _ => unreachable!(),
    };

    // Not in line, and twice as long: both stay true after a quarter turn.
    let mut doc = curves((-10_000.0, 0.0), (0.0, 20_000.0));
    let mut edit = PathEdit::open(&doc, 0, false).unwrap();
    drag(&mut edit, &mut doc, (-10_000, 0), (0, 15_000), true);
    let end = opposite(&doc);
    assert!(end.distance(Point::new(30_000.0, 0.0)) < 2.0, "{end:?}");

    // Without Shift the other side stays put.
    let mut doc = curves((-10_000.0, 0.0), (0.0, 20_000.0));
    drag(&mut edit, &mut doc, (-10_000, 0), (0, 15_000), false);
    assert_eq!(opposite(&doc), Point::new(0.0, 20_000.0));

    // A handle under 256 units long has no useful ratio, so the lengths become equal.
    let mut doc = curves((-255.0, 0.0), (20_000.0, 0.0));
    drag(&mut edit, &mut doc, (-255, 0), (-7_000, 0), true);
    let end = opposite(&doc);
    assert!(end.distance(Point::new(7_000.0, 0.0)) < 2.0, "{end:?}");
}
