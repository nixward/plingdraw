//! Stage 3 Verification Tests:
//! - The path edit menu, replaying a session in `!Draw` 1.47
//!
//! `!Draw` in RPCEmu loaded `data/draw147_path_menu_before.aff`, which has one path
//! for each case below. The menu entry named was chosen for each, and the result saved
//! as `draw147_path_menu_after.aff`.

use kurbo::{BezPath, PathEl, Point};
use plingdraw::drawfile::*;
use plingdraw::grid::{Grid, GridKind, GridSettings, GridUnit, ResolvedAxis};
use plingdraw::path_edit::{PathEdit, PathPoint, PointKind};
use plingdraw::path_entry::Coord;
use plingdraw::path_menu::{MenuEntry, entered_units};
use plingdraw::selection::HitScale;

const BEFORE: &[u8] = include_bytes!("data/draw147_path_menu_before.aff");
const AFTER: &[u8] = include_bytes!("data/draw147_path_menu_after.aff");

const SCALE: HitScale = HitScale {
    zoom: 1.0,
    pixel: (512, 512),
};

/// The paths follow the options and type 17 objects.
const FIRST: usize = 2;
const CURVE_TO_MOVE: usize = 5;
const ADD_TO_CURVE: usize = 9;

use MenuEntry::*;
use PointKind::{Control1, End};

/// The segment picked, the entry chosen, and the entries that were not greyed out:
/// Curve, Line, Move, Add, Delete, Flatten, Open, Shut (close) and Enter coordinate.
const CASES: [(usize, MenuEntry, &str); 20] = [
    (2, ChangeToCurve, "CMADFSE"),
    (1, ChangeToLine, "LADFSE"),
    (2, ChangeToLine, "CLDFSE"),
    (2, ChangeToCurve, "CLDFSE"),
    (2, ChangeToMove, "CMADFSE"),
    (2, ChangeToMove, "LMADFSE"),
    (2, ChangeToMove, "CMADFOE"),
    (2, ChangeToMove, "LMADFOE"),
    (2, AddPoint, "CADFSE"),
    (1, AddPoint, "LADFSE"),
    (2, DeleteSegment, "CMADFSE"),
    (4, DeleteSegment, "CADFOE"),
    (1, DeleteSegment, "CADFSE"),
    (1, DeleteSegment, "LADFOE"),
    (1, FlattenJoin, "LADFSE"),
    (1, FlattenJoin, "LADFSE"),
    (1, FlattenJoin, "CADFSE"),
    (2, FlattenJoin, "LADFOE"),
    (2, OpenPath, "CMADFOE"),
    (2, ClosePath, "CMADFSE"),
];

const LETTERS: [(MenuEntry, char); 9] = [
    (ChangeToCurve, 'C'),
    (ChangeToLine, 'L'),
    (ChangeToMove, 'M'),
    (AddPoint, 'A'),
    (DeleteSegment, 'D'),
    (FlattenJoin, 'F'),
    (OpenPath, 'O'),
    (ClosePath, 'S'),
    (EnterCoordinate, 'E'),
];

fn load(bytes: &[u8]) -> Vec<DrawObject> {
    DrawDocument::parse(bytes).unwrap().objects
}

fn elements(object: &DrawObject) -> &[PathEl] {
    match object {
        DrawObject::Path(path) => path.path.elements(),
        _ => panic!("not a path"),
    }
}

fn points(element: PathEl) -> Vec<Point> {
    match element {
        PathEl::MoveTo(p) | PathEl::LineTo(p) => vec![p],
        PathEl::CurveTo(a, b, c) => vec![a, b, c],
        _ => Vec::new(),
    }
}

/// Edits a path and picks one of its points by clicking on it.
fn pick(doc: &mut [DrawObject], object: usize, element: usize, kind: PointKind) -> PathEdit {
    let points = points(elements(&doc[object])[element]);
    let at = if kind == Control1 {
        points[0]
    } else {
        *points.last().unwrap()
    };
    let mut edit = PathEdit::open(doc, object, false).unwrap();
    assert!(edit.adjust_click(doc, (at.x as i32, at.y as i32), SCALE));
    assert_eq!(edit.picked().map(|p| p.kind), Some(kind));
    edit
}

fn choose(edit: &mut PathEdit, doc: &mut Vec<DrawObject>, entry: MenuEntry, locked: bool) -> bool {
    let grid = GridSettings::default().resolve(1.0);
    match entry {
        ChangeToCurve => edit.change_to_curve(doc),
        ChangeToLine => edit.change_to_line(doc),
        ChangeToMove => edit.change_to_move(doc),
        AddPoint => edit.add_point(doc),
        DeleteSegment => return edit.delete_segment(doc),
        FlattenJoin => edit.flatten_join(doc),
        OpenPath => edit.open_path(doc, &grid, locked),
        ClosePath => edit.close_path(doc),
        EnterCoordinate => unreachable!("needs a coordinate"),
        SnapToGrid => edit.snap_to_grid(doc, &grid),
    }
    true
}

