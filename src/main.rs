use plingdraw::app::PlingDrawApp;
use std::path::PathBuf;

fn main() -> eframe::Result<()> {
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
