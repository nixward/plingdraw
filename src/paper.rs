//! Paper sizes and the paper limits, ported from `!Draw` 1.47.
//!
//! Three rectangles are easy to confuse, all in Draw units:
//!
//! - The *sheet* is the paper size chosen in the menu. It sets how far a window scrolls.
//! - The *outer limits* are the edges of the page that will be printed.
//! - The *inner limits* are the part of that page the printer can reach.
//!
//! The limits come from the printer until the user moves them. Without a printer they are
//! those of the sheet.

use crate::drawdefs::PAPER_SIZES;
use crate::drawfile::{DrawBBox, OptionsObject};
use crate::path_entry::Coord;

const SHOW: u32 = 1;
const LANDSCAPE: u32 = 1 << 4;
/// The limits are the printer's; ticked as Reset in the menu.
const PRINTER_LIMITS: u32 = 1 << 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaperSize {
    A0,
    A1,
    A2,
    A3,
    A4,
    A5,
}

impl PaperSize {
    /// In the order of the menu.
    pub const ALL: [Self; 6] = [Self::A0, Self::A1, Self::A2, Self::A3, Self::A4, Self::A5];

    /// Width and height when portrait.
    pub fn portrait(self) -> (i32, i32) {
        PAPER_SIZES[PAPER_SIZES.len() - 1 - self as usize]
    }

    fn word(self) -> u32 {
        (self as u32 + 1) << 8
    }

    /// `None` for a number that is not in the menu; `!Draw` treats it as A4 (`0xbc7c`).
    fn from_word(word: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|size| size.word() == word)
    }
}

/// The page in the current printer (`0x1f42c`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Printer {
    pub page: DrawBBox,
    pub printable: DrawBBox,
}

impl Default for Printer {
    /// No printer, for which `!Draw` has portrait A4 without margins (`0x3abbc`).
    fn default() -> Self {
        let (x1, y1) = PaperSize::A4.portrait();
        let page = DrawBBox {
            x0: 0,
            y0: 0,
            x1,
            y1,
        };
        Self {
            page,
            printable: page,
        }
    }
}

impl Printer {
    fn is_none(&self) -> bool {
        *self == Self::default()
    }

    fn is_landscape(&self) -> bool {
        self.page.y1 - self.page.y0 < self.page.x1 - self.page.x0
    }
}

/// The corner of the outer limits that a click with Ctrl moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitCorner {
    /// Select.
    BottomLeft,
    /// Adjust.
    TopRight,
}

/// The paper settings of one drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Paper {
    /// Kept as they were in the file, so that it is saved unchanged.
    size: u32,
    options: u32,
    outer: DrawBBox,
}

impl Paper {
    /// Paper for a new drawing, which always starts with the printer's limits (`0xae0c`).
    pub fn new(size: PaperSize, landscape: bool, shown: bool, printer: &Printer) -> Self {
        let mut options = PRINTER_LIMITS;
        if landscape {
            options |= LANDSCAPE;
        }
        if shown {
            options |= SHOW;
        }
        let mut paper = Self {
            size: size.word(),
            options,
            outer: printer.page,
        };
        paper.use_printer_limits(printer);
        paper
    }

    /// Takes the settings saved in a drawing (`0x14408`).
    ///
    /// Files do not hold the limits themselves, so limits that were moved are lost.
    pub fn load(&mut self, options: &OptionsObject, printer: &Printer) {
        self.size = options.paper_size;
        self.options = options.paper_options;
        self.use_printer_limits(printer);
    }

    /// Puts the settings in those to be saved (`0x1449c`).
    pub fn store(&self, options: &mut OptionsObject) {
        options.paper_size = self.size;
        options.paper_options = self.options;
    }

    /// The size ticked in the menu, if any.
    pub fn size(&self) -> Option<PaperSize> {
        PaperSize::from_word(self.size)
    }

    pub fn is_landscape(&self) -> bool {
        self.options & LANDSCAPE != 0
    }

    pub fn is_shown(&self) -> bool {
        self.options & SHOW != 0
    }

    /// Whether the limits follow the printer; ticked as Reset in the menu.
    pub fn has_printer_limits(&self) -> bool {
        self.options & PRINTER_LIMITS != 0
    }

    /// The sheet, which sets how far a window can scroll (`0xbc7c`, `0x81f4`).
    pub fn sheet(&self) -> DrawBBox {
        let (width, height) = self.size().unwrap_or(PaperSize::A4).portrait();
        let (x1, y1) = if self.is_landscape() {
            (height, width)
        } else {
            (width, height)
        };
        DrawBBox {
            x0: 0,
            y0: 0,
            x1,
            y1,
        }
    }

    pub fn set_size(&mut self, size: PaperSize, printer: &Printer) {
        self.size = size.word();
        self.use_printer_limits(printer);
    }

    pub fn set_landscape(&mut self, landscape: bool, printer: &Printer) {
        if landscape {
            self.options |= LANDSCAPE;
        } else {
            self.options &= !LANDSCAPE;
        }
        self.use_printer_limits(printer);
    }

    pub fn toggle_shown(&mut self) {
        self.options ^= SHOW;
    }

    /// Reset in the menu (`0x1bd38`).
    ///
    /// Choosing it when it is already ticked leaves the limits in place, but they stop
    /// following the printer.
    pub fn toggle_printer_limits(&mut self, printer: &Printer) {
        self.options ^= PRINTER_LIMITS;
        self.use_printer_limits(printer);
    }

    /// Call when the printer changes; limits that were moved stay (`0x1f508`).
    pub fn printer_changed(&mut self, printer: &Printer) {
        self.use_printer_limits(printer);
    }

