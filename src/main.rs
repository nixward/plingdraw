use plingdraw::app::PlingDrawApp;
use plingdraw::desktop_scale::{SCALE_VARIABLE, read_settings, scale_to_set};
use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    let present = std::env::var_os(SCALE_VARIABLE);
    if let Some(scale) = scale_to_set(present.as_deref(), read_settings().as_deref()) {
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
        Box::new(move |_cc| Ok(Box::new(PlingDrawApp::new(initial_file.as_deref())))),
    )
}
