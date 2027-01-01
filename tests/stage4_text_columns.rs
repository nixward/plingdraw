//! Stage 4 Verification Tests:
//! - Selecting, moving and stretching one column of a text area

use plingdraw::drawfile::*;
use plingdraw::history::{History, Tool};
use plingdraw::path_entry::Coord;
use plingdraw::select_tool::{Pointer, SelectTool};
use plingdraw::selection::{HitScale, Selection};
use plingdraw::transform::{NoFonts, Rotation, rotate};

/// The text area in this drawing, which `!Draw` saved, has three columns.
fn drawing() -> Vec<DrawObject> {
    let bytes = include_bytes!("data/draw147_insert_3.aff");
    let mut objects = DrawDocument::parse(bytes).unwrap().objects;
    objects.retain(|object| matches!(object, DrawObject::Raw { object_type: 9, .. }));
    // Something below it.
    let below = raw(5, [-20_000, -20_000, 300_000, 90_000], &[]);
    objects.insert(0, below);
    objects
}

fn raw(object_type: u32, edges: [i32; 4], rest: &[u8]) -> DrawObject {
    let mut payload: Vec<u8> = edges.iter().flat_map(|edge| edge.to_le_bytes()).collect();
    payload.extend(rest);
    let [x0, y0, x1, y1] = edges;
    DrawObject::Raw {
        object_type,
        bbox: Some(DrawBBox { x0, y0, x1, y1 }),
        payload: payload.into(),
    }
}

/// The box of the text area, then those of its columns.
fn boxes(objects: &[DrawObject]) -> Vec<[i32; 4]> {
    let DrawObject::Raw { bbox, payload, .. } = &objects[1] else {
        panic!("not a text area")
    };
    let bbox = bbox.unwrap();
    let word = |at: usize| i32::from_le_bytes(payload[at..at + 4].try_into().unwrap());
    let edges = |at: usize| [0, 4, 8, 12].map(|edge| word(at + edge));
    assert_eq!(edges(0), [bbox.x0, bbox.y0, bbox.x1, bbox.y1]);
    let columns = (16..).step_by(24).take_while(|&at| word(at) == 10);
    std::iter::once(edges(0))
        .chain(columns.map(|at| edges(at + 8)))
        .collect()
}

fn at(at: Coord) -> Pointer {
    Pointer { at, snapped: at }
}

const SCALE: HitScale = HitScale {
    zoom: 1.0,
    pixel: (512, 512),
};
const WIDTH: i32 = 69_120;
const MARGIN: i32 = 9216;
/// The left of the second column.
const SECOND: i32 = WIDTH + 11_520;
const IN_SECOND: Coord = (SECOND + 1000, 1000);

fn with_second_selected() -> (Vec<DrawObject>, SelectTool) {
    let objects = drawing();
    let mut tool = SelectTool::default();
    assert!(tool.press(&objects, IN_SECOND, SCALE).is_some());
    assert_eq!(tool.selection().column_of(1), None);
    assert!(tool.double_click(&objects, IN_SECOND, SCALE).is_some());
    assert_eq!(tool.selection().objects(), [1]);
    assert_eq!(tool.selection().column_of(1), Some(1));
    (objects, tool)
}

fn drag(objects: &mut [DrawObject], tool: &mut SelectTool, from: Coord, to: Coord) -> bool {
    tool.start_drag(objects, at(from), SCALE, false);
    tool.drag_to(at(to));
    tool.release(objects, &NoFonts).unwrap().is_some()
}

#[test]
fn stage4_a_column_moves_and_the_area_follows() {
    let (mut objects, mut tool) = with_second_selected();
    let before = boxes(&objects);
    assert_eq!(before.len(), 4);
    assert_eq!(before[2], [SECOND, 0, SECOND + WIDTH, WIDTH]);

    assert!(drag(
        &mut objects,
        &mut tool,
        IN_SECOND,
        (IN_SECOND.0, 200_000)
    ));
    let after = boxes(&objects);
    assert_eq!(after[2], [SECOND, 199_000, SECOND + WIDTH, WIDTH + 199_000]);
    assert_eq!((after[1], after[3]), (before[1], before[3]));
    let [x0, y0, x1, _] = before[0];
    assert_eq!(after[0], [x0, y0, x1, WIDTH + 199_000 + MARGIN]);
    assert_eq!(tool.selection().column_of(1), Some(1));
}

