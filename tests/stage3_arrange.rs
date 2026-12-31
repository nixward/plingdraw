//! Stage 3 Verification Tests:
//! - Select menu operations, compared with the same ones made in `!Draw` 1.47
//!
//! The session in RPCEmu started from `data/draw147_transform_0.aff` and saved a
//! `draw147_arrange_*.aff` file after each step. Each test repeats one step.

use plingdraw::arrange::{self, Justify};
use plingdraw::drawfile::*;
use plingdraw::grid::GridSettings;
use plingdraw::selection::Selection;

macro_rules! step {
    ($name:literal) => {
        load(include_bytes!(concat!(
            "data/draw147_arrange_",
            $name,
            ".aff"
        )))
    };
}

/// Before this are the tables and options, which cannot be selected.
const FIRST: usize = 3;

fn load(bytes: &[u8]) -> Vec<DrawObject> {
    DrawDocument::parse(bytes).unwrap().objects
}

fn start() -> Vec<DrawObject> {
    load(include_bytes!("data/draw147_transform_0.aff"))
}

fn select(objects: impl IntoIterator<Item = usize>) -> Selection {
    let mut selection = Selection::default();
    objects.into_iter().for_each(|i| selection.add(i));
    selection
}

/// Compares everything but the options, which record whether the grid is shown.
fn assert_same(ours: &[DrawObject], draw: &[DrawObject]) {
    assert_eq!(ours[FIRST..], draw[FIRST..]);
}

#[test]
fn stage3_front_matches_draw() {
    // The triangle and the system font text.
    let (mut doc, mut selection) = (start(), select([4, 6]));
    arrange::bring_to_front(&mut doc, &mut selection);
    assert_same(&doc, &step!("front"));
    assert_eq!(selection, select([7, 8]));
}

#[test]
fn stage3_back_matches_draw_and_stays_after_the_tables() {
    let (mut doc, mut selection) = (step!("front"), select([7, 8]));
    arrange::send_to_back(&mut doc, &mut selection);
    assert_eq!(doc, step!("back"));
    assert_eq!(selection, select([3, 4]));
}

#[test]
fn stage3_duplicate_matches_draw() {
    let (mut doc, mut selection) = (step!("back"), select([3, 4]));
    let by = GridSettings::default().resolve(1.0).nudge(false);
    arrange::duplicate(&mut doc, &mut selection, by);
    assert_same(&doc, &step!("dup"));
    assert_eq!(selection, select([9, 10]));
}

#[test]
fn stage3_group_matches_draw() {
    let (mut doc, mut selection) = (step!("dup"), select([9, 10]));
    arrange::group(&mut doc, &mut selection);
    assert_same(&doc, &step!("group"));
    assert_eq!(selection, select([9]));
}

#[test]
fn stage3_snap_to_grid_matches_draw() {
    let mut doc = step!("group");
    let all = select(FIRST..doc.len());
    arrange::snap_to_grid(&mut doc, &all, &GridSettings::default().resolve(1.0));
    assert_same(&doc, &step!("snap"));
}

#[test]
fn stage3_justify_matches_draw() {
    let (mut doc, mut selection) = (step!("snap"), select(FIRST..10));
    arrange::group(&mut doc, &mut selection);
    for (to, expected) in [
        (Justify::Centre, step!("centre")),
        (Justify::Middle, step!("middle")),
        (Justify::Right, step!("right")),
        (Justify::Top, step!("top")),
        (Justify::Left, step!("left")),
        (Justify::Bottom, step!("bottom")),
    ] {
        arrange::justify(&mut doc, &selection, to);
        assert_same(&doc, &expected);
    }
}

#[test]
fn stage3_ungroup_opens_one_level_like_draw() {
    let (mut doc, mut selection) = (step!("bottom"), select([3]));
    arrange::ungroup(&mut doc, &mut selection);
    assert_same(&doc, &step!("ungroup"));
    assert_eq!(selection, select(FIRST..10));
}

/// From the code only: `!Draw` was not tried with several groups at once.
#[test]
fn stage3_ungroup_keeps_other_objects_selected_and_in_place() {
    let original = step!("group");
    let mut doc = original.clone();
    let mut selection = select([5, 8, 9]);
    arrange::ungroup(&mut doc, &mut selection);
    assert_eq!(doc[..8], original[..8]);
    assert_eq!(doc.len(), 8 + 4 + 2);
    assert_eq!(selection, select([5, 8, 9, 10, 11, 12, 13]));
}

#[test]
fn stage3_delete_removes_only_the_selection() {
    let (mut doc, mut selection) = (step!("dup"), select([9, 10]));
    arrange::delete(&mut doc, &mut selection);
    assert_same(&doc, &step!("back"));
    assert!(selection.is_empty());
}

#[test]
fn stage3_one_object_cannot_be_grouped() {
    let (mut doc, mut selection) = (start(), select([4]));
    arrange::group(&mut doc, &mut selection);
    assert_eq!(doc, start());
    assert_eq!(selection, select([4]));
}

#[test]
fn stage3_an_empty_selection_changes_nothing() {
    let (mut doc, mut none) = (start(), Selection::default());
    arrange::duplicate(&mut doc, &mut none, (9, 9));
    arrange::delete(&mut doc, &mut none);
    arrange::bring_to_front(&mut doc, &mut none);
    arrange::send_to_back(&mut doc, &mut none);
    arrange::group(&mut doc, &mut none);
    arrange::ungroup(&mut doc, &mut none);
    arrange::justify(&mut doc, &none, Justify::Left);
    arrange::snap_to_grid(&mut doc, &none, &GridSettings::default().resolve(1.0));
    assert_eq!(doc, start());
    assert!(none.is_empty());
}