fn inches(x: f64, y: f64) -> Coord {
    let units = |v| entered_units(v, GridUnit::Inch).unwrap();
    (units(x), units(y))
}

fn single(path: BezPath) -> Vec<DrawObject> {
    vec![DrawObject::Path(PathObject {
        bbox: DrawBBox::from_kurbo_rect(kurbo::Shape::bounding_box(&path)),
        fill: DrawColor::TRANSPARENT,
        outline: DrawColor::BLACK,
        outline_width: 0,
        style: PathStyle::default(),
        path,
    })]
}

fn lines(points: &[(f64, f64)], closed: bool) -> BezPath {
    let mut path = BezPath::new();
    path.move_to(points[0]);
    points[1..].iter().for_each(|&p| path.line_to(p));
    if closed {
        path.close_path();
    }
    path
}

#[test]
fn stage3_path_menu_session_matches_draw() {
    let mut doc = load(BEFORE);
    let mut expected = load(AFTER);

    // The one deliberate difference: `!Draw` puts the move at the curve's first control
    // point, and the port at its end.
    let PathEl::CurveTo(control, _, end) = elements(&doc[FIRST + CURVE_TO_MOVE])[2] else {
        panic!("not a curve");
    };
    let DrawObject::Path(theirs) = &mut expected[FIRST + CURVE_TO_MOVE] else {
        panic!("not a path");
    };
    let moved = &mut theirs.path.elements_mut()[2];
    assert_eq!(*moved, PathEl::MoveTo(control));
    *moved = PathEl::MoveTo(end);

    for (case, &(element, entry, _)) in CASES.iter().enumerate() {
        let mut edit = pick(&mut doc, FIRST + case, element, End);
        assert!(choose(&mut edit, &mut doc, entry, false));
        edit.leave(&mut doc);
    }
    let next = FIRST + CASES.len();
    // The rest are, in the file: snap to grid, two coordinates, then opening a path
    // with the grid locked, and deleting the only segment of the last path.
    let mut edit = pick(&mut doc, next + 1, 1, End);
    edit.enter_coordinate(&mut doc, inches(1.7, 2.7501));
    let mut edit = pick(&mut doc, next + 2, 2, Control1);
    edit.enter_coordinate(&mut doc, inches(2.45, 3.03));
    let mut edit = pick(&mut doc, next, 1, End);
    choose(&mut edit, &mut doc, SnapToGrid, true);
    let mut edit = pick(&mut doc, next + 3, 2, End);
    choose(&mut edit, &mut doc, OpenPath, true);
    let mut edit = pick(&mut doc, next + 4, 1, End);
    assert!(!choose(&mut edit, &mut doc, DeleteSegment, true));

    assert_eq!(doc.len(), expected.len());
    let mut wrong = Vec::new();
    for index in FIRST..doc.len() {
        let (ours, theirs) = (elements(&doc[index]), elements(&expected[index]));
        // `!Draw` truncates each step of dividing a curve, and `kurbo` does not.
        let slack = if index == FIRST + ADD_TO_CURVE {
            1.0
        } else {
            0.0
        };
        let same = ours.len() == theirs.len()
            && ours.iter().zip(theirs).all(|(a, b)| {
                std::mem::discriminant(a) == std::mem::discriminant(b)
                    && points(*a)
                        .iter()
                        .zip(points(*b))
                        .all(|(a, b)| (a.x - b.x).abs() <= slack && (a.y - b.y).abs() <= slack)
            });
        if !same {
            wrong.push(format!("{}:\n  {ours:?}\n  {theirs:?}", index - FIRST));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn stage3_splitting_at_a_curve_leaves_the_other_segments_in_place() {
    let mut path = lines(&[(0.0, 0.0), (20_000.0, 0.0)], false);
    path.curve_to((20_000.0, 30_000.0), (60_000.0, 30_000.0), (60_000.0, 0.0));
    path.line_to((90_000.0, 0.0));
    let mut doc = single(path);
    let mut edit = pick(&mut doc, 0, 2, End);
    edit.change_to_move(&mut doc);

    let mut expected = lines(&[(0.0, 0.0), (20_000.0, 0.0)], false);
    expected.move_to((60_000.0, 0.0));
    expected.line_to((90_000.0, 0.0));
    assert_eq!(elements(&doc[0]), expected.elements());
    assert_eq!(edit.coordinate(&doc), Some((60_000, 0)));
}

#[test]
fn stage3_path_menu_greys_out_entries_that_would_do_nothing() {
    let mut doc = load(BEFORE);
    for (case, &(element, _, expected)) in CASES.iter().enumerate() {
        let edit = pick(&mut doc, FIRST + case, element, End);
        let available: String = LETTERS
            .iter()
            .filter(|(entry, _)| edit.is_available(&doc, *entry, false))
            .map(|(_, letter)| letter)
            .collect();
        // `!Draw` lets a move be deleted and flattened, which does nothing.
        let is_move = matches!(elements(&doc[FIRST + case])[element], PathEl::MoveTo(_));
        let expected = if is_move {
            expected.replace("DF", "")
        } else {
            expected.to_owned()
        };
        assert_eq!(available, expected, "case {case}");
        assert!(!edit.is_available(&doc, SnapToGrid, false));
        assert!(edit.is_available(&doc, SnapToGrid, true));
    }

    // Nothing picked, as when editing starts from the Select menu.
    let edit = PathEdit::open(&doc, FIRST, true).unwrap();
    assert!(
        LETTERS
            .iter()
            .all(|(e, _)| !edit.is_available(&doc, *e, true))
    );
    assert!(edit.is_available(&doc, SnapToGrid, true));

    // The first move of a path has nothing before it to join to.
    let edit = pick(&mut doc, FIRST, 0, End);
    assert!(!edit.is_available(&doc, ChangeToCurve, false));
    assert!(!edit.is_available(&doc, ChangeToLine, false));
}

#[test]
fn stage3_unavailable_entries_change_nothing() {
    let path = lines(&[(0.0, 0.0), (50_000.0, 0.0), (50_000.0, 50_000.0)], false);
    let original = single(path);
    for entry in [
        ChangeToCurve,
        ChangeToMove,
        AddPoint,
        DeleteSegment,
        OpenPath,
    ] {
        let mut doc = original.clone();
        let mut edit = pick(&mut doc, 0, 0, End);
        assert!(choose(&mut edit, &mut doc, entry, false));
        assert_eq!(elements(&doc[0]), elements(&original[0]), "{entry:?}");
    }
}

#[test]
fn stage3_a_point_that_exists_is_picked_after_each_change() {
    let end_of = |element| Some(PathPoint { element, kind: End });
    let corners = [
        (0.0, 0.0),
        (50_000.0, 0.0),
        (50_000.0, 50_000.0),
        (0.0, 50_000.0),
    ];

    // Deleting picks the next segment, or the first if the path closes there.
    let mut doc = single(lines(&corners, false));
    let mut edit = pick(&mut doc, 0, 1, End);
    assert!(edit.delete_segment(&mut doc));
    assert_eq!(edit.picked(), end_of(1));
    let mut doc = single(lines(&corners, true));
    let mut edit = pick(&mut doc, 0, 3, End);
    assert!(edit.delete_segment(&mut doc));
    assert_eq!(edit.picked(), end_of(1));
    assert_eq!(
        elements(&doc[0])[0],
        PathEl::MoveTo(Point::new(50_000.0, 50_000.0))
    );

    // At the end of an open path there is nothing to pick.
    let mut doc = single(lines(&corners, false));
    let mut edit = pick(&mut doc, 0, 3, End);
    assert!(edit.delete_segment(&mut doc));
    assert_eq!(edit.picked(), None);

    // Entries can be repeated without picking again.
    let mut doc = single(lines(&corners, false));
    let mut edit = pick(&mut doc, 0, 2, End);
    edit.add_point(&mut doc);
    edit.add_point(&mut doc);
    assert_eq!(edit.coordinate(&doc), Some((50_000, 12_500)));
    assert_eq!(elements(&doc[0]).len(), 6);
}

#[test]
fn stage3_entered_coordinates_are_rounded_and_limited() {
    assert_eq!(entered_units(1.0, GridUnit::Centimetre), Some(18_144));
    // Rounds by adding a half and truncating, which is off by one below zero.
    assert_eq!(entered_units(1.75 / 46_080.0, GridUnit::Inch), Some(2));
    assert_eq!(entered_units(-1.75 / 46_080.0, GridUnit::Inch), Some(-1));
    let largest = 7_339_776.0 / 46_080.0;
    assert_eq!(entered_units(largest, GridUnit::Inch), Some(7_339_776));
    assert_eq!(entered_units(largest + 0.001, GridUnit::Inch), None);

    let mut doc = single(lines(&[(0.0, 0.0), (50_000.0, 0.0)], false));
    let mut edit = pick(&mut doc, 0, 1, End);
    for (x, moves) in [
        (4_310_472, false),
        (4_310_471, true),
        (-2_155_236, false),
        (-2_155_235, true),
    ] {
        edit.enter_coordinate(&mut doc, (x, 0));
        assert_eq!(edit.coordinate(&doc) == Some((x, 0)), moves, "{x}");
    }
}

#[test]
fn stage3_snapping_moves_control_points_with_their_nodes() {
    let axis = ResolvedAxis {
        spacing: 1000.0,
        divisions: 1,
    };
    let grid = Grid {
        kind: GridKind::Rectangular,
        x: axis,
        y: axis,
    };
    let mut path = BezPath::new();
    path.move_to((90.0, 0.0));
    path.curve_to((5000.0, 7.0), (8000.0, 7.0), (10_200.0, 0.0));
    let mut doc = single(path);
    let mut edit = PathEdit::open(&doc, 0, false).unwrap();
    edit.snap_to_grid(&mut doc, &grid);
    let expected = PathEl::CurveTo(
        (4910.0, 7.0).into(),
        (7800.0, 7.0).into(),
        (10_000.0, 0.0).into(),
    );
    assert_eq!(elements(&doc[0]), [PathEl::MoveTo(Point::ZERO), expected]);
}
