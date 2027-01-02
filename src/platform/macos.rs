//! macOS.

use crate::print::{Job, PrintError};

pub(crate) const PRINTED: &str = "";

pub(crate) fn can_choose_files() -> bool {
    true
}

pub(crate) fn print(_job: &Job) -> Result<bool, PrintError> {
    Err(PrintError::Missing)
}
