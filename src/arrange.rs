//! The Select menu's changes to whole objects, ported from `!Draw` 1.47: Duplicate,
//! Delete, Front, Back, Group, Ungroup, Justify and Snap to grid.
//!
//! Each one leaves its result selected, so that another can follow. Objects keep
//! their order relative to each other. An empty selection changes nothing.

use crate::drawfile::{DrawObject, GroupObject};
use crate::grid::Grid;
use crate::path_entry::Coord;
use crate::selection::{Selection, selectable_bbox};
use crate::transform::{TRANSFORMED_TEXT, field, read_coord, translate, translate_object, union};
use kurbo::PathEl;

/// Name given to a new group: spaces, which `!Draw` never shows (`0x3ab94`).
const GROUP_NAME: [u8; 12] = [b' '; 12];

/// Where Justify lines up the objects in a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Justify {
    Left,
    Centre,
    Right,
    Top,
    Middle,
    Bottom,
}

/// Copies the selection to the front, displaced by `by`, and selects the copies (`0x21938`).
///
/// `!Draw` displaces them by [`Grid::nudge`].
pub fn duplicate(doc: &mut Vec<DrawObject>, selection: &mut Selection, by: Coord) {
    let copies: Vec<_> = selection
        .objects()
        .iter()
        .filter_map(|&index| doc.get(index).cloned())
        .collect();
    insert_selected(doc, selection, doc.len(), copies);
    translate(doc, selection, by);
}

/// Removes the selected objects (`0x21808`).
pub fn delete(doc: &mut Vec<DrawObject>, selection: &mut Selection) {
    take(doc, selection);
}

/// Moves the selection in front of everything else (`0x21918`).
pub fn bring_to_front(doc: &mut Vec<DrawObject>, selection: &mut Selection) {
    let objects = take(doc, selection);
    insert_selected(doc, selection, doc.len(), objects);
}

/// Moves the selection behind everything else (`0x21928`).
///
/// The font table and options stay at the start of the drawing.
pub fn send_to_back(doc: &mut Vec<DrawObject>, selection: &mut Selection) {
    let objects = take(doc, selection);
    let back = doc
        .iter()
        .position(|object| selectable_bbox(object).is_some())
        .unwrap_or(doc.len());
    insert_selected(doc, selection, back, objects);
}

/// Puts the selection in a new group at the front (`0x21a6c`).
///
/// Nothing happens with fewer than two objects (`0x190a0`).
pub fn group(doc: &mut Vec<DrawObject>, selection: &mut Selection) {
    let boxes = selection
        .objects()
        .iter()
        .filter_map(|&index| selectable_bbox(doc.get(index)?));
    let Some(bbox) = union(boxes) else { return };
    if selection.objects().len() < 2 {
        return;
    }
    let group = DrawObject::Group(GroupObject {
        bbox,
        name: GROUP_NAME,
        children: take(doc, selection),
    });
    insert_selected(doc, selection, doc.len(), vec![group]);
}

/// Replaces each selected group with its contents, which become selected (`0x21b88`).
///
/// Groups inside it stay as they are, and so do other selected objects.
pub fn ungroup(doc: &mut Vec<DrawObject>, selection: &mut Selection) {
    let before = std::mem::take(selection);
    for (index, object) in std::mem::take(doc).into_iter().enumerate() {
        let start = doc.len();
        let selected = before.contains(index);
        match object {
            DrawObject::Group(group) if selected => doc.extend(group.children),
            other => doc.push(other),
        }
        if selected {
            (start..doc.len()).for_each(|i| selection.add(i));
        }
    }
}

/// Lines up the contents of each selected group with an edge or the middle of the
/// group (`0x211ac`).
///
/// A group inside it moves as a whole. Other selected objects do not move.
pub fn justify(doc: &mut [DrawObject], selection: &Selection, to: Justify) {
    for &index in selection.objects() {
        let Some(DrawObject::Group(group)) = doc.get_mut(index) else {
            continue;
        };
        let outer = group.bbox;
        for child in &mut group.children {
            let Some(inner) = selectable_bbox(child) else {
                continue;
            };
            let by = match to {
                Justify::Left => (outer.x0 - inner.x0, 0),
                Justify::Centre => (middle(outer.x0, outer.x1) - middle(inner.x0, inner.x1), 0),
                Justify::Right => (outer.x1 - inner.x1, 0),
                Justify::Top => (0, outer.y1 - inner.y1),
                Justify::Middle => (0, middle(outer.y0, outer.y1) - middle(inner.y0, inner.y1)),
                Justify::Bottom => (0, outer.y0 - inner.y0),
            };
            translate_object(child, by);
        }
        if let Some(bbox) = union(group.children.iter().filter_map(selectable_bbox)) {
            group.bbox = bbox;
        }
    }
}

/// Moves each selected object so that one point of it is on the grid (`0x28df0`).
///
/// `!Draw` offers this only while the grid is shown or locked.
pub fn snap_to_grid(doc: &mut [DrawObject], selection: &Selection, grid: &Grid) {
    for &index in selection.objects() {
        let Some(object) = doc.get_mut(index) else {
            continue;
        };
        if let Some((x, y)) = anchor(object) {
            let (to_x, to_y) = grid.snap(x, y);
            translate_object(object, (to_x - x, to_y - y));
        }
    }
}

/// The point of an object that goes on the grid (`0x287f4`): the baseline of text, the
/// start of a path, or the top left of anything else.
fn anchor(object: &DrawObject) -> Option<Coord> {
    match object {
        DrawObject::Text(text) => Some((text.baseline_x, text.baseline_y)),
        DrawObject::Path(path) => match path.path.elements().first() {
            Some(PathEl::MoveTo(start)) => Some((start.x as i32, start.y as i32)),
            _ => None,
        },
        DrawObject::Raw {
            object_type: TRANSFORMED_TEXT,
            payload,
            ..
        } if payload.len() >= field::TEXT_STRING => Some(read_coord(payload, field::TEXT_BASELINE)),
        _ => selectable_bbox(object).map(|bbox| (bbox.x0, bbox.y1)),
    }
}

/// Middle of a range, truncated as `!Draw` does.
fn middle(low: i32, high: i32) -> i32 {
    ((i64::from(low) + i64::from(high)) / 2) as i32
}

/// Takes the selected objects out of the drawing, leaving nothing selected.
fn take(doc: &mut Vec<DrawObject>, selection: &mut Selection) -> Vec<DrawObject> {
    let selected = std::mem::take(selection);
    let (mut taken, mut kept) = (Vec::new(), Vec::new());
    for (index, object) in std::mem::take(doc).into_iter().enumerate() {
        if selected.contains(index) {
            taken.push(object);
        } else {
            kept.push(object);
        }
    }
    *doc = kept;
    taken
}

/// Inserts objects and selects only them.
fn insert_selected(
    doc: &mut Vec<DrawObject>,
    selection: &mut Selection,
    at: usize,
    objects: Vec<DrawObject>,
) {
    selection.clear();
    (at..at + objects.len()).for_each(|index| selection.add(index));
    doc.splice(at..at, objects);
}
