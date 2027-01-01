//! The window on a drawing: its zoom, paper and scroll position, ported from `!Draw` 1.47.
//!
//! Most changes are also kept in [`NewDrawing`], for drawings started later.

use crate::drawfile::{DRAW_UNITS_PER_OS_UNIT, DrawBBox, DrawDocument, DrawObject, OptionsObject};
use crate::grid::{DrawingGrid, Grid, GridAxes, GridAxis, GridKind, GridSettings, GridUnit};
use crate::paper::{Paper, PaperSize, Printer};
use crate::path_entry::Coord;
use crate::render::ViewTransform;
use crate::zoom::{Viewport, Zoom, ZoomFactor};
use kurbo::Affine;

/// Size of a window when it opens (`0x3a254`). It starts at the top left of the sheet. In `!Draw`
/// that is always at the height of landscape A4: see `docs/fixes.md`.
const NEW_WINDOW: Viewport = Viewport {
    width: 500,
    height: 400,
    scroll_x: 0,
    scroll_y: i32::MAX,
};

/// A drag scrolls the window from this fraction of its size at each edge (`0x8938`).
const EDGE_FRACTION: i32 = 20;

/// The settings a new drawing starts with (`0x3ba80`). They last until the program ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NewDrawing {
    pub paper_size: PaperSize,
    pub landscape: bool,
    pub limits_shown: bool,
    pub grid: GridSettings,
    pub grid_shown: bool,
    pub grid_locked: bool,
    pub zoom: ZoomFactor,
    pub zoom_locked: bool,
}

impl Default for NewDrawing {
    fn default() -> Self {
        Self {
            paper_size: PaperSize::A4,
            landscape: false,
            limits_shown: false,
            grid: GridSettings::default(),
            grid_shown: false,
            grid_locked: false,
            zoom: ZoomFactor::ONE,
            zoom_locked: false,
        }
    }
}

/// Something chosen from a menu, or with a key or the mouse. Areas are in Draw units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ViewCommand {
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ZoomPrevious,
    SetZoom(ZoomFactor),
    ZoomToBox(DrawBBox),
    /// Also for new drawings. In `!Draw` `^L` is not (`0x1cbf4`): see `docs/fixes.md`.
    ToggleZoomLock,
    ToggleLimitsShown,
    /// Reset in the Paper limits menu.
    ResetLimits,
    SetLandscape(bool),
    SetPaperSize(PaperSize),
    SetOuterLimits(DrawBBox),
    SetInnerLimits(DrawBBox),
    ToggleGridShown,
    ToggleGridLock,
    ToggleGridAutoAdjust,
    SetGridKind(GridKind),
    SetGridUnit(GridUnit, GridAxes),
    /// A preset, or the result of [`GridAxis::typed`].
    SetGridSize(GridAxis, GridAxes),
    SetGridColour(u8),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    zoom: Zoom,
    paper: Paper,
    grid: DrawingGrid,
    window: Viewport,
}

impl View {
    /// A window on a new, empty drawing (`0xac5c`, `0xb0dc`).
    pub fn new(defaults: &NewDrawing, printer: &Printer) -> Self {
        let mut zoom = Zoom::default();
        zoom.set(defaults.zoom);
        zoom.locked = defaults.zoom_locked;
        let mut view = Self {
            zoom,
            paper: Paper::new(
                defaults.paper_size,
                defaults.landscape,
                defaults.limits_shown,
                printer,
            ),
            grid: DrawingGrid::new(&defaults.grid, defaults.grid_shown, defaults.grid_locked),
            window: NEW_WINDOW,
        };
        view.keep_on_sheet();
        view
    }

    /// A window on a drawing that was loaded (`0x164a8`).
    ///
    /// New drawings do not get any of its settings. In `!Draw` they get its zoom (`0xb72c`): see
    /// `docs/fixes.md`. Without saved settings, the paper is chosen to fit.
    pub fn open(document: &DrawDocument, defaults: &NewDrawing, printer: &Printer) -> Self {
        let mut view = Self::new(defaults, printer);
        let options = document.objects.iter().find_map(|object| match object {
            DrawObject::Options(options) => Some(options),
            _ => None,
        });
        if let Some(options) = options {
            view.paper.load(options, printer);
            view.grid.load(options);
            view.grid.load_view_settings(&document.objects);
            view.zoom.load(options);
        } else {
            view.paper.fit(document.bbox.x1, document.bbox.y1, printer);
        }
        view.scroll_to(NEW_WINDOW.scroll_x, NEW_WINDOW.scroll_y);
        view
    }

    /// Uses the paper of another window on the same drawing. In `!Draw` it belongs to the drawing,
    /// unlike the zoom and the grid (`0xbc7c`).
    pub fn share_paper(&mut self, paper: &Paper) {
        self.paper = *paper;
        self.keep_on_sheet();
    }

