//! Windows.

use crate::app::PlingDrawApp;
use std::fs::{DirBuilder, Metadata, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::Command;
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};

/// winit does everything that the program needs.
pub struct Desktop;

impl Desktop {
    pub fn prepare() -> Self {
        Self
    }

    pub fn connect(&mut self, _ctx: &egui::Context, _app: &mut PlingDrawApp) {}

    pub fn prepare_window(&self, _command: &mut Command) {}
}

/// Rust cannot read the number of a file yet. The time it was created is no use instead, as
/// Windows gives a file that replaces another one the time of the old one.
pub(crate) fn file_identity(_file: &Metadata) -> (u64, u64) {
    (0, 0)
}

/// The user's own directories are already private.
pub(crate) fn make_file_private(_options: &mut OpenOptions) {}

pub(crate) fn make_directory_private(_builder: &mut DirBuilder) {}

/// A path as it can be stored, without any zero bytes. Empty if it is not valid Unicode.
pub(crate) fn path_to_bytes(path: &Path) -> Vec<u8> {
    path.to_str().unwrap_or_default().as_bytes().to_vec()
}

pub(crate) fn path_from_bytes(path: Vec<u8>) -> Option<PathBuf> {
    String::from_utf8(path).ok().map(PathBuf::from)
}

pub(crate) fn can_choose_files() -> bool {
    true
}

/// Where programs keep what does not belong to a document: `%LOCALAPPDATA%`.
pub(crate) fn state_directory() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
}

/// The name on the clipboard for a media type. Programs on Windows do not agree about SVG, but
/// this is the most common name for it.
pub(crate) fn clipboard_name(media_type: &'static str) -> &'static str {
    match media_type {
        "image/png" => "PNG",
        other => other,
    }
}

/// Shows what the program prints, such as its options, in the terminal it was started from. A
/// program with windows has none of its own.
pub fn use_terminal() {
    // SAFETY: it takes no pointers, and does nothing if there is no terminal.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}
