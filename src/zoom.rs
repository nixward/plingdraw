//! Zoom factors and the scroll position after a zoom, ported from `!Draw` 1.47.

use crate::drawdefs::ZOOM_MAX;
use crate::drawfile::{DRAW_UNITS_PER_OS_UNIT, DrawBBox, OptionsObject};

/// A zoom of `multiplier : divider`, each from 1 to [`ZOOM_MAX`].
///
/// The numbers are kept as they are, because 2:2 zooms in to 3:2 but 1:1 to 2:1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoomFactor {
    multiplier: i32,
    divider: i32,
}

impl ZoomFactor {
    pub const ONE: Self = Self {
        multiplier: 1,
        divider: 1,
    };

    /// Brings each number into range, as the Zoom dialog does (`0x384b4`).
    ///
    /// Pass 0 for a box that is empty.
    pub fn new(multiplier: i32, divider: i32) -> Self {
        Self {
            multiplier: multiplier.clamp(1, ZOOM_MAX),
            divider: divider.clamp(1, ZOOM_MAX),
        }
    }

    pub fn multiplier(self) -> i32 {
        self.multiplier
    }

    pub fn divider(self) -> i32 {
        self.divider
    }

    pub fn value(self) -> f64 {
        f64::from(self.multiplier) / f64::from(self.divider)
    }

    /// The nearest power of two in the direction of 1:1 (`0xb74c`).
    fn power_of_two(self) -> Self {
        let power = |ratio: i32| 1 << ratio.ilog2();
        if self.multiplier >= self.divider {
            Self::new(power(self.multiplier / self.divider), 1)
        } else {
            Self::new(1, power(self.divider / self.multiplier))
        }
    }

    /// One step in, or `None` at the limit (`0xb9f4`).
    fn stepped_in(self) -> Option<Self> {
        let Self {
            multiplier,
            divider,
        } = self;
        if multiplier == 1 && divider != 1 {
            Some(Self::new(1, divider - 1))
        } else if multiplier != ZOOM_MAX {
            Some(Self::new(multiplier + 1, divider))
        } else {
            None
        }
    }

    /// One step out, or `None` at the limit.
    fn stepped_out(self) -> Option<Self> {
        let Self {
            multiplier,
            divider,
        } = self;
        if multiplier != 1 {
            Some(Self::new(multiplier - 1, divider))
        } else if divider != ZOOM_MAX {
            Some(Self::new(1, divider + 1))
        } else {
            None
        }
    }

    /// The largest factor at which a box is smaller than the window (`0xb7d4`).
    ///
    /// `None` if the box is still too large at 1:8.
    fn fitting(area: DrawBBox, window: Viewport) -> Option<Self> {
        let fit = |pixels: i32, from: i32, to: i32| {
            f64::from(pixels) * DRAW_UNITS_PER_OS_UNIT / (f64::from(to) - f64::from(from))
        };
        let largest = fit(window.width, area.x0, area.x1).min(fit(window.height, area.y0, area.y1));

        let mut best: Option<Self> = None;
        for multiplier in 1..=ZOOM_MAX {
            for divider in 1..=ZOOM_MAX {
                let factor = Self {
                    multiplier,
                    divider,
                };
                // An exact fit does not count. Of equal factors, the first is kept.
                if factor.value() < largest && best.is_none_or(|b| factor.value() > b.value()) {
                    best = Some(factor);
                }
            }
        }
        best
    }
}

/// The part of a drawing that a window shows, in OS units.
///
/// The scroll position is that of the top left corner, with Y upwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Viewport {
    pub width: i32,
    pub height: i32,
    pub scroll_x: i32,
    pub scroll_y: i32,
}

impl Viewport {
    /// Keeps the middle of the window in place when the zoom changes (`0xbb48`).
    pub fn rezoomed(self, from: ZoomFactor, to: ZoomFactor) -> Self {
        let scroll = |scroll: i32, to_middle: i32| {
            let middle = f64::from(scroll) + f64::from(to_middle);
            (middle * to.value() / from.value() - f64::from(to_middle)) as i32
        };
        Self {
            scroll_x: scroll(self.scroll_x, self.width / 2),
            scroll_y: scroll(self.scroll_y, -(self.height / 2)),
            ..self
        }
    }

