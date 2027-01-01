//! Grid spacing, auto-adjust and snapping, ported from `!Draw` 1.47.
//!
//! The integer truncation is deliberate: it decides which point a click lands on.

use crate::drawdefs::{GRID_PRESETS_CM, GRID_PRESETS_INCH, UNITS_PER_CM, UNITS_PER_INCH, ZOOM_MAX};
use crate::drawfile::{
    DrawObject, OptionsObject, read_fpa_double, read_u32, write_fpa_double, write_u32,
};
use crate::object_type::VIEW_SETTINGS;

/// sin 60° to the precision `!Draw` stores (`0x171fc`).
pub(crate) const SIN_60: f64 = 0.866_025_404;

/// Smallest spacing auto-adjust works with, in Draw units (`0x175a0`).
const MIN_SPACING: f64 = 0.01;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridUnit {
    Inch,
    Centimetre,
}

impl GridUnit {
    pub const fn draw_units(self) -> i32 {
        match self {
            Self::Inch => UNITS_PER_INCH,
            Self::Centimetre => UNITS_PER_CM,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridKind {
    Rectangular,
    Isometric,
}

/// User-visible grid settings for one axis; `!Draw` keeps X and Y separately.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridAxis {
    pub unit: GridUnit,
    /// Major spacing in `unit`s.
    pub spacing: f64,
    /// Subdivisions per major interval.
    pub divisions: i32,
}

/// Screen measurements that limit a typed grid spacing, in Draw units at 1:1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridScreen {
    pub pixel_height: i32,
    pub height: i32,
}

impl GridAxis {
    /// One of the ready-made grids in the Inch and cm menus, counting from 0 (`0x1b1e4`).
    pub fn preset(unit: GridUnit, index: usize) -> Option<Self> {
        let presets: &[(f64, i32)] = match unit {
            GridUnit::Inch => &GRID_PRESETS_INCH,
            GridUnit::Centimetre => &GRID_PRESETS_CM,
        };
        presets.get(index).map(|&(spacing, divisions)| Self {
            unit,
            spacing,
            divisions,
        })
    }

    /// A grid typed into the Spacing and Subdivisions boxes (`0x1b100`).
    ///
    /// The spacing is at most the height of the screen. Neither it nor a subdivision
    /// may be less than a pixel high at the largest zoom. Both axes use these limits.
    /// Pass 0 for anything that is not a number.
    pub fn typed(unit: GridUnit, spacing: f64, divisions: i32, screen: GridScreen) -> Self {
        let scale = f64::from(unit.draw_units());
        let min = f64::from(screen.pixel_height) / (scale * f64::from(ZOOM_MAX));
        let max = f64::from(screen.height) / scale;
        let spacing = spacing.max(min).min(max);
        let mut divisions = if divisions == 0 { 1 } else { divisions };
        // This also catches negative numbers.
        if spacing / f64::from(divisions) < min {
            divisions = (spacing / min) as i32;
        }
        Self {
            unit,
            spacing,
            divisions,
        }
    }

    fn resolve(self, auto_adjust: bool, zoom: f64) -> ResolvedAxis {
        let mut spacing = self.spacing * f64::from(self.unit.draw_units());
        let mut divisions = self.divisions.max(1);
        // The original would not terminate on a zero or negative spacing.
        if !auto_adjust || spacing.is_nan() || spacing < MIN_SPACING {
            return ResolvedAxis { spacing, divisions };
        }

        let limit = f64::from(ZOOM_MAX);
        let zoom = zoom.clamp(1.0 / limit, limit);
        let minor = spacing / f64::from(divisions);
        let (finest, coarsest) = (minor / 2.0, minor * 2.0);
        let zoomed = zoom * spacing;
        let on_screen = |d: i32| zoomed / f64::from(d);

        while on_screen(divisions) > coarsest {
            divisions *= 2;
        }

        // Too dense: drop subdivisions by 2 where they divide evenly, else by 5.
        while divisions > 1 && on_screen(divisions) < finest {
            if divisions % 2 == 0 {
                divisions /= 2;
            } else if divisions % 5 == 0 {
                divisions /= 5;
            } else {
                break;
            }
        }
        while divisions > 1 && on_screen(divisions) < finest {
            divisions /= 2;
        }

        // Still too dense with no subdivisions left: widen the major spacing.
        if on_screen(divisions) < finest {
            divisions = 1;
            while zoom * spacing < finest {
                spacing *= 2.0;
            }
        }
        ResolvedAxis { spacing, divisions }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridSettings {
    pub kind: GridKind,
    pub x: GridAxis,
    pub y: GridAxis,
    pub auto_adjust: bool,
}

impl Default for GridSettings {
    /// `!Draw`'s built-in startup grid: 1 cm with 2 subdivisions (`0x39d60`).
    fn default() -> Self {
        let axis = GridAxis {
            unit: GridUnit::Centimetre,
            spacing: 1.0,
            divisions: 2,
        };
        Self {
            kind: GridKind::Rectangular,
            x: axis,
            y: axis,
            auto_adjust: false,
        }
    }
}

impl GridSettings {
    /// Works out the grid actually drawn and snapped to at `zoom` (`0x173d4`).
    pub fn resolve(&self, zoom: f64) -> Grid {
        Grid {
            kind: self.kind,
            x: self.x.resolve(self.auto_adjust, zoom),
            y: self.y.resolve(self.auto_adjust, zoom),
        }
    }
}

/// Which axes an entry in the grid menu changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridAxes {
    Both,
    /// The `(y only)` entries.
    YOnly,
}

/// Largest spacing and number of subdivisions taken from a file. See `docs/fixes.md`.
const MAX_FILE_SPACING: f64 = 1000.0;
const MAX_FILE_DIVISIONS: u32 = 1000;
/// Length of the object for the size of Y and the colour, without its type and size.
const VIEW_SETTINGS_LEN: usize = 36;
/// Dark blue, from the `gridcol` icon in `!Draw`'s `paper` window template.
const GRID_COLOUR: u8 = 8;

/// The grid of one drawing, as set in the Grid menu.
///
/// Each axis remembers a size in inches and another in centimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawingGrid {
    pub shown: bool,
    pub locked: bool,
    pub auto_adjust: bool,
    pub kind: GridKind,
    /// Number of a colour in the desktop palette.
    pub colour: u8,
    x: AxisSizes,
    y: AxisSizes,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct AxisSizes {
    unit: GridUnit,
    inch: GridAxis,
    centimetre: GridAxis,
}

impl AxisSizes {
    fn current(self) -> GridAxis {
        match self.unit {
            GridUnit::Inch => self.inch,
            GridUnit::Centimetre => self.centimetre,
        }
    }

