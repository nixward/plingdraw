//! What differs between Linux, Windows and macOS. Each has a file with the same items.
//!
//! [`Desktop`] is what `main` needs from the system.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::*;

#[cfg(not(target_os = "linux"))]
mod pdf_viewer;
#[cfg(not(target_os = "linux"))]
pub(crate) use pdf_viewer::*;
