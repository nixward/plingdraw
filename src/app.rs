//! Native Xubuntu desktop shell (`eframe` + `egui`) displaying `tiny-skia` rendered DrawFiles.

use crate::drawdefs::ZOOM_MAX;
use crate::drawfile::{DrawBBox, DrawDocument};
use crate::paper::{LimitCorner, PaperSize, Printer};
use crate::path_entry::Coord;
use crate::render::{render_objects, render_paper_limits};
use crate::view::{NewDrawing, View, ViewCommand};
use crate::zoom::ZoomFactor;
use egui::{
    Color32, ColorImage, Key, Modifiers, PointerButton, Pos2, Sense, TextureHandle, TextureOptions,
    Ui, Vec2,
};
use std::path::{Path, PathBuf};
use tiny_skia::Pixmap;

/// A RISC OS pixel is 2 OS units, and is shown as one `egui` point.
const OS_UNITS_PER_POINT: f32 = 2.0;
const OUTSIDE_SHEET: Color32 = Color32::from_gray(160);
/// Colour of the `skeletoncol` icon in `!Draw`'s `paper` window template.
const SKELETON: Color32 = Color32::from_gray(0xbb);

/// What a drag with the mouse will do.
#[derive(Debug, Clone, Copy)]
enum Drag {
    /// Used until the Select tool and scroll bars are connected.
    Pan,
    /// The box from here to the pointer.
    Box(BoxDrag, Coord),
}

#[derive(Debug, Clone, Copy)]
enum BoxDrag {
    Zoom,
    OuterLimits,
    InnerLimits,
}

/// Everything that the picture on the canvas depends on, except for the document.
#[derive(Debug, Clone, Copy, PartialEq)]
struct RenderKey {
    size: [u32; 2],
    pixels_per_point: f32,
    view: View,
}

pub struct PlingDrawApp {
    document: Option<DrawDocument>,
    loaded_path: Option<PathBuf>,
    status_message: String,
    view: View,
    new_drawing: NewDrawing,
    printer: Printer,
    drag: Option<Drag>,
    canvas: Option<(RenderKey, TextureHandle)>,
}