#[test]
fn stage4_moving_a_column_can_be_undone() {
    let (mut objects, mut tool) = with_second_selected();
    let before = objects.clone();
    let mut history = History::default();
    tool.start_drag(&objects, at(IN_SECOND), SCALE, false);
    tool.drag_to(at((0, -50_000)));
    history.push(tool.release(&mut objects, &NoFonts).unwrap().unwrap());
    let after = objects.clone();
    assert_ne!(before, after);
    let mut current = Tool::Select;
    history.undo(&mut objects, tool.selection_mut(), &mut current);
    assert_eq!(objects, before);
    history.redo(&mut objects, tool.selection_mut(), &mut current);
    assert_eq!(objects, after);
}

#[test]
fn stage4_a_column_stretches_from_its_own_corner() {
    let (mut objects, mut tool) = with_second_selected();
    let before = boxes(&objects);
    // The handle is at the bottom right of the column, and not of the area.
    let handle = (SECOND + WIDTH + 1000, -1000);
    let to = (handle.0 + WIDTH, handle.1 + WIDTH / 2);
    assert_eq!(tool.outlines(&objects).len(), 0);
    assert!(drag(&mut objects, &mut tool, handle, to));
    let after = boxes(&objects);
    assert_eq!(after[2], [SECOND, WIDTH / 2, SECOND + 2 * WIDTH, WIDTH]);
    assert_eq!((after[1], after[3]), (before[1], before[3]));

    // It has no handle for rotating, and stays as it is when other objects turn.
    assert!(
        tool.part_at(&objects, (SECOND + 2 * WIDTH + 1000, WIDTH + 1000), SCALE)
            .is_none()
    );
    let now = objects.clone();
    let turn = Rotation { sin: 1.0, cos: 0.0 };
    rotate(&mut objects, tool.selection(), turn, &NoFonts);
    assert_eq!(objects, now);
}

/// In `!Draw` the third goes back to the area: see `docs/fixes.md`.
#[test]
fn stage4_double_clicks_go_through_the_column_to_what_is_below() {
    let (objects, mut tool) = with_second_selected();
    let mut next = |at| {
        assert!(tool.double_click(&objects, at, SCALE).is_some());
        let object = tool.selection().objects()[0];
        (object, tool.selection().column_of(object))
    };
    assert_eq!(next(IN_SECOND), (0, None));
    assert_eq!(next(IN_SECOND), (1, None));
    assert_eq!(next(IN_SECOND), (1, Some(1)));
    assert_eq!(next(IN_SECOND), (0, None));
    // Between two columns there is only the area.
    let between = (WIDTH + 5000, 1000);
    assert_eq!(next(between), (1, None));
    assert_eq!(next(between), (0, None));

    // With nothing below, it goes back to the area.
    let mut objects = objects;
    objects.remove(0);
    let mut selection = Selection::default();
    selection.click(&objects, IN_SECOND, SCALE);
    for column in [Some(1), None, Some(1)] {
        assert!(selection.double_click(&objects, IN_SECOND, SCALE));
        assert_eq!(selection.column_of(0), column);
    }
}

#[test]
fn stage4_clicking_elsewhere_in_the_area_selects_all_of_it() {
    let (objects, mut tool) = with_second_selected();
    // A click on the column itself keeps it, so that it can be dragged.
    assert!(tool.press(&objects, IN_SECOND, SCALE).is_none());
    assert_eq!(tool.selection().column_of(1), Some(1));
    assert!(tool.press(&objects, (1000, 1000), SCALE).is_some());
    assert_eq!(tool.selection().objects(), [1]);
    assert_eq!(tool.selection().column_of(1), None);
}

#[test]
fn stage4_an_area_with_one_column_has_none_to_select() {
    let bytes = include_bytes!("data/draw147_style_before.aff");
    let objects = DrawDocument::parse(bytes).unwrap().objects;
    let index = objects
        .iter()
        .position(|object| matches!(object, DrawObject::Raw { object_type: 9, .. }))
        .unwrap();
    let DrawObject::Raw { bbox, .. } = &objects[index] else {
        unreachable!()
    };
    let bbox = bbox.unwrap();
    let inside = (bbox.x0 + 100, bbox.y0 + 100);
    let mut selection = Selection::default();
    selection.add(index);
    selection.double_click(&objects, inside, SCALE);
    assert_eq!(selection.column_of(index), None);
}
