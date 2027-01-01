//! Undo and redo, with the steps that `!Draw` 1.47 records (`0x296bc`, `0x291ec`).
//!
//! How steps are undone differs from `!Draw` on purpose: see `docs/fixes.md`.

use crate::drawfile::DrawObject;
use crate::path_entry::{Coord, PathTool};
use crate::selection::Selection;
use crate::shape_entry::ShapeTool;
use crate::transform::translate;
use undo::{Edit, Merged, Record};

/// What the mouse and keys do to the drawing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Select,
    Text,
    Path(PathTool),
    Shape(ShapeTool),
}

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
    /// An object was added at the front. It is kept here while the step is undone.
    Add(Option<DrawObject>),
    /// These objects were removed, lowest first. They are kept here while the step is done.
    Remove(Vec<(usize, Option<DrawObject>)>),
    /// The objects here, counted from the first index, replaced the ones that are kept.
    Replace(usize, usize, Vec<DrawObject>),
    /// The tool was this on the other side of the step.
    Tool(Tool),
    /// These were done in this order, and are undone together.
    All(Vec<Step>),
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

    /// Removes the selected objects, without changing the selection.
    pub fn remove(objects: &mut Vec<DrawObject>, selection: &Selection) -> Self {
        let selected = selection.objects().iter().filter(|&&i| i < objects.len());
        let mut removed: Vec<_> = selected.map(|&index| (index, None)).collect();
        take_out(objects, &mut removed);
        Self::Remove(removed)
    }

    /// What changed from `before`, which was the whole drawing. `None` if nothing did.
    pub fn replace(mut before: Vec<DrawObject>, after: &[DrawObject]) -> Option<Self> {
        let same = |(a, b): &(&DrawObject, &DrawObject)| a == b;
        let start = before.iter().zip(after).take_while(same).count();
        let (old, new) = (&before[start..], &after[start..]);
        let end = old.iter().rev().zip(new.iter().rev());
        let end = end.take_while(same).count();
        let count = new.len() - end;
        before.truncate(before.len() - end);
        let replaced = before.split_off(start);
        (count > 0 || !replaced.is_empty()).then_some(Self::Replace(start, count, replaced))
    }

    /// Exchanges what is stored with what is in the drawing, which works both ways, except
    /// for the order of [`Step::All`].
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
            Self::Add(object) => match object.take() {
                Some(object) => drawing.objects.push(object),
                None => *object = drawing.objects.pop(),
            },
            Self::Remove(removed) => {
                if removed.iter().any(|(_, object)| object.is_some()) {
                    for (index, object) in removed {
                        if let Some(object) = object.take() {
                            drawing.objects.insert(*index, object);
                        }
                    }
                } else {
                    take_out(&mut drawing.objects, removed);
                }
            }
            Self::Replace(start, count, others) => {
                let replaced = *start..*start + *count;
                *count = others.len();
                let others_now = drawing.objects.splice(replaced, std::mem::take(others));
                *others = others_now.collect();
            }
            Self::Tool(other) => std::mem::swap(other, &mut drawing.tool),
            Self::All(steps) => {
                for step in steps {
                    step.swap(drawing);
                }
            }
        }
    }
}

/// Moves these objects out of the drawing. The lowest must come first.
fn take_out(objects: &mut Vec<DrawObject>, removed: &mut [(usize, Option<DrawObject>)]) {
    for (index, object) in removed.iter_mut().rev() {
        *object = Some(objects.remove(*index));
    }
}

/// What steps act on. Only [`History`] makes one.
#[derive(Debug, Default)]
pub struct Drawing {
    objects: Vec<DrawObject>,
    selection: Selection,
    tool: Tool,
}

impl Edit for Step {
    type Target = Drawing;
    type Output = ();

    /// Steps are recorded after they are done.
    fn edit(&mut self, _: &mut Drawing) {}

    fn undo(&mut self, drawing: &mut Drawing) {
        if let Self::All(steps) = self {
            for step in steps.iter_mut().rev() {
                step.undo(drawing);
            }
        } else {
            self.swap(drawing);
        }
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
    pub fn undo(
        &mut self,
        objects: &mut Vec<DrawObject>,
        selection: &mut Selection,
        tool: &mut Tool,
    ) {
        self.with_drawing(objects, selection, tool, |record, drawing| {
            record.undo(drawing);
        });
    }

    /// Does the last step that was undone again, if there is one.
    pub fn redo(
        &mut self,
        objects: &mut Vec<DrawObject>,
        selection: &mut Selection,
        tool: &mut Tool,
    ) {
        self.with_drawing(objects, selection, tool, |record, drawing| {
            record.redo(drawing);
        });
    }

    /// `undo` needs one target that it can borrow, so the parts are moved there and back.
    fn with_drawing(
        &mut self,
        objects: &mut Vec<DrawObject>,
        selection: &mut Selection,
        tool: &mut Tool,
        action: impl FnOnce(&mut Record<Step>, &mut Drawing),
    ) {
        let mut drawing = Drawing {
            objects: std::mem::take(objects),
            selection: std::mem::take(selection),
            tool: *tool,
        };
        action(&mut self.record, &mut drawing);
        *objects = drawing.objects;
        *selection = drawing.selection;
        *tool = drawing.tool;
    }
}
