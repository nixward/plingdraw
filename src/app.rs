//! Native Xubuntu desktop shell (`eframe` + `egui`) displaying `tiny-skia` rendered DrawFiles.

use crate::drawdefs::ZOOM_MAX;
use crate::drawfile::{DRAW_UNITS_PER_OS_UNIT, DrawBBox, DrawDocument, DrawObject};
use crate::grid::{DrawingGrid, GridAxes, GridAxis, GridKind, GridScreen, GridUnit};
use crate::history::{History, Step};
use crate::paper::{LimitCorner, PaperSize, Printer};
use crate::path_entry::Coord;
use crate::render::{render_grid, render_objects, render_paper_limits};
use crate::select_tool::{Pointer, SelectTool};
use crate::selection::{HANDLE_SIZE, HitScale, Selection, can_rotate, selectable_bbox};
use crate::sprite::DESKTOP_COLOURS;
use crate::transform::NoFonts;
use crate::view::{NewDrawing, View, ViewCommand};
use crate::zoom::ZoomFactor;
use egui::{
    Color32, ColorImage, Key, Modifiers, Painter, PointerButton, Pos2, Sense, Shape, TextureHandle,
    TextureOptions, Ui, Vec2, pos2, vec2,
};
use std::path::{Path, PathBuf};
use tiny_skia::Pixmap;

/// A RISC OS pixel is 2 OS units, and is shown as one `egui` point.
const OS_UNITS_PER_POINT: f32 = 2.0;
const OUTSIDE_SHEET: Color32 = Color32::from_gray(160);
/// Colour of the `skeletoncol` icon in `!Draw`'s `paper` window template.
const SKELETON: Color32 = Color32::from_gray(0xbb);

/// Colour of the `bboxcol` icon in the same template.
const SELECTION: Color32 = Color32::from_rgb(0xdd, 0, 0);

/// What a drag with the mouse will do.
#[derive(Debug, Clone, Copy)]
enum Drag {
    /// Whatever the Select tool started.
    Select,
    /// The box from here to the pointer.
    Box(BoxDrag, Coord),
}

/// A button that was pressed, which may become a double-click.
#[derive(Debug, Clone, Copy)]
struct Press {
    button: PointerButton,
    time: f64,
    at: Pos2,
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
    select: SelectTool,
    history: History,
    drag: Option<Drag>,
    last_press: Option<Press>,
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
            select: SelectTool::default(),
            history: History::default(),
            drag: None,
            last_press: None,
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

    pub fn select_tool(&self) -> &SelectTool {
        &self.select
    }

    pub fn objects(&self) -> &[DrawObject] {
        self.document.as_ref().map_or(&[], |doc| &doc.objects)
    }

    /// Starts an empty drawing with the last zoom and paper settings.
    pub fn new_drawing(&mut self) {
        self.document = None;
        self.loaded_path = None;
        self.view = View::new(&self.new_drawing, &self.printer);
        self.select = SelectTool::default();
        self.history = History::default();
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
                    self.select = SelectTool::default();
                    self.history = History::default();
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
        let pressed = |key| ctx.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        if pressed(Key::F8) {
            self.undo();
        }
        if pressed(Key::F9) {
            self.redo();
        }
        if let Some(command) = key_command(ctx) {
            self.apply(command);
        }
        if ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
            self.select.cancel();
            self.drag = None;
        }

        egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                if ui.button("New").clicked() {
                    self.new_drawing();
                }
                let mut command = None;
                ui.menu_button("Misc", |ui| {
                    command = misc_menu(ui, &self.view);
                    let entry = |ui: &mut Ui, enabled: bool, text: &str| {
                        let clicked = ui.add_enabled(enabled, egui::Button::new(text)).clicked();
                        if clicked {
                            ui.close_menu();
                        }
                        clicked
                    };
                    if entry(ui, self.can_undo(), "Undo  F8") {
                        self.undo();
                    }
                    if entry(ui, self.can_redo(), "Redo  F9") {
                        self.redo();
                    }
                });
                if let Some(command) = command.take() {
                    self.apply(command);
                }
                ui.menu_button("Grid", |ui| command = grid_menu(ui, self.view.grid()));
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

    /// Like `!Draw`, nothing can be undone or redone during a drag (`0x29f38`).
    pub fn can_undo(&self) -> bool {
        !self.select.is_dragging() && self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        !self.select.is_dragging() && self.history.can_redo()
    }

    /// Reverses the last change to the objects or the selection.
    pub fn undo(&mut self) {
        if self.can_undo() {
            self.step_history(History::undo);
        }
    }

