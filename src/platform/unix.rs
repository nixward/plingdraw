//! What Linux and macOS have in common.

use std::ffi::OsString;
use std::fs::{DirBuilder, Metadata, OpenOptions};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Numbers that differ between two files on this computer: the device and the inode.
pub(crate) fn file_identity(file: &Metadata) -> (u64, u64) {
    (file.dev(), file.ino())
}

/// Only the user can read a file that is created with these.
pub(crate) fn make_file_private(options: &mut OpenOptions) {
    options.mode(0o600);
}

pub(crate) fn make_directory_private(builder: &mut DirBuilder) {
    builder.mode(0o700);
}

/// A path as it can be stored, without any zero bytes.
pub(crate) fn path_to_bytes(path: &Path) -> Vec<u8> {
    path.as_os_str().as_bytes().to_vec()
}

pub(crate) fn path_from_bytes(path: Vec<u8>) -> Option<PathBuf> {
    Some(OsString::from_vec(path).into())
}

/// Programs can always use the terminal they were started from.
pub fn use_terminal() {}

/// Keeps Ctrl+C in a terminal from stopping the program that is started.
pub(super) fn detach(command: &mut Command) {
    command.process_group(0);
}
