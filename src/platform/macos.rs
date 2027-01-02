//! macOS.

use crate::print::{Job, PrintError};
use std::path::PathBuf;

pub(crate) const PRINTED: &str = "";

/// Where programs keep what does not belong to a document: `$XDG_STATE_HOME`, usually
/// `~/.local/state`.
pub(crate) fn state_directory() -> Option<PathBuf> {
    let set = |name| {
        let path = PathBuf::from(std::env::var_os(name)?);
        // The standard says to ignore ones that are not absolute.
        path.is_absolute().then_some(path)
    };
    set("XDG_STATE_HOME").or_else(|| Some(set("HOME")?.join(".local/state")))
}

/// The name on the clipboard for a media type.
pub(crate) fn clipboard_name(media_type: &'static str) -> &'static str {
    media_type
}

pub(crate) fn can_choose_files() -> bool {
    true
}

pub(crate) fn print(_job: &Job) -> Result<bool, PrintError> {
    Err(PrintError::Missing)
}
