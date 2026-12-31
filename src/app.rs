//! Native Xubuntu desktop shell (`eframe` + `egui`) displaying `tiny-skia` rendered DrawFiles.

use crate::drawfile::DrawDocument;
use crate::render::{ViewTransform, render_document_to_pixmap};
use egui::{ColorImage, TextureHandle, TextureOptions, Vec2};
use kurbo::{Affine, Rect};
use std::path::{Path, PathBuf};

pub struct PlingDrawApp {
    document: Option<DrawDocument>,
    loaded_path: Option<PathBuf>,
    status_message: String,
    zoom: f32,
    pan_px: Vec2,
    canvas_texture: Option<TextureHandle>,
    last_render_key: Option<(u32, u32, u32, i32, i32)>,
}

impl Default for PlingDrawApp {
    fn default() -> Self {
        Self {
            document: None,
            loaded_path: None,
            status_message: "Ready — open a RISC OS DrawFile (,aff / .aff)".to_owned(),
            zoom: 1.0,
            pan_px: Vec2::ZERO,
            canvas_texture: None,
            last_render_key: None,
        }
    }
}

impl PlingDrawApp {
    pub fn new(initial_file: Option<&Path>) -> Self {
        let mut app = Self::default();
        if let Some(path) = initial_file {
            app.load_file(path);
        }
        app
    }

    pub fn load_file(&mut self, path: &Path) {
        match std::fs::read(path) {
            Ok(bytes) => match DrawDocument::parse(&bytes) {
                Ok(doc) => {
                    let count = doc.objects.len();
                    self.document = Some(doc);
                    self.loaded_path = Some(path.to_path_buf());
                    self.zoom = 1.0;
                    self.pan_px = Vec2::ZERO;
                    self.last_render_key = None;
                    self.status_message =
                        format!("Loaded {} ({count} top-level objects)", path.display());
                }
                Err(err) => {
                    self.status_message = format!("Parse error in {}: {err}", path.display());
                }
            },
            Err(err) => {
                self.status_message = format!("Failed to read {}: {err}", path.display());
            }
        }
    }
}

impl eframe::App for PlingDrawApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("plingdraw");
                ui.separator();
                if ui.button("Reset View").clicked() {
                    self.zoom = 1.0;
                    self.pan_px = Vec2::ZERO;
                }
                ui.add(egui::Slider::new(&mut self.zoom, 0.2..=8.0).text("Zoom"));
                if let Some(path) = &self.loaded_path {
                    ui.separator();
                    ui.label(path.display().to_string());
                }
            });
        });

        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.label(&self.status_message);
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            let avail = ui.available_size();
            let width = (avail.x.max(64.0)) as u32;
            let height = (avail.y.max(64.0)) as u32;

            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(width as f32, height as f32), egui::Sense::drag());

            if response.dragged() {
                self.pan_px += response.drag_delta();
            }

            if let Some(doc) = &self.document {
                let render_key = (
                    width,
                    height,
                    (self.zoom * 1000.0) as u32,
                    self.pan_px.x.round() as i32,
                    self.pan_px.y.round() as i32,
                );
                if self.last_render_key != Some(render_key) {
                    let bounds = doc
                        .drawable_bounds()
                        .unwrap_or_else(|| doc.bbox.to_kurbo_rect());
                    let safe_bounds = if bounds.width() > 0.0 && bounds.height() > 0.0 {
                        bounds
                    } else {
                        Rect::new(0.0, 0.0, 100_000.0, 100_000.0)
                    };
                    let mut view = ViewTransform::fit_bounds(safe_bounds, width, height, 24.0);
                    let center = (0.5 * width as f64, 0.5 * height as f64);
                    view.affine = Affine::translate((
                        self.pan_px.x as f64 + center.0,
                        self.pan_px.y as f64 + center.1,
                    )) * Affine::scale(self.zoom as f64)
                        * Affine::translate((-center.0, -center.1))
                        * view.affine;
                    view.scale *= self.zoom;

                    if let Some(pixmap) =
                        render_document_to_pixmap(doc, width, height, [250, 250, 248, 255], view)
                    {
                        let image = ColorImage::from_rgba_premultiplied(
                            [width as usize, height as usize],
                            pixmap.data(),
                        );
                        self.canvas_texture =
                            Some(ctx.load_texture("draw_canvas", image, TextureOptions::LINEAR));
                        self.last_render_key = Some(render_key);
                    }
                }

                if let Some(tex) = &self.canvas_texture {
                    ui.painter().image(
                        tex.id(),
                        rect,
                        egui::Rect::from_min_max([0.0, 0.0].into(), [1.0, 1.0].into()),
                        egui::Color32::WHITE,
                    );
                }
            } else {
                ui.painter()
                    .rect_filled(rect, 0.0, egui::Color32::from_rgb(245, 245, 242));
            }
        });
    }
}
