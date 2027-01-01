//! The desktop's own windows for choosing files, which `rfd` asks `xdg-desktop-portal` or `zenity`
//! for.

use crate::portal;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ChooserError {
    /// `rfd` says the same then as if the user had cancelled.
    #[error("the desktop has no window for it. Install xdg-desktop-portal-gtk or zenity")]
    Missing,
}

/// The file that the user chose, or `None` if they cancelled.
pub type Chosen = Result<Option<PathBuf>, ChooserError>;

/// Asks where to save.
pub fn ask_where_to_save(start: &Path) -> Chosen {
    let mut dialog = dialog(start)?.set_title("Save as");
    if let Some(name) = start.file_name() {
        dialog = dialog.set_file_name(name.to_string_lossy());
    }
    Ok(dialog.save_file())
}

/// Asks for a file to open.
///
/// It lists all files, because `rfd` can only filter by what follows a dot, and files from
/// RISC OS can end in `,aff`.
pub fn ask_what_to_open(start: &Path) -> Chosen {
    Ok(dialog(start)?.set_title("Open").pick_file())
}

pub fn ask_what_to_insert(start: &Path) -> Chosen {
    Ok(dialog(start)?.set_title("Insert file").pick_file())
}

/// A window that starts in the folder of this file.
fn dialog(start: &Path) -> Result<rfd::FileDialog, ChooserError> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    if !portal::has("org.freedesktop.portal.FileChooser") && !is_installed("zenity", &path) {
        return Err(ChooserError::Missing);
    }
    let dialog = rfd::FileDialog::new();
    // The path can be relative, as it can come from the command line.
    let start = std::path::absolute(start).ok();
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

    #[test]
    fn programs_are_found_in_any_directory_of_the_path() {
        let source = concat!("/none:", env!("CARGO_MANIFEST_DIR"), "/src");
        assert!(is_installed("lib.rs", source.as_ref()));
        assert!(!is_installed("zenity", source.as_ref()));
        assert!(!is_installed("lib.rs", "".as_ref()));
    }
}
