//! What differs between Linux, Windows and macOS. Each has a file with the same items.

#[cfg(not(target_os = "macos"))]
use crate::app::SystemRequest;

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

/// What the system asks the program to do while it runs, which only macOS does.
#[cfg(not(target_os = "macos"))]
pub struct Requests(std::convert::Infallible);

#[cfg(not(target_os = "macos"))]
impl Requests {
    pub fn listen() -> Option<Self> {
        None
    }

    pub fn connect(self, _ctx: &egui::Context) -> std::sync::mpsc::Receiver<SystemRequest> {
        match self.0 {}
    }
}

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
