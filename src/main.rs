// Windows would otherwise open a terminal beside the window.
#![cfg_attr(windows, windows_subsystem = "windows")]

use plingdraw::app::PlingDrawApp;
use plingdraw::desktop_clipboard::SystemClipboard;
use plingdraw::platform::{self, Requests, Scale};
use plingdraw::recovery::{self, Recovery};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// `packaging/plingdraw.svg` at 256 by 256 pixels.
const ICON: &[u8] = include_bytes!("../packaging/plingdraw.png");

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
    platform::use_terminal();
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
    let scale = Scale::prepare();
    let requests = Requests::listen();
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1024.0, 768.0])
        .with_title("plingdraw");
    // The desktop file has it on Linux.
    if cfg!(windows)
        && let Ok(icon) = eframe::icon_data::from_png_bytes(ICON)
    {
        viewport = viewport.with_icon(icon);
    } else if cfg!(target_os = "macos") {
        // An empty one leaves that of the application. Otherwise it would be that of `egui`.
        viewport = viewport.with_icon(egui::IconData::default());
    }
    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "plingdraw",
        native_options,
        Box::new(move |cc| {
            scale.follow(cc.egui_ctx.clone());
            let mut app = PlingDrawApp::new(initial_file.as_deref());
            if let Some(clipboard) = SystemClipboard::new() {
                app.set_desktop_clipboard(clipboard);
            }
            if let Some(directory) = recovery::directory() {
                app.set_recovery(Recovery::new(directory));
            }
            app.set_open_window(move |file| open_window(&scale, file));
            if let Some(requests) = requests {
                app.set_requests(requests.connect(&cc.egui_ctx));
            }
            Ok(Box::new(app))
        }),
    )
}

/// Starts the program again. Each window is a program of its own, so an error in one does not
/// lose the drawings in the others.
fn open_window(scale: &Scale, file: Option<&Path>) -> std::io::Result<()> {
    let mut command = Command::new(std::env::current_exe()?);
    if let Some(file) = file {
        command.arg("--").arg(file);
    }
    scale.forget(&mut command);
    platform::detach(&mut command);
    let mut window = command.stdin(Stdio::null()).spawn()?;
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
