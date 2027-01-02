//! Linux, with an X server.

mod portal;
mod print;

pub(crate) use print::print;

use crate::app::PlingDrawApp;
use crate::desktop_scale::{
    SCALE_VARIABLE, is_chosen, read_settings, scale_to_set, watch_settings, zoom_after_change,
};
use std::ffi::OsStr;
use std::path::PathBuf;
use std::process::Command;

/// What the status bar says after printing.
pub(crate) const PRINTED: &str = "Sent to the printer";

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

/// Whether the desktop has a window for choosing files, which `rfd` asks the portal or `zenity`
/// for.
pub(crate) fn can_choose_files() -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    portal::has("org.freedesktop.portal.FileChooser") || is_installed("zenity", &path)
}

/// Whether a program is in one of the directories in `path`.
fn is_installed(program: &str, path: &OsStr) -> bool {
    std::env::split_paths(path).any(|directory| directory.join(program).is_file())
}

/// Helps winit with the scale of the desktop: see [`crate::desktop_scale`].
pub struct Desktop {
    /// The user chose the scale.
    scale_is_chosen: bool,
    /// The scale that winit was given.
    scale: Option<f64>,
}

impl Desktop {
    /// Gives winit the scale. Call this before there are any other threads.
    pub fn prepare() -> Self {
        let present = std::env::var_os(SCALE_VARIABLE);
        let scale = scale_to_set(present.as_deref(), read_settings().as_deref());
        if let Some(scale) = scale {
            // SAFETY: no other thread has been started yet.
            unsafe { std::env::set_var(SCALE_VARIABLE, scale.to_string()) };
        }
        Self {
            scale_is_chosen: is_chosen(present.as_deref()),
            scale,
        }
    }

    /// Changes the size of everything when the scale of the desktop changes.
    pub fn connect(&mut self, ctx: &egui::Context, _app: &mut PlingDrawApp) {
        if self.scale_is_chosen {
            return;
        }
        let (ctx, set) = (ctx.clone(), self.scale);
        std::thread::spawn(move || {
            // Without an X server there are no such settings.
            let _ = watch_settings(|settings| {
                if let Some(zoom) = zoom_after_change(set, settings) {
                    ctx.set_zoom_factor(zoom);
                    ctx.request_repaint();
                }
            });
        });
    }

    /// Lets a new window find the scale itself and follow its changes, unless the user chose it.
    pub fn prepare_window(&self, command: &mut Command) {
        if self.scale.is_some() {
            command.env_remove(SCALE_VARIABLE);
        }
        super::unix::detach(command);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_are_found_in_any_directory_of_the_path() {
        let source = concat!("/none:", env!("CARGO_MANIFEST_DIR"), "/src");
        assert!(is_installed("lib.rs", source.as_ref()));
        assert!(!is_installed("zenity", source.as_ref()));
        assert!(!is_installed("lib.rs", "".as_ref()));
    }
}
