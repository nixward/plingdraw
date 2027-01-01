//! What the mouse does in select mode, ported from `!Draw` 1.47.
//!
//! [`crate::selection`] decides what is picked, and [`crate::transform`] changes the
//! objects. This keeps track of the drag in between, and returns the steps to record for undo.

use crate::drawfile::{DrawBBox, DrawObject};
use crate::history::Step;
use crate::path_entry::Coord;
use crate::selection::{self, BoxRule, HitScale, Part, Selection, selectable_bbox};
use crate::transform::{
    FontMetrics, MoveDrag, RotateDrag, Rotation, Stretch, StretchDrag, TooLarge, rotate, stretch,
    translate,
};
use kurbo::Point;

/// Where the pointer is in the drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pointer {
    pub at: Coord,
    /// The same point moved to the grid if it is locked, otherwise equal to `at`.
    pub snapped: Coord,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Drag {
    Move(MoveDrag, Coord),
    Rotate(RotateDrag, Rotation),
    Stretch(StretchDrag, Stretch),
    /// From one corner to the other.
    Box(Coord, Coord, BoxRule),
    /// The same with ADJUST.
    AdjustBox(Coord, Coord),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SelectTool {
    selection: Selection,
    drag: Option<Drag>,
    /// Whether the last press of SELECT was a step, which a box dragged from there belongs to.
    press_was_step: bool,
}

impl SelectTool {
    pub fn selection(&self) -> &Selection {
        &self.selection
    }

    /// For undo and redo, which change the selection too.
    pub fn selection_mut(&mut self) -> &mut Selection {
        &mut self.selection
    }

    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// What the drag in progress acts on, or what a drag from `at` would. `None` is a box.
    pub fn part_at(&self, objects: &[DrawObject], at: Coord, scale: HitScale) -> Option<Part> {
        match self.drag {
            Some(Drag::Move(..)) => Some(Part::Body),
            Some(Drag::Rotate(..)) => Some(Part::Rotate),
            Some(Drag::Stretch(..)) => Some(Part::Stretch),
            Some(Drag::Box(..) | Drag::AdjustBox(..)) => None,
            None => match self.selection.drag(objects, at, scale) {
                selection::Drag::Transform { part, .. } => Some(part),
                selection::Drag::Box => None,
            },
        }
    }

    /// SELECT is pressed. `!Draw` does not wait for it to be released.
    #[must_use]
    pub fn press(&mut self, objects: &[DrawObject], at: Coord, scale: HitScale) -> Option<Step> {
        let before = self.selection.clone();
        self.press_was_step = self.selection.click(objects, at, scale);
        self.press_was_step.then_some(Step::Select(before))
    }

    /// ADJUST is pressed.
    #[must_use]
    pub fn press_adjust(
        &mut self,
        objects: &[DrawObject],
        at: Coord,
        scale: HitScale,
    ) -> Option<Step> {
        let before = self.selection.clone();
        self.selection
            .adjust_click(objects, at, scale)
            .then_some(Step::Select(before))
    }

    /// SELECT is pressed for the second time.
    #[must_use]
    pub fn double_click(
        &mut self,
        objects: &[DrawObject],
        at: Coord,
        scale: HitScale,
    ) -> Option<Step> {
        let before = self.selection.clone();
        self.press_was_step = false;
        self.selection
            .double_click(objects, at, scale)
            .then_some(Step::Select(before))
    }

    /// Starts a drag with SELECT. `start` is where the button was pressed (`0x20b68`).
    ///
    /// With Shift, a box only picks up the objects inside it.
    pub fn start_drag(
        &mut self,
        objects: &[DrawObject],
        start: Pointer,
        scale: HitScale,
        shift: bool,
    ) {
        self.drag = match self.selection.drag(objects, start.at, scale) {
            selection::Drag::Box => {
                let rule = if shift {
                    BoxRule::Enclosed
                } else {
                    BoxRule::Touching
                };
                Some(Drag::Box(start.at, start.at, rule))
            }
            selection::Drag::Transform { object, part } => {
                let object = &objects[object];
                match part {
                    Part::Body => Some(Drag::Move(MoveDrag::new(start.snapped), (0, 0))),
                    Part::Rotate => RotateDrag::new(object, start.at)
                        .map(|drag| Drag::Rotate(drag, Rotation::NONE)),
                    Part::Stretch => StretchDrag::new(object, start.snapped)
                        .map(|drag| Drag::Stretch(drag, Stretch { x: 1.0, y: 1.0 })),
                }
            }
        };
    }

    /// Starts a drag with ADJUST, which can only pull out a box (`0x20dec`).
    pub fn start_adjust_drag(&mut self, objects: &[DrawObject], at: Coord, scale: HitScale) {
        if self.selection.adjust_drag(objects, at, scale) {
            self.drag = Some(Drag::AdjustBox(at, at));
        }
    }

    /// Moving and stretching follow the grid. Rotating and boxes do not (`0x17210`, `0x886c`).
    pub fn drag_to(&mut self, pointer: Pointer) {
        match &mut self.drag {
            Some(Drag::Move(drag, by)) => *by = drag.offset(pointer.snapped),
            Some(Drag::Rotate(drag, by)) => *by = drag.rotation(pointer.at).unwrap_or(*by),
            Some(Drag::Stretch(drag, by)) => *by = drag.stretch(pointer.snapped),
            Some(Drag::Box(_, to, _) | Drag::AdjustBox(_, to)) => *to = pointer.at,
            None => {}
        }
    }

    /// Whether this drag scrolls the window at its edges. Moving does not (`0x88f0`).
    pub fn scrolls_at_edge(&self) -> bool {
        self.drag
            .is_some_and(|drag| !matches!(drag, Drag::Move(..)))
    }

    /// Drops the drag and leaves the objects as they are (`0x8518`).
    pub fn cancel(&mut self) {
        self.drag = None;
    }

    /// Ends the drag (`0x1ef04`). A drag that ends where it started is still a step, but a box
    /// that selects nothing more is not: see `docs/fixes.md`.
    pub fn release(
        &mut self,
        objects: &mut [DrawObject],
        fonts: &dyn FontMetrics,
    ) -> Result<Option<Step>, TooLarge> {
        let selection = &mut self.selection;
        Ok(Some(match self.drag.take() {
            Some(Drag::Move(_, by)) => {
                translate(objects, selection, by);
                Step::Move(selection.clone(), by)
            }
            Some(Drag::Rotate(_, by)) => {
                let step = Step::change(objects, selection);
                rotate(objects, selection, by, fonts);
                step
            }
            Some(Drag::Stretch(_, by)) => {
                let step = Step::change(objects, selection);
                stretch(objects, selection, by, fonts)?;
                step
            }
            Some(Drag::Box(from, to, rule)) => {
                let before = selection.clone();
                selection.add_in_box(objects, from, to, rule);
                if *selection == before {
                    return Ok(None);
                }
                if self.press_was_step {
                    Step::SelectMore(before)
                } else {
                    Step::Select(before)
                }
            }
            Some(Drag::AdjustBox(from, to)) => {
                let before = selection.clone();
                selection.add_in_box(objects, from, to, BoxRule::Touching);
                if *selection == before {
                    return Ok(None);
                }
                Step::Select(before)
            }
            None => return Ok(None),
        }))
    }

    /// Corners of the boxes shown during a drag: the one pulled out, or one for each
    /// selected object (`0xf37c`, `0xf430`, `0xf64c`).
    pub fn outlines(&self, objects: &[DrawObject]) -> Vec<[Point; 4]> {
        let Some(drag) = self.drag else {
            return Vec::new();
        };
        if let Drag::Box(from, to, _) | Drag::AdjustBox(from, to) = drag {
            return vec![corners(from, to)];
        }
        let boxes = self
            .selection
            .objects()
            .iter()
            .filter_map(|&index| selectable_bbox(objects.get(index)?));
        boxes
            .map(|DrawBBox { x0, y0, x1, y1 }| {
                let corners = corners((x0, y0), (x1, y1));
                let [bottom_left, _, top_right, top_left] = corners;
                corners.map(|corner| match drag {
                    Drag::Move(_, by) => corner + (f64::from(by.0), f64::from(by.1)),
                    Drag::Rotate(_, Rotation { sin, cos }) => {
                        let centre = bottom_left.midpoint(top_right);
                        let from = corner - centre;
                        centre + (cos * from.x - sin * from.y, sin * from.x + cos * from.y)
                    }
                    Drag::Stretch(_, by) => {
                        let from = corner - top_left;
                        top_left + (by.x * from.x, by.y * from.y)
                    }
                    Drag::Box(..) | Drag::AdjustBox(..) => corner,
                })
            })
            .collect()
    }
}

/// Anticlockwise from the bottom left, if `from` is there.
fn corners(from: Coord, to: Coord) -> [Point; 4] {
    let point = |x: i32, y: i32| Point::new(f64::from(x), f64::from(y));
    [
        point(from.0, from.1),
        point(to.0, from.1),
        point(to.0, to.1),
        point(from.0, to.1),
    ]
}