    pub fn redo(&mut self) {
        if self.can_redo() {
            self.step_history(History::redo);
        }
    }

    fn step_history(
        &mut self,
        step: impl FnOnce(&mut History, &mut Vec<DrawObject>, &mut Selection),
    ) {
        // Without a document there are no objects, but clicks are still steps.
        let mut none = Vec::new();
        let objects = self.document.as_mut().map_or(&mut none, |d| &mut d.objects);
        step(&mut self.history, objects, self.select.selection_mut());
        // The next press is not the second half of a double-click on what was there before.
        self.last_press = None;
        self.canvas = None;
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

        self.overlay(&painter.with_clip_rect(sheet), rect.min);
        if let (Some(Drag::Box(_, from)), Some(to)) = (self.drag, response.interact_pointer_pos()) {
            let from = self.on_screen(rect.min, f64::from(from.0), f64::from(from.1));
            painter.rect_stroke(
                egui::Rect::from_two_pos(from, to),
                0.0,
                (1.0, SKELETON),
                egui::StrokeKind::Middle,
            );
        }
    }

    /// Where a point in the drawing is, if the top left of the window is at `origin`.
    fn on_screen(&self, origin: Pos2, x: f64, y: f64) -> Pos2 {
        let pixels = self.view.transform(1.0 / f64::from(OS_UNITS_PER_POINT));
        let point = pixels.map_point((x, y).into());
        origin + vec2(point.x as f32, point.y as f32)
    }

