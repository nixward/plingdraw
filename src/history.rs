//! Undo and redo, with the steps that `!Draw` 1.47 records (`0x296bc`, `0x291ec`).
//!
//! How steps are undone differs from `!Draw` on purpose: see `docs/fixes.md`.

use crate::drawfile::DrawObject;
use crate::path_entry::Coord;
use crate::selection::Selection;
use crate::transform::translate;
use undo::{Edit, Merged, Record};

/// Something that was done to the drawing, with what is needed to reverse it.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// A click changed the selection, which was this on the other side of the step.
    Select(Selection),
    /// A box added to the selection, in the same step as the click that started the drag.
    SelectMore(Selection),
    /// These objects were moved.
    Move(Selection, Coord),
    /// These objects were different on the other side of the step.
    Change(Vec<(usize, DrawObject)>),
}

impl Step {
    /// Call this before changing the selected objects.
    pub fn change(objects: &[DrawObject], selection: &Selection) -> Self {
        let selected = selection.objects().iter();
        Self::Change(
            selected
                .filter_map(|&index| Some((index, objects.get(index)?.clone())))
                .collect(),
        )
    }

    /// Exchanges what is stored with what is in the drawing, which works both ways.
    fn swap(&mut self, drawing: &mut Drawing) {
        match self {
            Self::Select(other) | Self::SelectMore(other) => {
                std::mem::swap(other, &mut drawing.selection);
            }
            Self::Change(others) => {
                for (index, other) in others {
                    if let Some(object) = drawing.objects.get_mut(*index) {
                        std::mem::swap(other, object);
                    }
                }
            }
            Self::Move(moved, by) => {
                *by = (-by.0, -by.1);
                translate(&mut drawing.objects, moved, *by);
            }
        }
    }
}

/// What steps act on. Only [`History`] makes one.
#[derive(Debug, Default)]
pub struct Drawing {
    objects: Vec<DrawObject>,
    selection: Selection,
}

impl Edit for Step {
    type Target = Drawing;
    type Output = ();

    /// Steps are recorded after they are done.
    fn edit(&mut self, _: &mut Drawing) {}

    fn undo(&mut self, drawing: &mut Drawing) {
        self.swap(drawing);
    }

    fn redo(&mut self, drawing: &mut Drawing) {
        self.swap(drawing);
    }

    fn merge(&mut self, other: Self) -> Merged<Self> {
        match (self, other) {
            // The selection from before the click is the one to go back to.
            (Self::Select(_), Self::SelectMore(_)) => Merged::Yes,
            (_, other) => Merged::No(other),
        }
    }
}

/// The steps of one drawing.
#[derive(Debug, Default)]
pub struct History {
    record: Record<Step>,
}

impl History {
    /// Adds a step that was just done. Steps that were undone can no longer be redone.
    pub fn push(&mut self, step: Step) {
        self.record.edit(&mut Drawing::default(), step);
    }

    pub fn can_undo(&self) -> bool {
        self.record.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.record.can_redo()
    }

    /// Reverses the last step, if there is one.
    pub fn undo(&mut self, objects: &mut Vec<DrawObject>, selection: &mut Selection) {
        self.with_drawing(objects, selection, |record, drawing| {
            record.undo(drawing);
        });
    }

    /// Does the last step that was undone again, if there is one.
    pub fn redo(&mut self, objects: &mut Vec<DrawObject>, selection: &mut Selection) {
        self.with_drawing(objects, selection, |record, drawing| {
            record.redo(drawing);
        });
    }

    /// `undo` needs one target that it can borrow, so the parts are moved there and back.
    fn with_drawing(
        &mut self,
        objects: &mut Vec<DrawObject>,
        selection: &mut Selection,
        action: impl FnOnce(&mut Record<Step>, &mut Drawing),
    ) {
        let mut drawing = Drawing {
            objects: std::mem::take(objects),
            selection: std::mem::take(selection),
        };
        action(&mut self.record, &mut drawing);
        *objects = drawing.objects;
        *selection = drawing.selection;
    }
}
