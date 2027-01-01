//! Editing the points of a path in the app.
//!
//! [`crate::path_edit`] and [`crate::path_menu`] do the work. This keeps what is needed to undo
//! it, and the drag in progress.

use crate::drawfile::DrawObject;
use crate::grid::Grid;
use crate::history::{History, Step, Tool};
use crate::path_edit::{PathEdit, PathPoint, PointDrag, path_in, point_at};
use crate::path_entry::Coord;
use crate::path_menu::MenuEntry;
use crate::selection::{HitScale, Selection};
use crate::transform::path_bbox;
use kurbo::BezPath;

/// The path being edited, from when editing starts until it finishes.
#[derive(Debug)]
pub struct PointTool {
    edit: PathEdit,
    /// The drag in progress, and the object before it.
    drag: Option<(PointDrag, DrawObject)>,
    /// The drawing when editing started.
    objects_before: Vec<DrawObject>,
    selection_before: Selection,
    /// The changes since then, which the drawing's own history gets as one step.
    changes: History,
    /// The path, once it is gone because its last segment was deleted.
    deleted: Option<usize>,
}

impl PointTool {
    /// Edits the only selected object, if it is a path, and clears the selection (`0x115bc`).
    pub fn open_selected(objects: &[DrawObject], selection: &mut Selection) -> Option<Self> {
        let object = selected_path(objects, selection)?;
        let edit = PathEdit::open(objects, object, true)?;
        Some(Self::new(edit, objects, std::mem::take(selection)))
    }

    /// Whether [`Self::enter`] would find a path here.
    pub fn can_enter(objects: &[DrawObject], at: Coord, scale: HitScale) -> bool {
        PathEdit::enter(objects, at, scale).is_some()
    }

    /// Edits the path here with a drawing tool in use and nothing entered yet. That is a click with
    /// ADJUST in `!Draw` (`0x13698`).
    pub fn enter(objects: &[DrawObject], at: Coord, scale: HitScale) -> Option<Self> {
        let edit = PathEdit::enter(objects, at, scale)?;
        Some(Self::new(edit, objects, Selection::default()))
    }

    fn new(edit: PathEdit, objects: &[DrawObject], selection_before: Selection) -> Self {
        Self {
            edit,
            drag: None,
            objects_before: objects.to_vec(),
            selection_before,
            changes: History::default(),
            deleted: None,
        }
    }

    /// The index of the path.
    pub fn object(&self) -> usize {
        self.edit.object()
    }

