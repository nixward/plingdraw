//! Copies of drawings with changes that are not saved, in case the program stops.
//!
//! `!Draw` has nothing like this. Each running program has two files in the same directory: the
//! copy, and one that it keeps locked. The system takes the lock away however the program ends, so
//! a copy whose lock is free was left behind.

use crate::save::{Stamp, write_file};
use std::ffi::{OsStr, OsString};
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read, Seek, Write};
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Seconds from a change until the drawing is copied.
pub const INTERVAL: f64 = 30.0;

const COPY: &str = "aff";
const LOCK: &str = "lock";

/// Where the copies go: `$XDG_STATE_HOME/plingdraw/recovery`, usually in `~/.local/state`.
pub fn directory() -> Option<PathBuf> {
    let set = |name| {
        let path = PathBuf::from(std::env::var_os(name)?);
        // The standard says to ignore ones that are not absolute.
        path.is_absolute().then_some(path)
    };
    let state = set("XDG_STATE_HOME").or_else(|| Some(set("HOME")?.join(".local/state")))?;
    Some(state.join("plingdraw/recovery"))
}

/// A copy, which no other program can use while this exists. The file stays unless it is deleted.
#[derive(Debug)]
pub struct Copy {
    /// Holds the path of the drawing, or nothing if it has no file. After a zero byte comes the
    /// [`Stamp`] of the version that was changed.
    lock: File,
    lock_path: PathBuf,
}

impl Copy {
    fn new(directory: &Path) -> io::Result<Self> {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(directory)?;
        for attempt in 0..100 {
            let now = SystemTime::now().duration_since(UNIX_EPOCH);
            let now = now.unwrap_or_default().as_nanos();
            let name = format!("{now}-{}-{attempt}.{LOCK}", std::process::id());
            let lock_path = directory.join(name);
            let mut options = OpenOptions::new();
            let lock = options
                .read(true)
                .write(true)
                .create_new(true)
                .open(&lock_path)?;
            // Another program may have taken it for an old one before it was locked.
            if lock.try_lock().is_ok() && lock_path.exists() {
                return Ok(Self { lock, lock_path });
            }
        }
        Err(io::Error::other("no lock"))
    }

    pub fn path(&self) -> PathBuf {
        self.lock_path.with_extension(COPY)
    }

    fn write(
        &mut self,
        drawing: &[u8],
        original: Option<&Path>,
        stamp: Option<Stamp>,
    ) -> io::Result<()> {
        // The program that recovers it can be in another directory.
        let original = original.map(std::path::absolute).transpose()?;
        let original = original.unwrap_or_default().into_os_string();
        let mut record = original.into_vec();
        if let Some(stamp) = stamp {
            record.push(0);
            record.extend(stamp.to_text().into_bytes());
        }
        self.lock.rewind()?;
        self.lock.set_len(0)?;
        self.lock.write_all(&record)?;
        write_file(&self.path(), drawing)?;
        Ok(())
    }

    /// The file of the drawing. `None` if there is none, or if it was saved after this copy was
    /// made, as saving to it again would lose that.
    pub fn original(&self) -> Option<PathBuf> {
        let path = self.recorded_original()?;
        let saved = |path: &Path| fs::metadata(path).and_then(|data| data.modified());
        match (saved(&path), saved(&self.path())) {
            (Ok(original), Ok(copy)) if original > copy => None,
            _ => Some(path),
        }
    }

    /// The name of the drawing, for the user.
    pub fn name(&self) -> Option<String> {
        let path = self.recorded_original()?;
        Some(path.file_name()?.to_string_lossy().into_owned())
    }

    /// The version of the file that the changes were made to, if that is known.
    pub fn stamp(&self) -> Option<Stamp> {
        let record = self.record()?;
        let (_, stamp) = record.split_at_checked(record.iter().position(|&b| b == 0)? + 1)?;
        Stamp::from_text(std::str::from_utf8(stamp).ok()?)
    }

    fn recorded_original(&self) -> Option<PathBuf> {
        let path = self.record()?.split(|&b| b == 0).next()?.to_vec();
        (!path.is_empty()).then(|| OsString::from_vec(path).into())
    }

    fn record(&self) -> Option<Vec<u8>> {
        let mut record = Vec::new();
        let mut lock = &self.lock;
        lock.rewind().ok()?;
        lock.read_to_end(&mut record).ok()?;
        Some(record)
    }

    /// Deletes the files.
    pub fn delete(self) {
        // The copy first, as without its lock nobody would find it. It may not have been made.
        let _ = fs::remove_file(self.path());
        let _ = fs::remove_file(&self.lock_path);
    }
}

/// Keeps a copy of the drawing in this program, and finds those that others left behind.
#[derive(Debug)]
pub struct Recovery {
    directory: PathBuf,
    copy: Option<Copy>,
    /// What is in the copy.
    written: Vec<u8>,
}

impl Recovery {
    pub fn new(directory: PathBuf) -> Self {
        Self {
            directory,
            copy: None,
            written: Vec::new(),
        }
    }

    /// Replaces the copy. `stamp` is the version of the original that was changed.
    pub fn write(
        &mut self,
        drawing: Vec<u8>,
        original: Option<&Path>,
        stamp: Option<Stamp>,
    ) -> io::Result<()> {
        if self.copy.is_some() && drawing == self.written {
            return Ok(());
        }
        let copy = match &mut self.copy {
            Some(copy) => copy,
            None => self.copy.insert(Copy::new(&self.directory)?),
        };
        // So that it is tried again if this fails.
        self.written.clear();
        copy.write(&drawing, original, stamp)?;
        self.written = drawing;
        Ok(())
    }

    /// Deletes the copy, when there is nothing to lose.
    pub fn clear(&mut self) {
        self.written.clear();
        if let Some(copy) = self.copy.take() {
            copy.delete();
        }
    }

    /// Uses a copy from another program as the one for this drawing.
    pub fn adopt(&mut self, copy: Copy) {
        self.clear();
        self.copy = Some(copy);
    }

    /// The last copy that a program left behind, and how many others there are.
    pub fn left_behind(&self) -> Option<(Copy, usize)> {
        let mut copies: Vec<_> = fs::read_dir(&self.directory)
            .ok()?
            .filter_map(|entry| claim(entry.ok()?.path()))
            .collect();
        copies.sort_by_key(|(modified, _)| *modified);
        let (_, last) = copies.pop()?;
        Some((last, copies.len()))
    }
}

/// Locks a copy that was left behind, and says when it was made.
fn claim(lock_path: PathBuf) -> Option<(SystemTime, Copy)> {
    if lock_path.extension() != Some(OsStr::new(LOCK)) {
        return None;
    }
    let mut options = OpenOptions::new();
    let lock = options.read(true).write(true).open(&lock_path).ok()?;
    lock.try_lock().ok()?;
    let copy = Copy { lock, lock_path };
    match fs::metadata(copy.path()).and_then(|data| data.modified()) {
        Ok(modified) => Some((modified, copy)),
        // The program stopped before it made the copy.
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            copy.delete();
            None
        }
        Err(_) => None,
    }
}
