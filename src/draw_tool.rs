//! The line, curve, rectangle and ellipse tools in the app.
//!
//! [`crate::path_entry`] and [`crate::shape_entry`] do the work. This keeps the one in use,
//! and the style that its object was started with.

use crate::drawfile::PathObject;
use crate::history::Tool;
use crate::path_entry::{Coord, EntryMarks, PathEntry};
use crate::shape_entry::ShapeEntry;
use crate::style::PathLook;
use kurbo::BezPath;

#[derive(Debug, Clone)]
enum Entry {
    Path(PathEntry),
    Shape(ShapeEntry),
}

/// The object being entered, if there is one.
///
/// Positions must already be snapped if the grid is locked.
#[derive(Debug, Clone, Default)]
pub struct DrawTool {
    /// `None` with a tool that enters nothing here, such as Select.
    entry: Option<Entry>,
    /// A change of style does not affect an object that is already started.
    look: PathLook,
}

impl DrawTool {
    /// True when nothing has been started.
    pub fn is_empty(&self) -> bool {
        match &self.entry {
            Some(Entry::Path(path)) => path.is_empty(),
            Some(Entry::Shape(shape)) => shape.is_empty(),
            None => true,
        }
    }

    /// Changes the tool. A path goes on with another path tool (`0x139f4`), and anything else
    /// is completed and returned (`0x8774`).
    #[must_use]
    pub fn set_tool(&mut self, tool: Tool) -> Option<PathObject> {
        if let (Some(Entry::Path(path)), Tool::Path(tool)) = (&mut self.entry, tool) {
            path.set_tool(tool);
            return None;
        }
        let done = self.finish();
        self.entry = match tool {
            Tool::Path(tool) => Some(Entry::Path(PathEntry::new(tool))),
            Tool::Shape(tool) => Some(Entry::Shape(ShapeEntry::new(tool))),
            Tool::Select | Tool::Text => None,
        };
        done
    }

    pub fn pointer_moved(&mut self, to: Coord) {
        match &mut self.entry {
            Some(Entry::Path(path)) => path.pointer_moved(to),
            Some(Entry::Shape(shape)) => shape.pointer_moved(to),
            None => {}
        }
    }

    /// SELECT click. `look` is for an object that starts here. Returns a shape that it completes.
    #[must_use]
    pub fn click(&mut self, at: Coord, look: &PathLook) -> Option<PathObject> {
        if self.is_empty() {
            self.look = look.clone();
        }
        let done = match self.entry.as_mut()? {
            Entry::Path(path) => {
                path.click(at);
                None
            }
            Entry::Shape(shape) => shape.click(at),
        };
        done.map(|object| self.look.path_object(object.path))
    }

    /// Completes the object, if there is enough of it. The tool stays (`0x12f7c`).
    #[must_use]
    pub fn finish(&mut self) -> Option<PathObject> {
        let done = match self.entry.as_mut()? {
            Entry::Path(path) => {
                let next = PathEntry::new(path.tool());
                std::mem::replace(path, next).finish()
            }
            Entry::Shape(shape) => shape.finish(),
        };
        done.map(|object| self.look.path_object(object.path))
    }

    /// Delete: removes the last point of a path (`0x13288`), or the whole shape (`0x8518`).
    pub fn delete_point(&mut self) {
        match &mut self.entry {
            Some(Entry::Path(path)) => path.delete_point(),
            Some(Entry::Shape(shape)) => shape.cancel(),
            None => {}
        }
    }

    /// Whether Move would do something.
    pub fn can_end_subpath(&self) -> bool {
        matches!(&self.entry, Some(Entry::Path(path)) if path.can_end_subpath())
    }

    /// Move: the next click starts another part of the same path (`0x13760`).
    pub fn end_subpath(&mut self) {
        if let Some(Entry::Path(path)) = &mut self.entry {
            path.end_subpath();
        }
    }

    /// Abandons the object (`0x8518`). The tool stays.
    pub fn cancel(&mut self) {
        match &mut self.entry {
            Some(Entry::Path(path)) => *path = PathEntry::new(path.tool()),
            Some(Entry::Shape(shape)) => shape.cancel(),
            None => {}
        }
    }

    /// The object so far, with the part that follows the pointer.
    pub fn preview(&self) -> Option<BezPath> {
        match &self.entry {
            Some(Entry::Path(path)) if !path.is_empty() => Some(path.preview()),
            Some(Entry::Shape(shape)) => shape.preview(),
            _ => None,
        }
    }

    /// The points of the path to mark. Shapes have none (`0xf810`).
    pub fn marks(&self) -> EntryMarks {
        match &self.entry {
            Some(Entry::Path(path)) => path.marks(),
            _ => EntryMarks::default(),
        }
    }
}