    /// Puts the settings in those to be saved (`0x1449c`).
    pub fn store(&self, options: &mut OptionsObject) {
        self.paper.store(options);
        self.grid.store(options);
        self.zoom.store(options);
    }

    pub fn zoom(&self) -> &Zoom {
        &self.zoom
    }

    pub fn paper(&self) -> &Paper {
        &self.paper
    }

    pub fn grid(&self) -> &DrawingGrid {
        &self.grid
    }

    /// The grid drawn and snapped to at this zoom.
    pub fn resolved_grid(&self) -> Grid {
        self.grid.settings().resolve(self.zoom.factor().value())
    }

    /// Moves a point to the grid, if it is locked (`0x173c4`).
    pub fn snap(&self, at: Coord) -> Coord {
        if self.grid.locked {
            self.resolved_grid().snap(at.0, at.1)
        } else {
            at
        }
    }

    pub fn window(&self) -> Viewport {
        self.window
    }

    pub fn apply(&mut self, command: ViewCommand, defaults: &mut NewDrawing, printer: &Printer) {
        match command {
            ViewCommand::ZoomIn => self.change_zoom(defaults, Zoom::zoom_in),
            ViewCommand::ZoomOut => self.change_zoom(defaults, Zoom::zoom_out),
            ViewCommand::ZoomReset => self.change_zoom(defaults, Zoom::reset),
            ViewCommand::ZoomPrevious => self.change_zoom(defaults, Zoom::toggle_previous),
            ViewCommand::SetZoom(factor) => self.change_zoom(defaults, |zoom| zoom.set(factor)),
            ViewCommand::ZoomToBox(area) => {
                self.window = self.zoom.zoom_to_box(area, self.window);
                defaults.zoom = self.zoom.factor();
            }
            ViewCommand::ToggleZoomLock => {
                self.zoom.locked = !self.zoom.locked;
                defaults.zoom_locked = self.zoom.locked;
            }
            ViewCommand::ToggleLimitsShown => {
                self.paper.toggle_shown();
                defaults.limits_shown = self.paper.is_shown();
            }
            // New drawings always start with the printer's limits.
            ViewCommand::ResetLimits => self.paper.reset_limits(printer),
            ViewCommand::SetLandscape(landscape) => {
                self.paper.set_landscape(landscape, printer);
                defaults.landscape = landscape;
            }
            ViewCommand::SetPaperSize(size) => {
                self.paper.set_size(size, printer);
                defaults.paper_size = size;
            }
            ViewCommand::SetOuterLimits(limits) => self.paper.set_outer_limits(limits),
            ViewCommand::SetInnerLimits(limits) => self.paper.set_inner_limits(limits, printer),
            ViewCommand::ToggleGridShown => {
                self.grid.shown = !self.grid.shown;
                defaults.grid_shown = self.grid.shown;
            }
            ViewCommand::ToggleGridLock => {
                self.grid.locked = !self.grid.locked;
                defaults.grid_locked = self.grid.locked;
            }
            ViewCommand::ToggleGridAutoAdjust => {
                self.grid.auto_adjust = !self.grid.auto_adjust;
                defaults.grid.auto_adjust = self.grid.auto_adjust;
            }
            ViewCommand::SetGridKind(kind) => {
                self.grid.kind = kind;
                defaults.grid.kind = kind;
            }
            ViewCommand::SetGridUnit(unit, axes) => {
                self.grid.set_unit(unit, axes);
                self.keep_grid_size(axes, defaults);
            }
            ViewCommand::SetGridSize(size, axes) => {
                self.grid.set_size(size, axes);
                self.keep_grid_size(axes, defaults);
            }
            // New drawings always start with the standard colour.
            ViewCommand::SetGridColour(colour) => self.grid.colour = colour,
        }
        self.keep_on_sheet();
    }

    /// Keeps the size for new drawings, which have the same one on both axes (`0x1b214`).
    ///
    /// The `(y only)` entries are not kept. After the others, the size of Y is.
    fn keep_grid_size(&self, axes: GridAxes, defaults: &mut NewDrawing) {
        if axes == GridAxes::Both {
            let size = self.grid.settings().y;
            (defaults.grid.x, defaults.grid.y) = (size, size);
        }
    }

    /// Changes the size of the window, in OS units. The top left stays in place.
    pub fn resize(&mut self, width: i32, height: i32) {
        self.window.width = width;
        self.window.height = height;
        self.keep_on_sheet();
    }

    /// Scrolls to the right and up, in OS units.
    pub fn scroll_by(&mut self, x: i32, y: i32) {
        self.window.scroll_x = self.window.scroll_x.saturating_add(x);
        self.window.scroll_y = self.window.scroll_y.saturating_add(y);
        self.keep_on_sheet();
    }