    /// Chooses the paper for a drawing opened in a new window with no settings (`0x16330`).
    ///
    /// `x1` and `y1` are the top right of the drawing. Its bottom left is not used.
    pub fn fit(&mut self, x1: i32, y1: i32, printer: &Printer) {
        // The smallest sheet that is large enough, or A0, and how far its corner is.
        let smallest = |landscape: bool| {
            let sheet = |size: PaperSize| match (landscape, size.portrait()) {
                (true, (width, height)) => (height, width),
                (false, portrait) => portrait,
            };
            let size = PaperSize::ALL
                .into_iter()
                .rev()
                .find(|&size| sheet(size).0 >= x1 && sheet(size).1 >= y1)
                .unwrap_or(PaperSize::A0);
            let (width, height) = sheet(size);
            let (dx, dy) = (
                f64::from(x1) - f64::from(width),
                f64::from(y1) - f64::from(height),
            );
            (size, dx * dx + dy * dy)
        };
        let (portrait, portrait_distance) = smallest(false);
        let (landscape, landscape_distance) = smallest(true);
        if portrait_distance < landscape_distance {
            self.size = portrait.word();
            self.options &= !LANDSCAPE;
        } else {
            self.size = landscape.word();
            self.options |= LANDSCAPE;
        }
        self.use_printer_limits(printer);
    }

    /// The edges of the page to be printed.
    pub fn outer_limits(&self) -> DrawBBox {
        self.outer
    }

    /// The part of the page the printer can reach (`0x1fcb4`).
    ///
    /// The printer's margins are scaled with the outer limits, and turned a quarter
    /// anticlockwise if the paper is not the same way round as the printer's.
    pub fn inner_limits(&self, printer: &Printer) -> DrawBBox {
        let (page, printable, outer) = (printer.page, printer.printable, self.outer);
        let left = f64::from(printable.x0 - page.x0);
        let bottom = f64::from(printable.y0 - page.y0);
        // These two are negative.
        let right = f64::from(printable.x1 - page.x1);
        let top = f64::from(printable.y1 - page.y1);
        let page_width = f64::from(page.x1 - page.x0);
        let page_height = f64::from(page.y1 - page.y0);
        let width = f64::from(outer.x1) - f64::from(outer.x0);
        let height = f64::from(outer.y1) - f64::from(outer.y0);

        if printer.is_landscape() == self.is_landscape() {
            let (x, y) = (width / page_width, height / page_height);
            DrawBBox {
                x0: outer.x0 + (left * x) as i32,
                y0: outer.y0 + (bottom * y) as i32,
                x1: outer.x1 + (right * x) as i32,
                y1: outer.y1 + (top * y) as i32,
            }
        } else {
            let (x, y) = (width / page_height, height / page_width);
            DrawBBox {
                x0: outer.x0 - (top * x) as i32,
                y0: outer.y0 + (left * y) as i32,
                x1: outer.x1 - (bottom * x) as i32,
                y1: outer.y1 + (right * y) as i32,
            }
        }
    }

    /// Moves the limits without changing their size, for a click with Ctrl (`0x8aa0`).
    ///
    /// Snap `to` to the grid first if it is locked.
    pub fn move_limits(&mut self, corner: LimitCorner, to: Coord) {
        self.options &= !PRINTER_LIMITS;
        let (from_x, from_y) = match corner {
            LimitCorner::BottomLeft => (self.outer.x0, self.outer.y0),
            LimitCorner::TopRight => (self.outer.x1, self.outer.y1),
        };
        let (dx, dy) = (to.0 - from_x, to.1 - from_y);
        self.outer = DrawBBox {
            x0: self.outer.x0 + dx,
            y0: self.outer.y0 + dy,
            x1: self.outer.x1 + dx,
            y1: self.outer.y1 + dy,
        };
    }

    /// Sets the outer limits, for a drag with Ctrl and Select (`0x8b78`).
    ///
    /// The corners can be in any order.
    pub fn set_outer_limits(&mut self, limits: DrawBBox) {
        self.options &= !PRINTER_LIMITS;
        self.outer = sorted(limits);
    }

    /// Sets the outer limits from inner ones, for a drag with Ctrl and Adjust (`0x8bd4`).
    ///
    /// The margins keep the size they had before.
    pub fn set_inner_limits(&mut self, limits: DrawBBox, printer: &Printer) {
        self.options &= !PRINTER_LIMITS;
        let (inner, limits) = (self.inner_limits(printer), sorted(limits));
        self.outer = DrawBBox {
            x0: limits.x0 - (inner.x0 - self.outer.x0),
            y0: limits.y0 - (inner.y0 - self.outer.y0),
            x1: limits.x1 + (self.outer.x1 - inner.x1),
            y1: limits.y1 + (self.outer.y1 - inner.y1),
        };
    }

    /// Copies the printer's page, turned if the paper is landscape (`0xbd2c`).
    ///
    /// A landscape page in the printer is turned as well, which makes it portrait.
    ///
    /// Without a printer `!Draw` has the limits of A4 whatever the paper size is: see
    /// `docs/fixes.md`.
    fn use_printer_limits(&mut self, printer: &Printer) {
        if !self.has_printer_limits() {
            return;
        }
        if printer.is_none() {
            self.outer = self.sheet();
            return;
        }
        let page = printer.page;
        self.outer = if self.is_landscape() {
            DrawBBox {
                x1: page.x0 + (page.y1 - page.y0),
                y1: page.y0 + (page.x1 - page.x0),
                ..page
            }
        } else {
            page
        };
    }
}

fn sorted(area: DrawBBox) -> DrawBBox {
    DrawBBox {
        x0: area.x0.min(area.x1),
        y0: area.y0.min(area.y1),
        x1: area.x0.max(area.x1),
        y1: area.y0.max(area.y1),
    }
}
