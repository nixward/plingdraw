//! The rectangle and ellipse tools, ported from `!Draw` 1.47.
//!
//! Shapes are not drawn by dragging. One click starts a shape, it follows the pointer
//! with no button held, and a second click completes it.

use crate::drawfile::PathObject;
use crate::path_entry::{Coord, new_path_object};
use crate::shapes::{ellipse, rectangle};
use kurbo::BezPath;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeTool {
    /// From one corner to the opposite one.
    Rectangle,
    /// From the centre to a corner of the box around it.
    Ellipse,
}

/// A shape tool, and the shape being entered with it if there is one.
///
/// Positions must already be snapped if the grid is locked. The tool stays active
/// after each shape, ready for the next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapeEntry {
    tool: ShapeTool,
    /// Where the shape was started, and the pointer.
    shape: Option<(Coord, Coord)>,
}

impl ShapeEntry {
    pub fn new(tool: ShapeTool) -> Self {
        Self { tool, shape: None }
    }

    pub fn tool(&self) -> ShapeTool {
        self.tool
    }

    /// True when no shape has been started.
    pub fn is_empty(&self) -> bool {
        self.shape.is_none()
    }

    /// The shape as it would be if completed now.
    pub fn preview(&self) -> Option<BezPath> {
        let (start, pointer) = self.shape?;
        Some(match self.tool {
            ShapeTool::Rectangle => rectangle(start, pointer),
            ShapeTool::Ellipse => ellipse(start, pointer),
        })
    }

    /// Takes the shape to the pointer (`0x1ebe8`, `0x1ec1c`).
    pub fn pointer_moved(&mut self, to: Coord) {
        if let Some((_, pointer)) = &mut self.shape {
            *pointer = to;
        }
    }

    /// SELECT click: starts a shape, or completes it and returns it (`0x128cc`).
    pub fn click(&mut self, at: Coord) -> Option<PathObject> {
        if self.is_empty() {
            self.shape = Some((at, at));
            return None;
        }
        self.pointer_moved(at);
        self.finish()
    }

    /// Completes the shape where the pointer was last (`0x12f7c`).
    ///
    /// This is for Return, a double-click, changing tool, and an ADJUST click, which
    /// then edits the new path. A shape with all its points in one place, as after a
    /// double-click, is abandoned. `!Draw` keeps it: see `docs/fixes.md`.
    pub fn finish(&mut self) -> Option<PathObject> {
        let path = self.preview()?;
        let (start, end) = self.shape.take()?;
        if start == end {
            return None;
        }
        Some(new_path_object(path))
    }

    /// Abandons the shape: Escape or Delete (`0x8518`).
    pub fn cancel(&mut self) {
        self.shape = None;
    }
}
