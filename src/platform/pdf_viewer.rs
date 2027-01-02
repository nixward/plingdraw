//! Printing through the program that shows PDFs, for Windows and macOS.
//!
//! Their own print windows take drawing commands or a view of the system, not a file.

use crate::print::{Job, PrintError};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// What the status bar says after printing.
pub(crate) const PRINTED: &str = "The page is open in another program, which can print it";

const PREFIX: &str = "plingdraw-print-";

/// The other program may be reading the file for as long as this.
const KEPT: Duration = Duration::from_secs(24 * 60 * 60);

/// Opens the page in another program. Returns true, as the user cannot cancel this.
pub(crate) fn print(job: &Job) -> Result<bool, PrintError> {
    // Each user has a directory of their own for these on both systems.
    let directory = std::env::temp_dir();
    delete_old(&directory);
    let file = write(&directory, &job.pdf)?;
    opener::open(file).map_err(|error| PrintError::Desktop(error.to_string()))?;
    Ok(true)
}

fn write(directory: &Path, pdf: &[u8]) -> io::Result<PathBuf> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.unwrap_or_default().as_nanos();
    let path = directory.join(format!("{PREFIX}{}-{now}.pdf", std::process::id()));
    let mut options = OpenOptions::new();
    super::make_file_private(&mut options);
    let mut file = options.write(true).create_new(true).open(&path)?;
    file.write_all(pdf)?;
    Ok(path)
}

/// Deletes the pages that were printed long ago. One that is still in use can stay.
fn delete_old(directory: &Path) {
    for entry in fs::read_dir(directory).into_iter().flatten().flatten() {
        let is_page = entry.file_name().to_string_lossy().starts_with(PREFIX);
        let modified = entry.metadata().and_then(|data| data.modified());
        let age = modified.ok().and_then(|modified| modified.elapsed().ok());
        if is_page && age.is_some_and(|age| age > KEPT) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_old_pages_are_deleted() {
        let directory =
            std::env::temp_dir().join(format!("plingdraw-pages-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let (new, old) = (
            write(&directory, b"new").unwrap(),
            write(&directory, b"old").unwrap(),
        );
        let other = directory.join("other.pdf");
        fs::write(&other, b"").unwrap();
        let long_ago = SystemTime::now() - KEPT * 2;
        for path in [&old, &other] {
            let file = OpenOptions::new().write(true).open(path).unwrap();
            file.set_modified(long_ago).unwrap();
        }
        delete_old(&directory);
        assert_eq!(fs::read(&new).unwrap(), b"new");
        assert!(!old.exists() && other.exists());
        fs::remove_dir_all(directory).unwrap();
    }
}
