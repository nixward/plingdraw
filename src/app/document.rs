//! The drawing that is open: what is in it, its file, and the changes to it.
//!
//! It knows nothing about windows, or about what the user is in the middle of doing.

use crate::clipboard::is_pasted;
use crate::drawfile::DrawObject;
use crate::fonts::DrawingFonts;
use crate::history::{History, Step, Tool};
use crate::save::Stamp;
use crate::selection::Selection;
use std::borrow::Cow;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct Document {
    pub objects: Vec<DrawObject>,
    pub fonts: DrawingFonts,
    pub history: History,
    path: Option<PathBuf>,
    /// What was in that file when it was last loaded or saved.
    on_disk: Option<Stamp>,
    /// The objects when the drawing was last saved or loaded.
    saved: Vec<DrawObject>,
}

impl Document {
    /// A drawing without changes. `on_disk` is the version of the file that it came from.
    pub fn new(objects: Vec<DrawObject>, path: Option<PathBuf>, on_disk: Option<Stamp>) -> Self {
        Self {
            fonts: DrawingFonts::new(&objects),
            history: History::default(),
            path,
            on_disk,
            saved: objects.clone(),
            objects,
        }
    }

    /// Its file, if it has one.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn on_disk(&self) -> Option<Stamp> {
        self.on_disk
    }

    /// The name of its file.
    pub fn name(&self) -> Option<Cow<'_, str>> {
        Some(self.path()?.file_name()?.to_string_lossy())
    }

    /// Whether it has anything but settings.
    pub fn has_objects(&self) -> bool {
        self.objects.iter().any(|object| is_pasted(&object))
    }

    pub fn is_modified(&self) -> bool {
        self.objects != self.saved
    }

    /// Call this after saving it to a file, which is now this version.
    pub fn saved_to(&mut self, path: &Path, on_disk: Option<Stamp>) {
        self.saved.clone_from(&self.objects);
        self.path = Some(path.to_path_buf());
        self.on_disk = on_disk;
    }

    /// Makes it count as changed, as nothing in it was saved.
    pub fn was_recovered(&mut self) {
        self.saved.clear();
    }

    /// Whether another program changed the file. There is nothing to lose if it is gone.
    pub fn changed_on_disk(&self) -> bool {
        let now = self.path().and_then(Stamp::of);
        now.is_some() && now != self.on_disk
    }

    /// Adds an object at the front. The step is not in the history yet.
    pub fn add(&mut self, object: DrawObject) -> Step {
        self.objects.push(object);
        Step::Add(None)
    }

    /// Changes the objects or the selection in one step. Returns whether anything changed.
    pub fn arrange(
        &mut self,
        selection: &mut Selection,
        change: impl FnOnce(&mut Vec<DrawObject>, &mut Selection, &DrawingFonts),
    ) -> bool {
        let (objects_before, selection_before) = (self.objects.clone(), selection.clone());
        change(&mut self.objects, selection, &self.fonts);

        let mut steps = Vec::new();
        if *selection != selection_before {
            steps.push(Step::Select(selection_before));
        }
        steps.extend(Step::replace(objects_before, &self.objects));
        let changed = !steps.is_empty();
        if changed {
            self.history.push(Step::All(steps));
        }
        changed
    }

    pub fn undo(&mut self, selection: &mut Selection, tool: &mut Tool) {
        self.history.undo(&mut self.objects, selection, tool);
    }

    pub fn redo(&mut self, selection: &mut Selection, tool: &mut Tool) {
        self.history.redo(&mut self.objects, selection, tool);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::PathLook;
    use kurbo::{Rect, Shape};

    fn square(x: f64) -> DrawObject {
        let path = Rect::new(x, 0.0, x + 640.0, 640.0).to_path(0.1);
        DrawObject::Path(PathLook::default().path_object(path))
    }

    #[test]
    fn undoing_every_change_leaves_nothing_to_save() {
        let mut document = Document::new(vec![square(0.0)], None, None);
        let (mut selection, mut tool) = (Selection::default(), Tool::default());
        assert!(!document.arrange(&mut selection, |_, _, _| {}));
        assert!(!document.is_modified() && !document.history.can_undo());

        assert!(document.arrange(&mut selection, |objects, selection, _| {
            objects.push(square(640.0));
            selection.add(1);
        }));
        assert!(document.is_modified());
        document.undo(&mut selection, &mut tool);
        assert!(!document.is_modified() && selection.is_empty());
        document.redo(&mut selection, &mut tool);
        assert_eq!(document.objects.len(), 2);

        document.saved_to(Path::new("/none/a.aff"), None);
        assert!(!document.is_modified() && !document.changed_on_disk());
        assert_eq!(document.name().as_deref(), Some("a.aff"));
        document.was_recovered();
        assert!(document.is_modified());
    }
}
