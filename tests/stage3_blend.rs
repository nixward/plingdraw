//! Stage 3 Verification Tests:
//! - Interpolate and Grade, compared with the same ones made in `!Draw` 1.47
//!
//! `data/draw147_blend_before.aff` was made for this test and holds four groups: two
//! alike with open paths, then two alike with closed ones. In RPCEmu, the first of each
//! two was interpolated and the second graded, with 7 gradations, in file order.

use kurbo::PathEl;
use plingdraw::blend::{Blend, MAX_GRADATIONS, blend, can_blend};
use plingdraw::drawfile::*;
use plingdraw::selection::Selection;

/// How far `!Draw`'s boxes may be from ours; it measures flattened curves.
const BOX_TOLERANCE: i32 = 15;
/// The same for dashes along a curve. Flattening turns their caps, and moves the points of
/// long triangles further.
const DASHED_BOX_TOLERANCE: i32 = 64;

fn before() -> Vec<DrawObject> {
    let bytes = include_bytes!("data/draw147_blend_before.aff");
    DrawDocument::parse(bytes).unwrap().objects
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

fn group_mut(object: &mut DrawObject) -> &mut GroupObject {
    match object {
        DrawObject::Group(group) => group,
        other => panic!("not a group: {other:?}"),
    }
}

fn path(object: &DrawObject) -> &PathObject {
    match object {
        DrawObject::Path(path) => path,
        other => panic!("not a path: {other:?}"),
    }
}

fn assert_box_near(ours: DrawBBox, draw: DrawBBox, tolerance: i32) {
    let sides = |b: DrawBBox| [b.x0, b.y0, b.x1, b.y1];
    let near = sides(ours)
        .into_iter()
        .zip(sides(draw))
        .all(|(a, b)| (a - b).abs() <= tolerance);
    assert!(near, "{ours:?} is not near {draw:?}");
}

#[test]
fn stage3_interpolate_and_grade_match_draw() {
    let mut doc = before();
    let first = doc
        .iter()
        .position(|object| matches!(object, DrawObject::Group(_)))
        .unwrap();
    // Each result goes to the front, so the next group takes its place.
    for kind in [
        Blend::Interpolate,
        Blend::Grade,
        Blend::Interpolate,
        Blend::Grade,
    ] {
        let mut selection = select([first]);
        assert!(can_blend(&doc, &selection));
        blend(&mut doc, &mut selection, kind, 7);
        assert_eq!(selection, select([doc.len() - 1]));
    }

    let bytes = include_bytes!("data/draw147_blend_after.aff");
    let draw = DrawDocument::parse(bytes).unwrap().objects;
    let groups = |doc: &[DrawObject]| -> Vec<GroupObject> {
        let groups = doc.iter().filter(|o| matches!(o, DrawObject::Group(_)));
        groups.map(|o| group(o).clone()).collect()
    };
    let (ours, draw) = (groups(&doc), groups(&draw));
    assert_eq!((ours.len(), draw.len()), (4, 4));
    for (g, (ours, draw)) in ours.iter().zip(&draw).enumerate() {
        assert_eq!(ours.name, draw.name);
        let tolerance = match path(&draw.children[0]).style.dash {
            Some(_) => DASHED_BOX_TOLERANCE,
            None => BOX_TOLERANCE,
        };
        assert_box_near(ours.bbox, draw.bbox, tolerance);
        assert_eq!((ours.children.len(), draw.children.len()), (7, 7));
        for (step, (ours, draw)) in ours.children.iter().zip(&draw.children).enumerate() {
            let (ours, draw) = (path(ours), path(draw));
            assert_box_near(ours.bbox, draw.bbox, tolerance);
            let same_box = PathObject {
                bbox: draw.bbox,
                ..ours.clone()
            };
            assert_eq!(&same_box, draw, "group {g}, step {step}");
        }
    }
}

#[test]
fn stage3_blend_needs_one_group_of_two_matching_paths() {
    let doc = before();
    assert!(can_blend(&doc, &select([0])));
    assert!(!can_blend(&doc, &select([])));
    assert!(!can_blend(&doc, &select([0, 1])));

    let mut three = before();
    let children = &mut group_mut(&mut three[0]).children;
    children.push(children[0].clone());
    assert!(!can_blend(&three, &select([0])));

    // An open path and a closed one.
    let mut mixed = before();
    let closed = group(&mixed[2]).children[0].clone();
    group_mut(&mut mixed[0]).children[1] = closed;
    let mut selection = select([0]);
    assert!(!can_blend(&mixed, &selection));
    let unchanged = mixed.clone();
    blend(&mut mixed, &mut selection, Blend::Grade, 7);
    assert_eq!(mixed, unchanged);
    assert_eq!(selection, select([0]));
}

#[test]
fn stage3_blend_limits_the_number_of_gradations() {
    for too_few in [0, 1] {
        let mut doc = before();
        blend(&mut doc, &mut select([0]), Blend::Interpolate, too_few);
        assert_eq!(doc, before());
    }
    for (typed, made) in [(2, 2), (MAX_GRADATIONS + 1, 255)] {
        let mut doc = before();
        blend(&mut doc, &mut select([0]), Blend::Interpolate, typed);
        assert_eq!(group(doc.last().unwrap()).children.len(), made);
    }
}

/// `!Draw` would write the wrong sizes here: see `docs/fixes.md`.
#[test]
fn stage3_grade_swaps_paths_with_different_dashes() {
    let mut doc = before();
    let dash = DashPattern {
        offset: 0,
        elements: vec![2000, 1000],
    };
    // The second path surrounds the first, so they are swapped.
    let DrawObject::Path(larger) = &mut group_mut(&mut doc[2]).children[1] else {
        panic!("not a path");
    };
    larger.style.dash = Some(dash.clone());
    blend(&mut doc, &mut select([2]), Blend::Grade, 7);

    let children = &group(doc.last().unwrap()).children;
    assert!(
        children
            .iter()
            .all(|child| path(child).style.dash.as_ref() == Some(&dash))
    );
    let mut document =
        DrawDocument::parse(include_bytes!("data/draw147_blend_before.aff")).unwrap();
    document.objects = doc;
    let reloaded = DrawDocument::parse(&document.to_bytes()).unwrap();
    assert_eq!(reloaded, document);
}

/// Halfway from -10 to -20 should be -15: see `docs/quirks.md`.
#[test]
fn stage3_blend_rounds_negative_values_like_draw() {
    let mut doc = before();
    for (child, x) in group_mut(&mut doc[0])
        .children
        .iter_mut()
        .zip([-10.0, -20.0])
    {
        let DrawObject::Path(path) = child else {
            panic!("not a path");
        };
        path.path = [
            PathEl::MoveTo((x, 0.0).into()),
            PathEl::LineTo((x, 99.0).into()),
        ]
        .into_iter()
        .collect();
    }
    blend(&mut doc, &mut select([0]), Blend::Interpolate, 2);
    let second = &group(doc.last().unwrap()).children[1];
    let start = path(second).path.elements()[0];
    assert_eq!(start, PathEl::MoveTo((-14.0, 0.0).into()));
}
