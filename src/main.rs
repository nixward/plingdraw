use plingdraw::app::PlingDrawApp;
use plingdraw::desktop_clipboard::X11Clipboard;
use plingdraw::desktop_scale::{
    SCALE_VARIABLE, is_chosen, read_settings, scale_to_set, watch_settings, zoom_after_change,
};
use std::path::PathBuf;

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
