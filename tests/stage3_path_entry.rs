//! Stage 3 Verification Tests:
//! - Line and curve entry, compared with paths drawn in `!Draw` 1.47 itself
//!
//! `data/draw147_path_entry.aff` was saved by `!Draw` running in RPCEmu after
//! the clicks replayed below. One screen pixel is 512 Draw units.
//!
//! RPCEmu's floating point keeps extended precision where `!Draw` asks for
//! double. That moves one saved coordinate by a unit; see `reference`.

use kurbo::{BezPath, PathEl, Point};
use plingdraw::drawfile::{DrawDocument, DrawObject, PathObject};
use plingdraw::path_entry::{Coord, PathEntry, PathTool};

const LINES: PathTool = tool(false, false);
const CURVES: PathTool = tool(true, false);
const CLOSED_CURVES: PathTool = tool(true, true);

const fn tool(curved: bool, closed: bool) -> PathTool {
    PathTool { curved, closed }
}

/// Converts a pointer position in the reference session to Draw units.
fn px(x: i32, y: i32) -> Coord {
    ((x - 49) * 512, (908 - y) * 512)
}

fn reference() -> Vec<PathObject> {
    let bytes = include_bytes!("data/draw147_path_entry.aff");
    let doc = DrawDocument::parse(bytes).expect("parse reference file");
    let mut paths: Vec<_> = doc
        .objects
        .into_iter()
        .filter_map(|o| match o {
            DrawObject::Path(p) => Some(p),
            _ => None,
        })
        .collect();

    // The exact value is 119296. Extended precision leaves it just below, and
    // it is then truncated; double precision does not.
    let last = paths[0].path.elements_mut().last_mut();
    let Some(PathEl::CurveTo(_, control, _)) = last else {
        panic!("the open curve should end with a curve");
    };
    assert_eq!(control.y, 119_295.0);
    control.y = 119_296.0;
    paths
}

fn click_all(entry: &mut PathEntry, points: &[(i32, i32)]) {
    for &(x, y) in points {
        entry.click(px(x, y));
    }
}

fn draw(tool: PathTool, points: &[(i32, i32)]) -> PathObject {
    let mut entry = PathEntry::new(tool);
    click_all(&mut entry, points);
    entry.finish().expect("a finished path")
}

/// Everything but the bounding box must match; that is checked separately.
fn assert_same(actual: &PathObject, expected: &PathObject) {
    assert_eq!(actual.path, expected.path);
    assert_eq!(actual.fill, expected.fill);
    assert_eq!(actual.outline, expected.outline);
    assert_eq!(actual.outline_width, expected.outline_width);
    assert_eq!(actual.style, expected.style);
}

fn open_curve() -> PathObject {
    draw(CURVES, &[(80, 740), (130, 640), (215, 721), (243, 652)])
}

fn closed_curve() -> PathObject {
    draw(
        CLOSED_CURVES,
        &[(290, 850), (300, 740), (421, 760), (400, 873)],
    )
}

fn mixed_path() -> PathObject {
    let mut entry = PathEntry::new(CURVES);
    click_all(&mut entry, &[(70, 880), (90, 790)]);
    entry.set_tool(LINES);
    click_all(&mut entry, &[(150, 781), (177, 860)]);
    entry.set_tool(CURVES);
    click_all(&mut entry, &[(255, 803), (238, 891)]);
    entry.finish().unwrap()
}

fn deleted_point() -> PathObject {
    let mut entry = PathEntry::new(CURVES);
    click_all(&mut entry, &[(290, 640), (340, 700), (400, 640)]);
    entry.delete_point();
    click_all(&mut entry, &[(430, 700), (455, 631)]);
    entry.finish().unwrap()
}

fn two_subpaths() -> PathObject {
    let mut entry = PathEntry::new(CLOSED_CURVES);
    click_all(&mut entry, &[(60, 760), (110, 700), (151, 760)]);
    entry.end_subpath();
    click_all(&mut entry, &[(100, 740), (120, 770), (140, 735)]);
    entry.finish().unwrap()
}

#[test]
fn stage3_open_curve_matches_draw() {
    assert_same(&open_curve(), &reference()[0]);
}