impl Default for PlingDrawApp {
    fn default() -> Self {
        let (new_drawing, printer) = (NewDrawing::default(), Printer::default());
        Self {
            document: None,
            loaded_path: None,
            status_message: "Ready — open a RISC OS DrawFile (,aff / .aff)".to_owned(),
            view: View::new(&new_drawing, &printer),
            new_drawing,
            printer,
            drag: None,
            canvas: None,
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

    pub fn view(&self) -> &View {
        &self.view
    }

    /// Starts an empty drawing with the last zoom and paper settings.
    pub fn new_drawing(&mut self) {
        self.document = None;
        self.loaded_path = None;
        self.view = View::new(&self.new_drawing, &self.printer);
        self.drag = None;
        self.canvas = None;
        self.status_message = "New drawing".to_owned();
    }

    pub fn load_file(&mut self, path: &Path) {
        match std::fs::read(path) {
            Ok(bytes) => match DrawDocument::parse(&bytes) {
                Ok(doc) => {
                    let count = doc.objects.len();
                    self.view = View::open(&doc, &mut self.new_drawing, &self.printer);
                    self.document = Some(doc);
                    self.loaded_path = Some(path.to_path_buf());
                    self.drag = None;
                    self.canvas = None;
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

    /// Draws one frame and handles its input.
    pub fn show(&mut self, ctx: &egui::Context) {
        if let Some(command) = key_command(ctx) {
            self.apply(command);
        }

        egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                if ui.button("New").clicked() {
                    self.new_drawing();
                }
                let mut command = None;
                ui.menu_button("Misc", |ui| command = misc_menu(ui, &self.view));
                if let Some(command) = command.take() {
                    self.apply(command);
                }
                let factor = self.view.zoom().factor();
                let title = format!("Zoom {}:{}", factor.multiplier(), factor.divider());
                ui.menu_button(title, |ui| command = zoom_menu(ui, factor));
                if let Some(command) = command {
                    self.apply(command);
                }
                if let Some(path) = &self.loaded_path {
                    ui.separator();
                    ui.label(path.display().to_string());
                }
            });
        });

        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.label(&self.status_message);
        });

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| self.canvas(ui));
    }

    fn apply(&mut self, command: ViewCommand) {
        self.view
            .apply(command, &mut self.new_drawing, &self.printer);
    }

    fn canvas(&mut self, ui: &mut Ui) {
        let size = ui.available_size().max(Vec2::splat(64.0));
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        self.view.resize(
            (size.x * OS_UNITS_PER_POINT) as i32,
            (size.y * OS_UNITS_PER_POINT) as i32,
        );
        self.mouse(ui, rect, &response);

        let painter = ui.painter().with_clip_rect(rect);
        painter.rect_filled(rect, 0.0, OUTSIDE_SHEET);
        // A `!Draw` window cannot show anything beyond the sheet.
        let (width, _) = self.view.sheet_size();
        let window = self.view.window();
        let sheet_end = Vec2::new((width - window.scroll_x) as f32, window.scroll_y as f32)
            / OS_UNITS_PER_POINT;
        let sheet = egui::Rect::from_min_size(rect.min, sheet_end.min(size));
        if let Some(texture) = self.rendered(ui.ctx(), size) {
            painter.with_clip_rect(sheet).image(
                texture,
                rect,
                egui::Rect::from_min_max([0.0, 0.0].into(), [1.0, 1.0].into()),
                Color32::WHITE,
            );
        }

        if let (Some(Drag::Box(_, from)), Some(to)) = (self.drag, response.interact_pointer_pos()) {
            let pixels = self.view.transform(1.0 / f64::from(OS_UNITS_PER_POINT));
            let from = pixels.map_point((f64::from(from.0), f64::from(from.1)).into());
            let from = rect.min + Vec2::new(from.x as f32, from.y as f32);
            painter.rect_stroke(
                egui::Rect::from_two_pos(from, to),
                0.0,
                (1.0, SKELETON),
                egui::StrokeKind::Middle,
            );
        }
    }

    fn mouse(&mut self, ui: &Ui, rect: egui::Rect, response: &egui::Response) {
        let (modifiers, origin, scroll) = ui.input(|input| {
            (
                input.modifiers,
                input.pointer.press_origin(),
                input.smooth_scroll_delta,
            )
        });
        let view = self.view;
        let to_drawing = |position: Pos2| {
            let offset = (position - rect.min) * OS_UNITS_PER_POINT;
            view.to_drawing(f64::from(offset.x), f64::from(offset.y))
        };
        if response.hovered() {
            self.scroll(scroll);
        }

        let select = PointerButton::Primary;
        let adjust = PointerButton::Secondary;
        if response.drag_started()
            && let Some(origin) = origin
        {
            let start = |kind| Some(Drag::Box(kind, to_drawing(origin)));
            self.drag = if response.drag_started_by(adjust) && modifiers.shift {
                start(BoxDrag::Zoom)
            } else if response.drag_started_by(select) && modifiers.ctrl {
                start(BoxDrag::OuterLimits)
            } else if response.drag_started_by(adjust) && modifiers.ctrl {
                start(BoxDrag::InnerLimits)
            } else if response.drag_started_by(select) {
                Some(Drag::Pan)
            } else {
                None
            };
        }
        if matches!(self.drag, Some(Drag::Pan)) {
            self.scroll(response.drag_delta());
        }
        if response.drag_stopped()
            && let Some(Drag::Box(kind, from)) = self.drag.take()
            && let Some(to) = response.interact_pointer_pos().map(to_drawing)
        {
            let area = DrawBBox {
                x0: from.0,
                y0: from.1,
                x1: to.0,
                y1: to.1,
            };
            self.apply(match kind {
                BoxDrag::Zoom => ViewCommand::ZoomToBox(area),
                BoxDrag::OuterLimits => ViewCommand::SetOuterLimits(area),
                BoxDrag::InnerLimits => ViewCommand::SetInnerLimits(area),
            });
        }
        if response.drag_stopped() {
            self.drag = None;
        }

        if modifiers.shift {
            if response.double_clicked_by(adjust) {
                self.apply(ViewCommand::ZoomOut);
            }
        } else if modifiers.ctrl
            && let Some(to) = response.interact_pointer_pos().map(to_drawing)
        {
            if response.clicked_by(select) {
                self.apply(ViewCommand::MoveLimits(LimitCorner::BottomLeft, to));
            } else if response.clicked_by(adjust) {
                self.apply(ViewCommand::MoveLimits(LimitCorner::TopRight, to));
            }
        }
    }

    /// Moves the drawing right and down, in points.
    fn scroll(&mut self, by: Vec2) {
        let by = by * OS_UNITS_PER_POINT;
        self.view
            .scroll_by(-by.x.round() as i32, by.y.round() as i32);
    }

    /// The picture for the canvas, drawn again only if something changed.
    fn rendered(&mut self, ctx: &egui::Context, size: Vec2) -> Option<egui::TextureId> {
        let pixels_per_point = ctx.pixels_per_point();
        let pixels = (size * pixels_per_point).round();
        let key = RenderKey {
            size: [pixels.x as u32, pixels.y as u32],
            pixels_per_point,
            view: self.view,
        };
        if self.canvas.as_ref().is_none_or(|(drawn, _)| *drawn != key) {
            let pixmap = self.render(key)?;
            let image = ColorImage::from_rgba_premultiplied(
                [pixmap.width() as usize, pixmap.height() as usize],
                pixmap.data(),
            );
            let texture = ctx.load_texture("draw_canvas", image, TextureOptions::LINEAR);
            self.canvas = Some((key, texture));
        }
        self.canvas.as_ref().map(|(_, texture)| texture.id())
    }

    fn render(&self, key: RenderKey) -> Option<Pixmap> {
        let mut pixmap = Pixmap::new(key.size[0], key.size[1])?;
        pixmap.fill(tiny_skia::Color::WHITE);
        let transform = key
            .view
            .transform(f64::from(key.pixels_per_point / OS_UNITS_PER_POINT));
        let paper = key.view.paper();
        if paper.is_shown() {
            render_paper_limits(
                &mut pixmap.as_mut(),
                paper.outer_limits(),
                paper.inner_limits(&self.printer),
                transform,
            );
        }
        if let Some(document) = &self.document {
            render_objects(&mut pixmap.as_mut(), &document.objects, transform);
        }
        Some(pixmap)
    }
}

