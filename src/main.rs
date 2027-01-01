use plingdraw::app::PlingDrawApp;
use plingdraw::desktop_clipboard::X11Clipboard;
use plingdraw::desktop_scale::{
    SCALE_VARIABLE, is_chosen, read_settings, scale_to_set, watch_settings, zoom_after_change,
};
use plingdraw::recovery::{self, Recovery};
use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const USAGE: &str = "\
Usage: plingdraw [file]

Draws, and edits RISC OS DrawFiles. The file can also be a sprite file, a JPEG or text.

  -h, --help     Show this
  -V, --version  Show the version";

/// What the program was asked to do.
#[derive(Debug, PartialEq)]
enum Request {
    Open(Option<PathBuf>),
    /// Print this and stop.
    Say(String),
    /// There is no such option.
    Unknown(String),
}

impl Request {
    /// Only the first file is used. Anything after `--` is a file, even if it starts with `-`.
    fn of(arguments: impl IntoIterator<Item = OsString>) -> Self {
        let mut arguments = arguments.into_iter();
        let Some(first) = arguments.next() else {
            return Self::Open(None);
        };
        match first.to_str() {
            Some("-h" | "--help") => Self::Say(USAGE.to_owned()),
            Some("-V" | "--version") => {
                Self::Say(format!("plingdraw {}", env!("CARGO_PKG_VERSION")))
            }
            Some("--") => Self::Open(arguments.next().map(PathBuf::from)),
            Some(option) if option.starts_with('-') => Self::Unknown(option.to_owned()),
            _ => Self::Open(Some(first.into())),
        }
    }
}

fn main() -> eframe::Result<()> {
    let initial_file = match Request::of(std::env::args_os().skip(1)) {
        Request::Open(file) => file,
        Request::Say(text) => {
            println!("{text}");
            return Ok(());
        }
        Request::Unknown(option) => {
            eprintln!("plingdraw: unknown option {option}\n\n{USAGE}");
            std::process::exit(2);
        }
    };
    let present = std::env::var_os(SCALE_VARIABLE);
    let scale = scale_to_set(present.as_deref(), read_settings().as_deref());
    if let Some(scale) = scale {
        // SAFETY: no other thread has been started yet.
        unsafe { std::env::set_var(SCALE_VARIABLE, scale.to_string()) };
    }

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1024.0, 768.0])
            .with_title("plingdraw"),
        ..Default::default()
    };

    eframe::run_native(
        "plingdraw",
        native_options,
        Box::new(move |cc| {
            if !is_chosen(present.as_deref()) {
                follow_scale(cc.egui_ctx.clone(), scale);
            }
            let mut app = PlingDrawApp::new(initial_file.as_deref());
            if let Some(clipboard) = X11Clipboard::new() {
                app.set_desktop_clipboard(clipboard);
            }
            if let Some(directory) = recovery::directory() {
                app.set_recovery(Recovery::new(directory));
            }
            app.set_open_window(move || open_window(scale.is_some()));
            Ok(Box::new(app))
        }),
    )
}

/// Changes the size of everything when the scale of the desktop changes. `set` is the scale that
/// winit was given.
fn follow_scale(ctx: egui::Context, set: Option<f64>) {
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

/// Starts the program again. Each window is a program of its own, so an error in one does not
/// lose the drawings in the others. `scale_was_set` if the scale did not come from the user.
fn open_window(scale_was_set: bool) -> std::io::Result<()> {
    let mut command = Command::new(std::env::current_exe()?);
    if scale_was_set {
        // The new window finds the scale itself, and follows its changes.
        command.env_remove(SCALE_VARIABLE);
    }
    // Ctrl+C in a terminal is only for the first window.
    let mut window = command.process_group(0).stdin(Stdio::null()).spawn()?;
    // Until somebody waits for it, a closed window would stay in the list of programs.
    std::thread::spawn(move || window.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(arguments: &[&str]) -> Request {
        Request::of(arguments.iter().map(OsString::from))
    }

    #[test]
    fn options_are_not_taken_for_files() {
        let open = |file: &str| Request::Open(Some(file.into()));
        assert_eq!(request(&[]), Request::Open(None));
        assert_eq!(request(&["a.aff", "b.aff"]), open("a.aff"));
        assert_eq!(request(&["--", "-h"]), open("-h"));
        assert_eq!(request(&["--help"]), Request::Say(USAGE.to_owned()));
        assert!(matches!(request(&["-V"]), Request::Say(text) if text.starts_with("plingdraw ")));
        assert_eq!(request(&["--no"]), Request::Unknown("--no".to_owned()));
    }
}