    /// Puts the middle of `area`, in Draw units, in the middle of the window (`0xb960`).
    fn centred_on(self, area: DrawBBox, zoom: ZoomFactor) -> Self {
        let middle =
            |a: i32, b: i32| ((f64::from(a) + f64::from(b)) * zoom.value() / 2.0) as i32 >> 8;
        Self {
            scroll_x: middle(area.x0, area.x1) - self.width / 2,
            scroll_y: middle(area.y0, area.y1) + self.height / 2,
            ..self
        }
    }
}

/// The zoom of one window.
///
/// After a change, move the window with [`Viewport::rezoomed`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zoom {
    factor: ZoomFactor,
    previous: ZoomFactor,
    /// Zoom lock: steps and zooming to a box use powers of two only.
    ///
    /// Turning it on does not change the zoom, and [`Zoom::set`] ignores it.
    pub locked: bool,
}

impl Default for Zoom {
    fn default() -> Self {
        Self {
            factor: ZoomFactor::ONE,
            previous: ZoomFactor::ONE,
            locked: false,
        }
    }
}

impl Zoom {
    pub fn factor(&self) -> ZoomFactor {
        self.factor
    }

    /// Changes to a factor from the Zoom dialog, and remembers the old one (`0xb638`).
    pub fn set(&mut self, factor: ZoomFactor) {
        if factor != self.factor {
            self.previous = self.factor;
            self.factor = factor;
        }
    }

    /// Goes back to 1:1, for `^D`.
    pub fn reset(&mut self) {
        self.set(ZoomFactor::ONE);
    }

    /// Swaps with the factor before the last change, for `^R` (`0x1cc60`).
    pub fn toggle_previous(&mut self) {
        self.set(self.previous);
    }

    /// Zooms in one step, for `^W` (`0xb9f4`).
    pub fn zoom_in(&mut self) {
        if self.locked {
            let factor = self.factor.power_of_two();
            self.set(if factor.divider != 1 {
                ZoomFactor::new(1, factor.divider / 2)
            } else {
                ZoomFactor::new(factor.multiplier * 2, 1)
            });
        } else if let Some(factor) = self.factor.stepped_in() {
            self.set(factor);
        }
    }

    /// Zooms out one step, for `^Q` and a double-click with Shift and Adjust.
    pub fn zoom_out(&mut self) {
        if self.locked {
            let factor = self.factor.power_of_two();
            self.set(if factor.multiplier != 1 {
                ZoomFactor::new(factor.multiplier / 2, 1)
            } else {
                ZoomFactor::new(1, factor.divider * 2)
            });
        } else if let Some(factor) = self.factor.stepped_out() {
            self.set(factor);
        }
    }

    /// Fills the window with a box dragged with Shift and Adjust (`0xb7d4`).
    ///
    /// The corners are in Draw units and can be in any order. Returns where the window
    /// goes, which is unchanged if the box has no width or no height.
    pub fn zoom_to_box(&mut self, area: DrawBBox, window: Viewport) -> Viewport {
        if area.x0 == area.x1 || area.y0 == area.y1 {
            return window;
        }
        let area = DrawBBox {
            x0: area.x0.min(area.x1),
            y0: area.y0.min(area.y1),
            x1: area.x0.max(area.x1),
            y1: area.y0.max(area.y1),
        };
        let mut factor = ZoomFactor::fitting(area, window).unwrap_or(self.factor);
        if self.locked {
            let fits = factor.value();
            factor = factor.power_of_two();
            // Below 1:1 that is closer, and `!Draw` leaves it there: see `docs/fixes.md`.
            if factor.value() > fits {
                factor = ZoomFactor::new(1, factor.divider * 2);
            }
        }
        self.set(factor);
        window.centred_on(area, factor)
    }

    /// Takes the zoom saved in a drawing (`0x14194`).
    ///
    /// Out of range numbers are a deliberate difference from `!Draw`: see `docs/fixes.md`.
    pub fn load(&mut self, options: &OptionsObject) {
        let number = |saved: u32| i32::try_from(saved).unwrap_or(ZOOM_MAX);
        self.set(ZoomFactor::new(
            number(options.zoom_multiplier),
            number(options.zoom_divider),
        ));
        self.locked = options.zoom_locked & 1 != 0;
    }

    /// Puts the zoom in the settings to be saved (`0x1449c`).
    pub fn store(&self, options: &mut OptionsObject) {
        options.zoom_multiplier = self.factor.multiplier as u32;
        options.zoom_divider = self.factor.divider as u32;
        options.zoom_locked = u32::from(self.locked);
    }
}