impl eframe::App for PlingDrawApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.show(ctx);
    }
}

fn key_command(ctx: &egui::Context) -> Option<ViewCommand> {
    let keys = [
        (Key::Q, ViewCommand::ZoomOut),
        (Key::W, ViewCommand::ZoomIn),
        (Key::D, ViewCommand::ZoomReset),
        (Key::R, ViewCommand::ZoomPrevious),
        (Key::L, ViewCommand::ToggleZoomLockByKey),
    ];
    ctx.input_mut(|input| {
        keys.into_iter()
            .find(|&(key, _)| input.consume_key(Modifiers::CTRL, key))
            .map(|(_, command)| command)
    })
}

fn misc_menu(ui: &mut Ui, view: &View) -> Option<ViewCommand> {
    let mut chosen = None;
    let mut entry = |ui: &mut Ui, ticked: bool, text: &str, command: ViewCommand| {
        if ui.selectable_label(ticked, text).clicked() {
            chosen = Some(command);
            ui.close_menu();
        }
    };
    let paper = view.paper();
    ui.menu_button("Paper limits", |ui| {
        entry(ui, paper.is_shown(), "Show", ViewCommand::ToggleLimitsShown);
        let reset = ViewCommand::TogglePrinterLimits;
        entry(ui, paper.has_printer_limits(), "Reset", reset);
        ui.separator();
        for (text, landscape) in [("Portrait", false), ("Landscape", true)] {
            let ticked = paper.is_landscape() == landscape;
            entry(ui, ticked, text, ViewCommand::SetLandscape(landscape));
        }
        ui.separator();
        for size in PaperSize::ALL {
            let ticked = paper.size() == Some(size);
            let text = format!("{size:?}");
            entry(ui, ticked, &text, ViewCommand::SetPaperSize(size));
        }
    });
    let locked = view.zoom().locked;
    entry(ui, locked, "Zoom lock  ^L", ViewCommand::ToggleZoomLock);
    chosen
}

/// `!Draw`'s Zoom dialog, and the keys that change the zoom.
fn zoom_menu(ui: &mut Ui, factor: ZoomFactor) -> Option<ViewCommand> {
    let (mut multiplier, mut divider) = (factor.multiplier(), factor.divider());
    let mut chosen = None;
    ui.horizontal(|ui| {
        let multiplier_box = egui::DragValue::new(&mut multiplier)
            .range(1..=ZOOM_MAX)
            .speed(0.05);
        let mut changed = ui.add(multiplier_box).changed();
        ui.label(":");
        let divider_box = egui::DragValue::new(&mut divider)
            .range(1..=ZOOM_MAX)
            .speed(0.05);
        changed |= ui.add(divider_box).changed();
        if changed {
            chosen = Some(ViewCommand::SetZoom(ZoomFactor::new(multiplier, divider)));
        }
    });
    ui.separator();
    for (text, command) in [
        ("Zoom in  ^W", ViewCommand::ZoomIn),
        ("Zoom out  ^Q", ViewCommand::ZoomOut),
        ("1:1  ^D", ViewCommand::ZoomReset),
        ("Previous zoom  ^R", ViewCommand::ZoomPrevious),
    ] {
        if ui.button(text).clicked() {
            chosen = Some(command);
        }
    }
    chosen
}
