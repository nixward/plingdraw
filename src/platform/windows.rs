//! Windows.

use crate::print::{Job, PrintError};
use std::fs::{DirBuilder, Metadata, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::Command;

pub(crate) const PRINTED: &str = "";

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

pub fn detach(_command: &mut Command) {}

pub(crate) fn can_choose_files() -> bool {
    true
}

pub(crate) fn print(_job: &Job) -> Result<bool, PrintError> {
    Err(PrintError::Missing)
}
