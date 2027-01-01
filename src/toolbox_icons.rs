//! The pictures of the toolbox, drawn again as shapes so that they are sharp at any scale.
//!
//! Those of `!Draw` are sprites of 32 × 26 pixels, and there are no larger ones. The shapes were
//! measured from them, in their pixels from the top left. See "Toolbox pictures" in
//! `docs/fixes.md`.

use kurbo::{Affine, BezPath, Ellipse, Rect, Shape};
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, Pixmap, Stroke, Transform};

use crate::render::{ViewTransform, kurbo_to_skia_path};

// Colours of the RISC OS desktop, which the sprites use too.
const WHITE: [u8; 3] = [0xff; 3];
const UP: [u8; 3] = [0xdd; 3];
const DOWN: [u8; 3] = [0xbb; 3];
const SHADE: [u8; 3] = [0x77; 3];
const BLACK: [u8; 3] = [0; 3];
const BLUE: [u8; 3] = [0, 0x44, 0x99];
const CYAN: [u8; 3] = [0, 0xbb, 0xff];

/// Width of the edge of a button.
const EDGE: f64 = 2.0;

const LINE: &str = "M4 21 L12 5 L20 21 L28 5";
const CURVE: &str = "M4.6 21.7 C4.6 14 6.8 4.6 10.5 4.6 C13.2 4.6 14.2 8.5 16 13 \
    C17.8 17.5 18.8 21.4 21.5 21.4 C25.2 21.4 27.4 12 27.4 4.3";
const MOVE: &str = "M4 21 L12 5 M20 21 L28 5";
/// The top left of each dot between the two lines of Move.
const DOTS: [(f64, f64); 4] = [(12.0, 6.0), (14.0, 10.0), (16.0, 14.0), (18.0, 18.0)];
const DOT_SIZE: f64 = 2.0;
/// The letters are shapes too, so that they do not depend on the fonts that are installed.
const LETTER_A: &str = "M11.2 5.2 H11.9 L14.2 18.2 H15.4 V19 H10.3 V18.2 H11.6 L11.1 14.5 H7.3 \
    L5.2 18.2 H6.6 V19 H2.3 V18.2 H3.7 Z M7.8 13.5 H11 L10.4 8.7 Z";
const LETTER_Z: &str =
    "M17.7 9.9 H26.3 V12.6 L21.6 18.3 H26.3 V20.9 H17.3 V18.5 L22.2 12.4 H17.7 Z";
/// The middle of the outline.
const ARROW: &str = "M10.5 5.2 L20.8 15.5 H17 L20.7 23.9 V25.5 H18.1 L13.8 16.8 L10.5 20 Z";

/// The width and height of a button at 1×.
pub fn size(name: &str) -> (u32, u32) {
    (32, if name == "select" { 30 } else { 26 })
}

/// Draws the button whose sprites are `tb_` and `ptb_` followed by `name`. `None` if there is no
/// such button, or `scale` is not a size that can be drawn.
pub fn draw(name: &str, pressed: bool, scale: f32) -> Option<Pixmap> {
    let (width, height) = size(name);
    let pixels = |length: u32| (length as f32 * scale).round() as u32;
    let mut icon = Icon {
        pixmap: Pixmap::new(pixels(width), pixels(height))?,
        view: ViewTransform {
            affine: Affine::scale(scale.into()),
            scale,
        },
    };
    icon.button(f64::from(width), f64::from(height), pressed);
    match name {
        "line_o" => icon.line(&svg(LINE), BLUE),
        "line_c" => icon.line(&closed(LINE), BLUE),
        "curv_o" => icon.line(&svg(CURVE), BLUE),
        "curv_c" => icon.line(&closed(CURVE), BLUE),
        "move" => {
            icon.line(&svg(MOVE), BLUE);
            for (x, y) in DOTS {
                icon.fill(&Rect::new(x, y, x + DOT_SIZE, y + DOT_SIZE), CYAN);
            }
        }
        "elli" => icon.line(&Ellipse::new((16.0, 13.0), (10.5, 5.5), 0.0), BLUE),
        "rect" => icon.line(&Rect::new(5.5, 7.5, 26.5, 18.5), BLUE),
        "text" => {
            icon.fill(&svg(LETTER_A), BLACK);
            icon.fill(&svg(LETTER_Z), BLACK);
        }
        "select" => {
            icon.fill(&svg(ARROW), BLUE);
            icon.line(&svg(ARROW), CYAN);
        }
        _ => return None,
    }
    Some(icon.pixmap)
}

fn svg(path: &str) -> BezPath {
    BezPath::from_svg(path).expect("the paths here are valid")
}

fn closed(path: &str) -> BezPath {
    let mut path = svg(path);
    path.close_path();
    path
}

struct Icon {
    pixmap: Pixmap,
    view: ViewTransform,
}

impl Icon {
    /// The button itself, lit from the top left, or from the bottom right if it is pressed.
    fn button(&mut self, width: f64, height: f64, pressed: bool) {
        let (top_left, face, bottom_right) = if pressed {
            (SHADE, DOWN, WHITE)
        } else {
            (WHITE, UP, SHADE)
        };
        self.pixmap.fill(colour(top_left));
        // The edges meet on diagonals at the other two corners.
        let (right, bottom) = (width - EDGE, height - EDGE);
        let mut lower = BezPath::new();
        lower.move_to((width, 0.0));
        lower.line_to((right, EDGE));
        lower.line_to((right, bottom));
        lower.line_to((EDGE, bottom));
        lower.line_to((0.0, height));
        // Beyond the corner, as the size in pixels may have been rounded up.
        lower.line_to((width + 1.0, height + 1.0));
        lower.close_path();
        self.fill(&lower, bottom_right);
        self.fill(&Rect::new(EDGE, EDGE, right, bottom), face);
    }

    fn fill(&mut self, shape: &impl Shape, rgb: [u8; 3]) {
        if let Some(path) = kurbo_to_skia_path(&shape.to_path(0.01), self.view) {
            let (paint, transform) = (paint(rgb), Transform::identity());
            self.pixmap
                .fill_path(&path, &paint, FillRule::Winding, transform, None);
        }
    }

    /// Draws a line 1 pixel wide at 1×.
    fn line(&mut self, shape: &impl Shape, rgb: [u8; 3]) {
        // Corners of 90° and more stay square, and narrow ones do not stick out.
        let stroke = Stroke {
            width: self.view.scale,
            line_cap: LineCap::Round,
            line_join: LineJoin::MiterClip,
            miter_limit: 1.5,
            ..Stroke::default()
        };
        if let Some(path) = kurbo_to_skia_path(&shape.to_path(0.01), self.view) {
            let (paint, transform) = (paint(rgb), Transform::identity());
            self.pixmap
                .stroke_path(&path, &paint, &stroke, transform, None);
        }
    }
}

fn colour([r, g, b]: [u8; 3]) -> Color {
    Color::from_rgba8(r, g, b, 0xff)
}

fn paint(rgb: [u8; 3]) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(colour(rgb));
    paint.anti_alias = true;
    paint
}
