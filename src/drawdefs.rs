//! Constants recovered from the unsqueezed `!Draw` 1.47 image.
//!
//! Addresses in the comments are guest addresses in that image; see
//! `docs/re-draw-binary.md` for the code that uses each table.

/// Draw units per inch (`0x120d4`).
pub const UNITS_PER_INCH: i32 = 46_080;
/// Draw units per centimetre as `!Draw` rounds it, not 46080 / 2.54 (`0x120d4`).
pub const UNITS_PER_CM: i32 = 18_144;

/// Largest coordinate magnitude `!Draw` accepts, in Draw units (`0x121d0`, `0x27db4`).
pub const MAX_COORDINATE: i32 = 7_339_776;

/// Zoom numerator and denominator are each clamped to `1..=ZOOM_MAX` (`0x1c2dc`).
pub const ZOOM_MAX: i32 = 8;

/// `Style > Line width` presets; 0 is the one-pixel "Thin" line (`0x3a918`).
pub const LINE_WIDTHS: [i32; 6] = [0, 160, 320, 640, 1280, 2560];

/// `Style > Font size` presets in Draw units: 8, 10, 12, 14 and 20 pt (`0x3a900`).
pub const FONT_SIZES: [i32; 5] = [5120, 6400, 7680, 8960, 12_800];

/// Triangle cap width/height presets, in sixteenths of the line width (`0x3a970`).
pub const CAP_SIZES: [u8; 4] = [16, 32, 48, 64];

/// `Style > Line pattern` presets `pat1..pat4`; every one starts at offset 0 (`0x3a980`).
pub const DASH_PATTERNS: [&[i32]; 4] = [
    &[2304; 6],
    &[4608; 6],
    &[9216; 6],
    &[9216, 2304, 2304, 2304],
];

/// Portrait (width, height) for A5, A4, A3, A2, A1, A0 (`0x3a834`, `0x3a850`).
pub const PAPER_SIZES: [(i32, i32); 6] = [
    (269_404, 380_976),
    (380_976, 538_809),
    (538_809, 761_952),
    (761_952, 1_077_618),
    (1_077_618, 1_523_904),
    (1_523_904, 2_155_236),
];

/// `Grid > Inch` presets as (spacing, subdivisions) (`0x3aaf8`, `0x3ab48`).
pub const GRID_PRESETS_INCH: [(f64, i32); 4] = [(1.0, 4), (1.0, 16), (1.0, 5), (1.0, 10)];
/// `Grid > cm` presets as (spacing, subdivisions) (`0x3ab20`, `0x3ab5c`).
pub const GRID_PRESETS_CM: [(f64, i32); 2] = [(1.0, 2), (1.0, 10)];

/// Bézier circle constant, to the precision `!Draw` stores (`0x2a258`).
pub const KAPPA: f64 = 0.552_284_75;