    /// Puts a point of the sheet at the top left of the window, in OS units.
    pub fn scroll_to(&mut self, x: i32, y: i32) {
        self.window.scroll_x = x;
        self.window.scroll_y = y;
        self.keep_on_sheet();
    }

    /// One step of the scrolling during a drag (`0x886c`). Returns whether the pointer is
    /// close enough to an edge for it.
    ///
    /// The pointer is at a distance right and down from the top left of the window, in OS
    /// units. Scrolling is faster nearer the edge.
    pub fn scroll_at_edge(&mut self, x: i32, y: i32) -> bool {
        let step = |from_start: i32, size: i32| {
            let from_start = from_start.clamp(0, size);
            let from_end = size - from_start;
            let zone = size / EDGE_FRACTION;
            if from_end <= zone {
                Some(2 * (zone - from_end))
            } else if from_start <= zone {
                Some(-2 * (zone - from_start))
            } else {
                None
            }
        };
        let Viewport { width, height, .. } = self.window;
        let right = step(x, width);
        // Y goes up, so it starts at the bottom.
        let up = step(height.saturating_sub(y), height);
        self.scroll_by(right.unwrap_or(0), up.unwrap_or(0));
        right.is_some() || up.is_some()
    }

    /// Width and height of the sheet at this zoom, in OS units (`0x81f4`).
    ///
    /// Rounded up to whole RISC OS pixels, which are 2 units.
    pub fn sheet_size(&self) -> (i32, i32) {
        let sheet = self.paper.sheet();
        let size = |length: i32| {
            let length = (f64::from(length) * self.scale()) as i32;
            (length + 1) & !1
        };
        (size(sheet.x1), size(sheet.y1))
    }

    /// The point in the drawing at a distance right and down from the top left of the
    /// window, in OS units.
    pub fn to_drawing(&self, x: f64, y: f64) -> Coord {
        (
            ((f64::from(self.window.scroll_x) + x) / self.scale()) as i32,
            ((f64::from(self.window.scroll_y) - y) / self.scale()) as i32,
        )
    }

    /// The bottom left of what can be seen of the sheet, on the grid if it is locked.
    pub fn bottom_left(&self) -> Coord {
        let (x, y) = self.snap(self.to_drawing(0.0, f64::from(self.window.height)));
        (x.max(0), y.max(0))
    }

    /// Maps the drawing to the pixels of the window.
    ///
    /// The sheet always starts on a whole pixel.
    pub fn transform(&self, pixels_per_os_unit: f64) -> ViewTransform {
        let scale = self.scale() * pixels_per_os_unit;
        let origin = |scroll: i32| (f64::from(scroll) * pixels_per_os_unit).round();
        ViewTransform {
            affine: Affine::translate((
                -origin(self.window.scroll_x),
                origin(self.window.scroll_y),
            )) * Affine::scale_non_uniform(scale, -scale),
            scale: scale as f32,
        }
    }

    /// OS units per Draw unit.
    fn scale(&self) -> f64 {
        self.zoom.factor().value() / DRAW_UNITS_PER_OS_UNIT
    }

    fn change_zoom(&mut self, defaults: &mut NewDrawing, change: impl FnOnce(&mut Zoom)) {
        // The middle of what can be seen of the sheet stays in place.
        let (width, height) = self.sheet_size();
        let middle = (
            self.window.width.min(width) / 2,
            self.window.height.min(height) / 2,
        );
        self.change_zoom_about(middle, defaults, change);
    }

    /// Zooms in or out one step, and keeps what is this far right and down from the top left of
    /// the window, in OS units, in place.
    pub fn zoom_step_at(&mut self, at: (i32, i32), zoom_in: bool, defaults: &mut NewDrawing) {
        let step = if zoom_in {
            Zoom::zoom_in
        } else {
            Zoom::zoom_out
        };
        self.change_zoom_about(at, defaults, step);
    }

    fn change_zoom_about(
        &mut self,
        at: (i32, i32),
        defaults: &mut NewDrawing,
        change: impl FnOnce(&mut Zoom),
    ) {
        let from = self.zoom.factor();
        change(&mut self.zoom);
        let moved = self.window.rezoomed_about(at, from, self.zoom.factor());
        self.window.scroll_x = moved.scroll_x;
        self.window.scroll_y = moved.scroll_y;
        defaults.zoom = self.zoom.factor();
        self.keep_on_sheet();
    }

    /// Does what the Wimp does when a window is opened beyond the edge of the sheet.
    ///
    /// The Wimp also makes the window smaller if the sheet does not fill it. Here the
    /// sheet stays at the top left.
    fn keep_on_sheet(&mut self) {
        let (width, height) = self.sheet_size();
        let window = &mut self.window;
        window.scroll_x = window.scroll_x.min(width - window.width).max(0);
        window.scroll_y = window.scroll_y.max(window.height).min(height);
    }
}