    pub fn path<'a>(&self, objects: &'a [DrawObject]) -> Option<&'a BezPath> {
        Some(&path_in(objects, self.edit.object())?.path)
    }

    pub fn picked(&self) -> Option<PathPoint> {
        self.edit.picked()
    }

    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Whether a drag from here would move a point.
    pub fn is_on_point(&self, objects: &[DrawObject], at: Coord, scale: HitScale) -> bool {
        self.path(objects)
            .is_some_and(|path| point_at(path, at, scale).is_some())
    }

    /// Picks the point here for the menu. If there is none, the one that is picked stays so.
    pub fn pick_for_menu(&mut self, objects: &[DrawObject], at: Coord, scale: HitScale) {
        if self.is_on_point(objects, at, scale) {
            self.edit.pick(objects, at, scale);
        }
    }

    /// The left button is pressed. It picks a point or goes on to another path, and a second press
    /// goes on to the path below. Returns false if there is nothing here, which finishes editing.
    #[must_use]
    pub fn press(
        &mut self,
        objects: &mut [DrawObject],
        at: Coord,
        scale: HitScale,
        double: bool,
    ) -> bool {
        if double {
            self.edit.adjust_double_click(objects, at, scale);
            return true;
        }
        self.edit.adjust_click(objects, at, scale)
    }

    /// Starts a drag, if there is a point at `at`, which must not be snapped.
    pub fn start_drag(
        &mut self,
        objects: &[DrawObject],
        at: Coord,
        scale: HitScale,
        paired: bool,
    ) -> bool {
        let drag = self.edit.drag(objects, at, scale, paired);
        self.drag = drag.map(|drag| (drag, objects[self.edit.object()].clone()));
        self.drag.is_some()
    }

    /// `to` must be snapped if the grid is locked.
    pub fn drag_to(&self, objects: &mut [DrawObject], to: Coord) {
        if let Some((drag, _)) = &self.drag {
            drag.pointer_moved(objects, to);
        }
    }

    /// Drops the drag and puts the path back as it was. `!Draw` leaves the point where it was
    /// dragged to (`0x8518`): see `docs/fixes.md`.
    pub fn cancel_drag(&mut self, objects: &mut [DrawObject]) {
        if let Some((_, before)) = self.drag.take()
            && let Some(object) = objects.get_mut(self.edit.object())
        {
            *object = before;
        }
    }

    /// Ends the drag. The point stays where it is.
    pub fn end_drag(&mut self, objects: &[DrawObject]) {
        if let Some((_, before)) = self.drag.take() {
            self.record(objects, before);
        }
    }

    /// Whether an entry of the menu can be chosen. `grid_in_use` is whether the grid is shown or
    /// locked.
    pub fn can_choose(&self, objects: &[DrawObject], entry: MenuEntry, grid_in_use: bool) -> bool {
        !self.is_dragging() && self.edit.is_available(objects, entry, grid_in_use)
    }

    /// Does what an entry of the menu is for, if it can be chosen. Entering a coordinate needs
    /// [`Self::move_to`] instead. Returns false if that leaves nothing to edit.
    #[must_use]
    pub fn choose(
        &mut self,
        objects: &mut Vec<DrawObject>,
        entry: MenuEntry,
        grid: &Grid,
        locked: bool,
    ) -> bool {
        let object = self.edit.object();
        let Some(before) = objects.get(object).cloned() else {
            return false;
        };
        match entry {
            MenuEntry::ChangeToCurve => self.edit.change_to_curve(objects),
            MenuEntry::ChangeToLine => self.edit.change_to_line(objects),
            MenuEntry::ChangeToMove => self.edit.change_to_move(objects),
            MenuEntry::AddPoint => self.edit.add_point(objects),
            MenuEntry::DeleteSegment => {
                if !self.edit.delete_segment(objects) {
                    self.deleted = Some(object);
                    return false;
                }
            }
            MenuEntry::FlattenJoin => self.edit.flatten_join(objects),
            MenuEntry::OpenPath => self.edit.open_path(objects, grid, locked),
            MenuEntry::ClosePath => self.edit.close_path(objects),
            MenuEntry::SnapToGrid => self.edit.snap_to_grid(objects, grid),
            MenuEntry::EnterCoordinate => {}
        }
        self.record(objects, before);
        true
    }

    /// Where the picked point is.
    pub fn coordinate(&self, objects: &[DrawObject]) -> Option<Coord> {
        self.edit.coordinate(objects)
    }

    /// Moves the picked point to a position that was typed.
    pub fn move_to(&mut self, objects: &mut [DrawObject], to: Coord) {
        if let Some(before) = objects.get(self.edit.object()).cloned() {
            self.edit.enter_coordinate(objects, to);
            self.record(objects, before);
        }
    }

    fn record(&mut self, objects: &[DrawObject], before: DrawObject) {
        let object = self.edit.object();
        if objects.get(object) != Some(&before) {
            self.changes.push(Step::Change(vec![(object, before)]));
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.is_dragging() && self.changes.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        !self.is_dragging() && self.changes.can_redo()
    }

    /// Reverses the last change since editing started.
    pub fn undo(&mut self, objects: &mut Vec<DrawObject>) {
        if self.can_undo() {
            self.changes
                .undo(objects, &mut Selection::default(), &mut Tool::default());
        }
    }

    pub fn redo(&mut self, objects: &mut Vec<DrawObject>) {
        if self.can_redo() {
            self.changes
                .redo(objects, &mut Selection::default(), &mut Tool::default());
        }
    }

    /// Recalculates the boxes of the paths that changed. Those that did not keep the box that
    /// they came with, which can differ by a few units, so that they do not count as changed.
    pub fn update_boxes(&self, objects: &mut [DrawObject]) {
        let before = self.objects_before.iter().enumerate();
        let before = before.filter(|(index, _)| Some(*index) != self.deleted);
        for ((_, before), object) in before.zip(objects) {
            if let (DrawObject::Path(before), DrawObject::Path(path)) = (before, object) {
                path.bbox = if path.path == before.path {
                    before.bbox
                } else {
                    path_bbox(path)
                };
            }
        }
    }

    /// Finishes editing, and returns all of it as one step, or `None` if nothing changed. `!Draw`
    /// records a step even then: see `docs/fixes.md`.
    ///
    /// The path is selected if editing started from the Select tool and `reselect` is true, which
    /// it is not when another tool is chosen. In `!Draw` that includes Select (`0x10e6c`).
    #[must_use]
    pub fn finish(
        mut self,
        objects: &mut [DrawObject],
        selection: &mut Selection,
        reselect: bool,
    ) -> Option<Step> {
        self.end_drag(objects);
        if self.deleted.is_none() {
            let path = self.edit.clone().leave(objects);
            if reselect {
                *selection = path;
            }
        }
        self.update_boxes(objects);
        let mut steps = Vec::new();
        if *selection != self.selection_before {
            steps.push(Step::Select(self.selection_before));
        }
        steps.extend(Step::replace(self.objects_before, objects));
        (!steps.is_empty()).then_some(Step::All(steps))
    }
}

/// The selected object, if it is a path and there are no others.
pub fn selected_path(objects: &[DrawObject], selection: &Selection) -> Option<usize> {
    match *selection.objects() {
        [object] if path_in(objects, object).is_some() => Some(object),
        _ => None,
    }
}