    /// Draws the boxes and handles of selected objects, and the boxes of a drag.
    fn overlay(&self, painter: &Painter, origin: Pos2) {
        let handle = HANDLE_SIZE as f32 / OS_UNITS_PER_POINT;
        for &index in self.select.selection().objects() {
            let Some(object) = self.objects().get(index) else {
                continue;
            };
            let Some(bbox) = selectable_bbox(object) else {
                continue;
            };
            let bottom_left = self.on_screen(origin, bbox.x0.into(), bbox.y0.into());
            let top_right = self.on_screen(origin, bbox.x1.into(), bbox.y1.into());
            let bottom_right = pos2(top_right.x, bottom_left.y);
            let top_left = pos2(bottom_left.x, top_right.y);
            let edges = [bottom_left, bottom_right, top_right, top_left, bottom_left];
            // 2 pixels on and 2 off (`0xfa00`).
            painter.extend(Shape::dashed_line(&edges, (1.0, SELECTION), 2.0, 2.0));

            let square = |from: Pos2, to: Vec2| {
                let square = egui::Rect::from_two_pos(from, from + to);
                let kind = egui::StrokeKind::Middle;
                painter.rect_stroke(square, 0.0, (1.0, SELECTION), kind);
            };
            square(bottom_right, vec2(handle, handle));
            if can_rotate(object) {
                square(top_right, vec2(handle, -handle));
            }
        }
        for corners in self.select.outlines(self.objects()) {
            let corners = corners.map(|corner| self.on_screen(origin, corner.x, corner.y));
            painter.add(Shape::closed_line(corners.to_vec(), (1.0, SKELETON)));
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

        let pointer = |position: Pos2| {
            let at = to_drawing(position);
            Pointer {
                at,
                snapped: view.snap(at),
            }
        };
        let scale = HitScale::new(view.zoom().factor().value());
        let select = PointerButton::Primary;
        let adjust = PointerButton::Secondary;
        if self.drag.is_none() && response.contains_pointer() {
            self.press(ui, modifiers, scale, to_drawing);
        }

        if response.drag_started()
            && let Some(origin) = origin
        {
            self.last_press = None;
            let start = pointer(origin);
            self.drag = if response.drag_started_by(adjust) && modifiers.shift {
                Some(Drag::Box(BoxDrag::Zoom, start.at))
            } else if response.drag_started_by(select) && modifiers.ctrl {
                Some(Drag::Box(BoxDrag::OuterLimits, start.snapped))
            } else if response.drag_started_by(adjust) && modifiers.ctrl {
                Some(Drag::Box(BoxDrag::InnerLimits, start.snapped))
            } else {
                let objects = self.document.as_ref().map_or(&[][..], |doc| &doc.objects);
                if response.drag_started_by(select) {
                    self.select
                        .start_drag(objects, start, scale, modifiers.shift);
                } else if response.drag_started_by(adjust) {
                    self.select.start_adjust_drag(objects, start.at, scale);
                }
                self.select.is_dragging().then_some(Drag::Select)
            };
        }
        if matches!(self.drag, Some(Drag::Select))
            && let Some(to) = response.interact_pointer_pos()
        {
            self.select.drag_to(pointer(to));
        }
        if response.drag_stopped() {
            match (self.drag.take(), response.interact_pointer_pos()) {
                (Some(Drag::Select), _) => self.release(),
                (Some(Drag::Box(kind, from)), Some(to)) => {
                    self.release_box(kind, from, pointer(to));
                }
                _ => {}
            }
        }

        if modifiers.shift {
            if response.double_clicked_by(adjust) {
                self.apply(ViewCommand::ZoomOut);
            }
        } else if modifiers.ctrl
            && let Some(to) = response.interact_pointer_pos().map(pointer)
        {
            let to = to.snapped;
            if response.clicked_by(select) {
                self.apply(ViewCommand::MoveLimits(LimitCorner::BottomLeft, to));
            } else if response.clicked_by(adjust) {
                self.apply(ViewCommand::MoveLimits(LimitCorner::TopRight, to));
            }
        }
    }

    /// Handles a button that was just pressed.
    ///
    /// The Wimp reports clicks then, not when the button is released, so a drag can start
    /// on an object that was not selected before.
    fn press(
        &mut self,
        ui: &Ui,
        modifiers: Modifiers,
        scale: HitScale,
        to_drawing: impl Fn(Pos2) -> Coord,
    ) {
        let press = ui.input(|input| {
            [PointerButton::Primary, PointerButton::Secondary]
                .into_iter()
                .find(|&button| input.pointer.button_pressed(button))
                .zip(input.pointer.press_origin())
                .map(|(button, at)| Press {
                    button,
                    time: input.time,
                    at,
                })
        });
        let Some(press) = press else {
            return;
        };
        let (delay, distance) = ui.ctx().options(|options| {
            let input = &options.input_options;
            (input.max_double_click_delay, input.max_click_dist)
        });
        let double = self.last_press.take().is_some_and(|last| {
            last.button == press.button
                && press.time - last.time <= delay
                && last.at.distance(press.at) <= distance
        });
        if !double {
            self.last_press = Some(press);
        }

        let objects = self.document.as_ref().map_or(&[][..], |doc| &doc.objects);
        let at = to_drawing(press.at);
        let step = match (press.button, double) {
            // `!Draw` does not look at Shift or Ctrl here (`0x92c4`).
            (PointerButton::Primary, true) => self.select.double_click(objects, at, scale),
            (PointerButton::Primary, false) if !modifiers.ctrl => {
                self.select.press(objects, at, scale)
            }
            (PointerButton::Secondary, false) if !modifiers.ctrl && !modifiers.shift => {
                self.select.press_adjust(objects, at, scale)
            }
            _ => None,
        };
        if let Some(step) = step {
            self.history.push(step);
        }
    }

    /// Ends a drag of the Select tool.
    fn release(&mut self) {
        let objects = self
            .document
            .as_mut()
            .map_or(&mut [][..], |doc| &mut doc.objects);
        // Text is not drawn yet, so there are no fonts to measure it with.
        match self.select.release(objects, &NoFonts) {
            Ok(Some(step)) => {
                if matches!(step, Step::Move(..) | Step::Change(_)) {
                    self.canvas = None;
                }
                self.history.push(step);
            }
            Ok(None) => {}
            Err(error) => self.status_message = error.to_string(),
        }
    }

    /// Ends a drag that zooms, or that sets the limits, which follow the grid.
    fn release_box(&mut self, kind: BoxDrag, from: Coord, to: Pointer) {
        let area = |to: Coord| DrawBBox {
            x0: from.0,
            y0: from.1,
            x1: to.0,
            y1: to.1,
        };
        self.apply(match kind {
            BoxDrag::Zoom => ViewCommand::ZoomToBox(area(to.at)),
            BoxDrag::OuterLimits => ViewCommand::SetOuterLimits(area(to.snapped)),
            BoxDrag::InnerLimits => ViewCommand::SetInnerLimits(area(to.snapped)),
        });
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
        let grid = key.view.grid();
        if grid.shown {
            render_grid(
                &mut pixmap.as_mut(),
                &key.view.resolved_grid(),
                DESKTOP_COLOURS[usize::from(grid.colour) % DESKTOP_COLOURS.len()],
                paper.sheet(),
                key.pixels_per_point.round() as u32,
                transform,
            );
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
        // Shift comes first, because the other key would match with Shift held too.
        if input.consume_key(Modifiers::SHIFT, Key::F1) {
            return Some(ViewCommand::ToggleGridLock);
        }
        if input.consume_key(Modifiers::NONE, Key::F1) {
            return Some(ViewCommand::ToggleGridShown);
        }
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

/// `!Draw`'s Grid menu.
fn grid_menu(ui: &mut Ui, grid: &DrawingGrid) -> Option<ViewCommand> {
    let mut chosen = None;
    let mut entry = |ui: &mut Ui, ticked: bool, text: &str, command: ViewCommand| {
        if ui.selectable_label(ticked, text).clicked() {
            chosen = Some(command);
            ui.close_menu();
        }
    };
    entry(ui, grid.shown, "Show  F1", ViewCommand::ToggleGridShown);
    entry(ui, grid.locked, "Lock  ⇧F1", ViewCommand::ToggleGridLock);
    let auto = ViewCommand::ToggleGridAutoAdjust;
    entry(ui, grid.auto_adjust, "Auto adjust", auto);
    ui.separator();
    ui.menu_button("Colour", |ui| {
        ui.horizontal(|ui| {
            for (number, [r, g, b]) in (0..).zip(DESKTOP_COLOURS) {
                let button = egui::Button::new(if number == grid.colour { "•" } else { " " })
                    .fill(Color32::from_rgb(r, g, b));
                if ui.add(button).clicked() {
                    chosen = Some(ViewCommand::SetGridColour(number));
                    ui.close_menu();
                }
            }
        });
    });
    ui.separator();
    let settings = grid.settings();
    for (text, unit, axes) in [
        ("Inch", GridUnit::Inch, GridAxes::Both),
        ("cm", GridUnit::Centimetre, GridAxes::Both),
        ("Inch (y only)", GridUnit::Inch, GridAxes::YOnly),
        ("cm (y only)", GridUnit::Centimetre, GridAxes::YOnly),
    ] {
        let size = match axes {
            GridAxes::Both => settings.x,
            GridAxes::YOnly => settings.y,
        };
        ui.menu_button(text, |ui| {
            if let Some(command) = grid_size_menu(ui, unit, axes, size) {
                chosen = Some(command);
            }
        });
    }
    ui.separator();
    for (text, kind) in [
        ("Rectangular", GridKind::Rectangular),
        ("Isometric", GridKind::Isometric),
    ] {
        if ui.selectable_label(grid.kind == kind, text).clicked() {
            chosen = Some(ViewCommand::SetGridKind(kind));
            ui.close_menu();
        }
    }
    chosen
}

/// The menu for one unit: the ready-made grids, and boxes for other sizes.
fn grid_size_menu(
    ui: &mut Ui,
    unit: GridUnit,
    axes: GridAxes,
    size: GridAxis,
) -> Option<ViewCommand> {
    let mut chosen = None;
    let in_use = size.unit == unit;
    if ui.selectable_label(in_use, "Use this unit").clicked() {
        chosen = Some(ViewCommand::SetGridUnit(unit, axes));
    }
    ui.separator();
    for preset in (0..).map_while(|index| GridAxis::preset(unit, index)) {
        let text = format!("{} × {}", preset.spacing, preset.divisions);
        if ui.selectable_label(size == preset, text).clicked() {
            chosen = Some(ViewCommand::SetGridSize(preset, axes));
        }
    }
    ui.separator();
    let (mut spacing, mut divisions) = if in_use {
        (size.spacing, size.divisions)
    } else {
        (1.0, 1)
    };
    let mut changed = false;
    for (text, value) in [
        (
            "Spacing",
            egui::DragValue::new(&mut spacing)
                .speed(0.05)
                .max_decimals(3),
        ),
        (
            "Subdivision",
            egui::DragValue::new(&mut divisions).speed(0.1),
        ),
    ] {
        ui.horizontal(|ui| {
            ui.label(text);
            // Otherwise half a number would be used while typing.
            changed |= ui.add(value.update_while_editing(false)).changed();
        });
    }
    if changed {
        let screen = ui
            .input(|input| input.viewport().monitor_size)
            .unwrap_or_else(|| ui.ctx().screen_rect().size());
        let units =
            |points: f32| (f64::from(points * OS_UNITS_PER_POINT) * DRAW_UNITS_PER_OS_UNIT) as i32;
        let screen = GridScreen {
            pixel_height: units(1.0),
            height: units(screen.y),
        };
        let size = GridAxis::typed(unit, spacing, divisions.clamp(0, 99), screen);
        return Some(ViewCommand::SetGridSize(size, axes));
    }
    if chosen.is_some() {
        ui.close_menu();
    }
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