    fn set(&mut self, size: GridAxis) {
        self.unit = size.unit;
        match size.unit {
            GridUnit::Inch => self.inch = size,
            GridUnit::Centimetre => self.centimetre = size,
        }
    }
}

impl DrawingGrid {
    /// The grid of a new drawing (`0xb25c`). The unit not in use starts with its first preset.
    pub fn new(settings: &GridSettings, shown: bool, locked: bool) -> Self {
        let first = |unit, (spacing, divisions)| GridAxis {
            unit,
            spacing,
            divisions,
        };
        let sizes = |size: GridAxis| {
            let mut sizes = AxisSizes {
                unit: size.unit,
                inch: first(GridUnit::Inch, GRID_PRESETS_INCH[0]),
                centimetre: first(GridUnit::Centimetre, GRID_PRESETS_CM[0]),
            };
            sizes.set(size);
            sizes
        };
        Self {
            shown,
            locked,
            auto_adjust: settings.auto_adjust,
            kind: settings.kind,
            colour: GRID_COLOUR,
            x: sizes(settings.x),
            y: sizes(settings.y),
        }
    }

    pub fn settings(&self) -> GridSettings {
        GridSettings {
            kind: self.kind,
            x: self.x.current(),
            y: self.y.current(),
            auto_adjust: self.auto_adjust,
        }
    }

    /// Changes the unit, going back to the size last used with it.
    pub fn set_unit(&mut self, unit: GridUnit, axes: GridAxes) {
        if axes == GridAxes::Both {
            self.x.unit = unit;
        }
        self.y.unit = unit;
    }

    pub fn set_size(&mut self, size: GridAxis, axes: GridAxes) {
        if axes == GridAxes::Both {
            self.x.set(size);
        }
        self.y.set(size);
    }

    /// Takes the settings saved in a drawing (`0x14194`).
    ///
    /// Sizes that `!Draw` cannot save are brought into range: see `docs/fixes.md`.
    pub fn load(&mut self, options: &OptionsObject) {
        let size = size_in_file(
            options.grid_spacing,
            options.grid_divisions,
            options.grid_centimetres,
        );
        self.set_size(size, GridAxes::Both);
        self.kind = if options.grid_isometric & 1 != 0 {
            GridKind::Isometric
        } else {
            GridKind::Rectangular
        };
        self.auto_adjust = options.grid_auto_adjust & 1 != 0;
        self.shown = options.grid_shown & 1 != 0;
        self.locked = options.grid_locked & 1 != 0;
    }

    /// Takes the size of Y and the colour, which are saved in an object of their own
    /// (`0x146b4`). Older files do not have it, and use the size of X for both.
    pub fn load_view_settings(&mut self, objects: &[DrawObject]) {
        let payload = objects.iter().find_map(|object| match object {
            DrawObject::Raw {
                object_type: VIEW_SETTINGS,
                payload,
                ..
            } if payload.len() == VIEW_SETTINGS_LEN => Some(payload),
            _ => None,
        });
        if let Some(payload) = payload {
            let word = |offset| read_u32(payload, offset);
            let size = size_in_file(read_fpa_double(payload, 16), word(24), word(28));
            self.set_size(size, GridAxes::YOnly);
            self.colour = (word(32) & 15) as u8;
        }
    }

