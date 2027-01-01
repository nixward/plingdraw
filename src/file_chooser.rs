//! The desktop's own windows for choosing files, which `rfd` asks `xdg-desktop-portal` or `zenity`
//! for.

use crate::portal;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawWindowHandle};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ChooserError {
    /// `rfd` says the same then as if the user had cancelled.
    #[error("the desktop has no window for it. Install xdg-desktop-portal-gtk or zenity")]
    Missing,
}

/// A window of the app, so that those of the desktop stay in front of it.
#[derive(Debug, Clone)]
pub struct Parent {
    /// Has the window in the form that `rfd` needs.
    dialog: rfd::FileDialog,
    id: u32,
}

impl Parent {
    /// `None` if it is not a window of an X server.
    pub fn new(window: &(impl HasWindowHandle + HasDisplayHandle)) -> Option<Self> {
        let id = match window.window_handle().ok()?.as_raw() {
            RawWindowHandle::Xlib(window) => u32::try_from(window.window).ok()?,
            RawWindowHandle::Xcb(window) => window.window.get(),
            _ => return None,
        };
        let dialog = rfd::FileDialog::new().set_parent(window);
        Some(Self { dialog, id })
    }

    /// Its name for the portal.
    pub fn portal_name(&self) -> String {
        format!("x11:{:x}", self.id)
    }
}

/// What to ask for.
#[derive(Debug, Clone)]
pub struct Request {
    /// The file to start from, or only a name for one.
    pub start: PathBuf,
    pub parent: Option<Parent>,
}

/// The file that the user chose, or `None` if they cancelled.
pub type Chosen = Result<Option<PathBuf>, ChooserError>;

/// Asks where to save.
pub fn ask_where_to_save(request: &Request) -> Chosen {
    let mut dialog = dialog(request)?.set_title("Save as");
    if let Some(name) = request.start.file_name() {
        dialog = dialog.set_file_name(name.to_string_lossy());
    }
    Ok(dialog.save_file())
}

/// Asks for a file to open.
///
/// It lists all files, because `rfd` can only filter by what follows a dot, and files from
/// RISC OS can end in `,aff`.
pub fn ask_what_to_open(request: &Request) -> Chosen {
    Ok(dialog(request)?.set_title("Open").pick_file())
}

pub fn ask_what_to_insert(request: &Request) -> Chosen {
    Ok(dialog(request)?.set_title("Insert file").pick_file())
}

/// A window that starts in the folder of this file.
fn dialog(request: &Request) -> Result<rfd::FileDialog, ChooserError> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    if !portal::has("org.freedesktop.portal.FileChooser") && !is_installed("zenity", &path) {
        return Err(ChooserError::Missing);
    }
    let parent = request.parent.as_ref();
    let dialog = parent.map_or_else(rfd::FileDialog::new, |parent| parent.dialog.clone());
    // The path can be relative, as it can come from the command line.
    let start = std::path::absolute(&request.start).ok();
    Ok(match start.as_deref().and_then(Path::parent) {
        Some(folder) => dialog.set_directory(folder),
        None => dialog,
    })
}

/// Whether a program is in one of the directories in `path`.
fn is_installed(program: &str, path: &OsStr) -> bool {
    std::env::split_paths(path).any(|directory| directory.join(program).is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use raw_window_handle::{DisplayHandle, HandleError, WindowHandle, XcbWindowHandle};

    struct Window(u32);

    impl HasWindowHandle for Window {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            let id = self.0.try_into().map_err(|_| HandleError::Unavailable)?;
            // SAFETY: nothing uses the number as a window.
            Ok(unsafe { WindowHandle::borrow_raw(XcbWindowHandle::new(id).into()) })
        }
    }

    impl HasDisplayHandle for Window {
        fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
            Err(HandleError::Unavailable)
        }
    }

    #[test]
    fn the_portal_is_told_the_number_of_the_window() {
        let parent = Parent::new(&Window(0x2a0_0003)).unwrap();
        assert_eq!(parent.portal_name(), "x11:2a00003");
        assert!(Parent::new(&Window(0)).is_none());
    }

    #[test]
    fn programs_are_found_in_any_directory_of_the_path() {
        let source = concat!("/none:", env!("CARGO_MANIFEST_DIR"), "/src");
        assert!(is_installed("lib.rs", source.as_ref()));
        assert!(!is_installed("zenity", source.as_ref()));
        assert!(!is_installed("lib.rs", "".as_ref()));
    }
}
