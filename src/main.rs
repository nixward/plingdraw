use plingdraw::app::PlingDrawApp;
use plingdraw::desktop_clipboard::X11Clipboard;
use plingdraw::desktop_scale::{
    SCALE_VARIABLE, is_chosen, read_settings, scale_to_set, watch_settings, zoom_after_change,
};
use plingdraw::recovery::{self, Recovery};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn main() -> eframe::Result<()> {
    let present = std::env::var_os(SCALE_VARIABLE);
    let scale = scale_to_set(present.as_deref(), read_settings().as_deref());
    if let Some(scale) = scale {
        // SAFETY: no other thread has been started yet.
        unsafe { std::env::set_var(SCALE_VARIABLE, scale.to_string()) };
    }

    let initial_file = std::env::args_os().nth(1).map(PathBuf::from);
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