    /// The object for the size of Y and the colour (`0x147c0`).
    pub fn view_settings(&self) -> DrawObject {
        let size = self.y.current();
        let mut payload = vec![0; 16];
        write_fpa_double(&mut payload, size.spacing);
        write_u32(&mut payload, size.divisions as u32);
        write_u32(&mut payload, u32::from(size.unit == GridUnit::Centimetre));
        write_u32(&mut payload, self.colour.into());
        DrawObject::Raw {
            object_type: VIEW_SETTINGS,
            bbox: Some(OptionsObject::default().bbox),
            payload: payload.into(),
        }
    }

    /// Puts the settings in those to be saved (`0x1449c`), except for the size of Y and the
    /// colour: see [`Self::view_settings`].
    pub fn store(&self, options: &mut OptionsObject) {
        let size = self.x.current();
        options.grid_spacing = size.spacing;
        options.grid_divisions = size.divisions as u32;
        options.grid_centimetres = u32::from(size.unit == GridUnit::Centimetre);
        options.grid_isometric = u32::from(self.kind == GridKind::Isometric);
        options.grid_auto_adjust = u32::from(self.auto_adjust);
        options.grid_shown = u32::from(self.shown);
        options.grid_locked = u32::from(self.locked);
    }
}

/// A size from a file, brought into range: see `docs/fixes.md`.
fn size_in_file(spacing: f64, divisions: u32, centimetres: u32) -> GridAxis {
    GridAxis {
        unit: if centimetres & 1 != 0 {
            GridUnit::Centimetre
        } else {
            GridUnit::Inch
        },
        spacing: if spacing > 0.0 {
            spacing.min(MAX_FILE_SPACING)
        } else {
            1.0
        },
        divisions: divisions.clamp(1, MAX_FILE_DIVISIONS) as i32,
    }
}

/// One axis of a resolved grid, in Draw units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedAxis {
    pub spacing: f64,
    pub divisions: i32,
}

impl ResolvedAxis {
    /// Distance between neighbouring grid points, truncated to whole Draw units.
    pub fn step(self) -> i32 {
        (self.spacing / f64::from(self.divisions)) as i32
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    pub kind: GridKind,
    pub x: ResolvedAxis,
    pub y: ResolvedAxis,
}

impl Grid {
    /// Moves a point to its grid point (`0x17210`).
    pub fn snap(&self, x: i32, y: i32) -> (i32, i32) {
        match self.kind {
            GridKind::Rectangular => (
                snap_rectangular(x, self.x.step()),
                snap_rectangular(y, self.y.step()),
            ),
            GridKind::Isometric => self.snap_isometric(x, y),
        }
    }

    /// Compares one lattice point in each of the two columns around `x`.
    ///
    /// Columns are `sin 60° * step` apart and alternate columns are offset by
    /// half a step. Only the Y axis settings matter for an isometric grid.
    fn snap_isometric(&self, x: i32, y: i32) -> (i32, i32) {
        let step = self.y.step();
        let column = (f64::from(step) * SIN_60) as i32;
        let row = (step + 1) / 2;

        let (column_index, left, right) = if column == 0 {
            (x, x, x)
        } else {
            let index = x / column;
            (index, index * column, index * column + column)
        };
        let (left_y, right_y) = if row == 0 {
            (y, y)
        } else {
            let index = y / row;
            let base = index * row;
            if (index ^ column_index) & 1 == 0 {
                (base, base + row)
            } else {
                (base + row, base)
            }
        };

        let distance = |px: i32, py: i32| {
            let (dx, dy) = (f64::from(px) - f64::from(x), f64::from(py) - f64::from(y));
            dx * dx + dy * dy
        };
        if distance(left, left_y) < distance(right, right_y) {
            (left, left_y)
        } else {
            (right, right_y)
        }
    }

    /// Offset used when `!Draw` displaces something by one step (`0x17160`).
    ///
    /// It is to the right and down, so Y is negative.
    /// With grid lock off it is a fixed half centimetre, whatever the grid.
    pub fn nudge(&self, locked: bool) -> (i32, i32) {
        match (locked, self.kind) {
            (false, GridKind::Rectangular) => (9072, -9072),
            (false, GridKind::Isometric) => (7856, -4536),
            (true, GridKind::Rectangular) => (self.x.step(), -self.y.step()),
            (true, GridKind::Isometric) => {
                let step = self.y.step();
                ((f64::from(step) * SIN_60) as i32, -(step / 2))
            }
        }
    }
}

/// Division truncates toward zero, so halfway behaviour differs below zero.
fn snap_rectangular(value: i32, step: i32) -> i32 {
    if step == 0 {
        value
    } else {
        (value + (step >> 1)) / step * step
    }
}
