//! What the mouse does in select mode, ported from `!Draw` 1.47.
//!
//! [`crate::selection`] decides what is picked, and [`crate::transform`] changes the
//! objects. This keeps track of the drag in between.

use crate::drawfile::{DrawBBox, DrawObject};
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
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SelectTool {
    selection: Selection,
    drag: Option<Drag>,
}

impl SelectTool {
    pub fn selection(&self) -> &Selection {
        &self.selection
    }

    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// SELECT is pressed. `!Draw` does not wait for it to be released.
    pub fn press(&mut self, objects: &[DrawObject], at: Coord, scale: HitScale) {
        self.selection.click(objects, at, scale);
    }

    /// ADJUST is pressed.
    pub fn press_adjust(&mut self, objects: &[DrawObject], at: Coord, scale: HitScale) {
        self.selection.adjust_click(objects, at, scale);
    }

    /// SELECT is pressed for the second time.
    pub fn double_click(&mut self, objects: &[DrawObject], at: Coord, scale: HitScale) {
        self.selection.double_click(objects, at, scale);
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
            self.drag = Some(Drag::Box(at, at, BoxRule::Touching));
        }
    }

    /// Moving and stretching follow the grid. Rotating and boxes do not (`0x17210`, `0x886c`).
    pub fn drag_to(&mut self, pointer: Pointer) {
        match &mut self.drag {
            Some(Drag::Move(drag, by)) => *by = drag.offset(pointer.snapped),
            Some(Drag::Rotate(drag, by)) => *by = drag.rotation(pointer.at).unwrap_or(*by),
            Some(Drag::Stretch(drag, by)) => *by = drag.stretch(pointer.snapped),
            Some(Drag::Box(_, to, _)) => *to = pointer.at,
            None => {}
        }
    }

    /// Drops the drag and leaves the objects as they are (`0x8518`).
    pub fn cancel(&mut self) {
        self.drag = None;
    }

    /// Ends the drag (`0x1ef04`). Returns whether the objects were changed.
    pub fn release(
        &mut self,
        objects: &mut [DrawObject],
        fonts: &dyn FontMetrics,
    ) -> Result<bool, TooLarge> {
        match self.drag.take() {
            Some(Drag::Move(_, by)) => translate(objects, &self.selection, by),
            Some(Drag::Rotate(_, by)) => rotate(objects, &self.selection, by, fonts),
            Some(Drag::Stretch(_, by)) => stretch(objects, &self.selection, by, fonts)?,
            Some(Drag::Box(from, to, rule)) => {
                self.selection.add_in_box(objects, from, to, rule);
                return Ok(false);
            }
            None => return Ok(false),
        }
        Ok(true)
    }

    /// Corners of the boxes shown during a drag: the one pulled out, or one for each
    /// selected object (`0xf37c`, `0xf430`, `0xf64c`).
    pub fn outlines(&self, objects: &[DrawObject]) -> Vec<[Point; 4]> {
        let Some(drag) = self.drag else {
            return Vec::new();
        };
        if let Drag::Box(from, to, _) = drag {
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
                    Drag::Box(..) => corner,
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
