//! What differs between Linux, Windows and macOS. Each has a file with the same items.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub(crate) use macos::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::*;

#[cfg(windows)]
mod pdf_viewer;
#[cfg(windows)]
pub(crate) use pdf_viewer::*;

/// winit finds the scale of the desktop by itself, and follows its changes.
#[cfg(not(target_os = "linux"))]
pub struct Scale;

#[cfg(not(target_os = "linux"))]
impl Scale {
    pub fn prepare() -> Self {
        Self
    }

    pub fn follow(&self, _ctx: egui::Context) {}

    pub fn forget(&self, _command: &mut std::process::Command) {}
}