#[test]
fn stage3_closed_curve_matches_draw() {
    assert_same(&closed_curve(), &reference()[1]);
}

#[test]
fn stage3_curve_line_curve_path_matches_draw() {
    assert_same(&mixed_path(), &reference()[2]);
}

#[test]
fn stage3_deleting_a_point_matches_draw() {
    assert_same(&deleted_point(), &reference()[4]);
}

#[test]
fn stage3_closed_subpaths_match_draw() {
    assert_same(&two_subpaths(), &reference()[5]);
}

/// `!Draw` measures a flattened path, so its boxes can fall just inside ours.
#[test]
fn stage3_path_bounds_are_close_to_draw() {
    let expected = reference();
    for (actual, expected) in [
        (open_curve(), &expected[0]),
        (closed_curve(), &expected[1]),
        (mixed_path(), &expected[2]),
        (deleted_point(), &expected[4]),
        (two_subpaths(), &expected[5]),
    ] {
        let (a, e) = (actual.bbox, expected.bbox);
        for (a, e) in [(a.x0, e.x0), (a.y0, e.y0), (a.x1, e.x1), (a.y1, e.y1)] {
            assert!(
                (a - e).abs() <= 64,
                "{:?} vs {:?}",
                actual.bbox,
                expected.bbox
            );
        }
    }
}

#[test]
fn stage3_first_curve_is_a_straight_line_in_thirds() {
    let mut entry = PathEntry::new(CURVES);
    entry.click((0, 0));
    entry.pointer_moved((100, -200));
    let p = |x: i32, y: i32| Point::new(x.into(), y.into());
    // 100/3 and -200/3 both truncate toward zero.
    assert_eq!(
        entry.preview().elements(),
        [
            PathEl::MoveTo(p(0, 0)),
            PathEl::CurveTo(p(33, -66), p(67, -134), p(100, -200)),
        ]
    );
}

#[test]
fn stage3_pointer_route_does_not_affect_the_path() {
    let mut entry = PathEntry::new(CURVES);
    for (x, y) in [(80, 740), (130, 640), (215, 721), (243, 652)] {
        entry.pointer_moved(px(x + 40, y - 25));
        entry.pointer_moved(px(x - 9, y + 60));
        entry.click(px(x, y));
    }
    assert_same(&entry.finish().unwrap(), &reference()[0]);
}

#[test]
fn stage3_a_path_needs_a_fixed_segment() {
    assert!(PathEntry::new(CURVES).finish().is_none());
    let mut entry = PathEntry::new(CURVES);
    entry.click((0, 0));
    entry.pointer_moved((500, 500));
    assert!(entry.clone().finish().is_none());
    entry.delete_point();
    assert!(entry.is_empty());
}

#[test]
fn stage3_an_unstarted_subpath_is_dropped() {
    let mut entry = PathEntry::new(LINES);
    entry.click((0, 0));
    entry.click((1000, 0));
    entry.end_subpath();
    entry.click((5000, 5000));
    let mut expected = BezPath::new();
    expected.move_to((0.0, 0.0));
    expected.line_to((1000.0, 0.0));
    assert_eq!(entry.finish().unwrap().path, expected);
}

#[test]
fn stage3_delete_after_a_subpath_reopens_it() {
    let mut entry = PathEntry::new(CLOSED_CURVES);
    for p in [(0, 0), (9000, 0), (9000, 9000)] {
        entry.click(p);
    }
    let before = entry.preview();
    entry.end_subpath();
    assert!(entry.preview().elements().contains(&PathEl::ClosePath));
    entry.delete_point();
    // The closing segment follows the pointer again. The first segment keeps
    // the control point that closing gave it.
    let after = entry.preview();
    assert_eq!(after.elements()[2..], before.elements()[2..]);
    assert_ne!(after.elements()[1], before.elements()[1]);
}

#[test]
fn stage3_coincident_points_do_not_break_the_fit() {
    let path = draw(CLOSED_CURVES, &[(100, 700); 4]).path;
    assert_eq!(path.elements().len(), 6);
    assert!(path.is_finite());
}
