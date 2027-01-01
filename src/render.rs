//! 2D vector rasterizer for `DrawDocument` backed by `kurbo` + `tiny-skia`.

use crate::drawfile::{
    CapStyle, DrawBBox, DrawDocument, DrawObject, JoinStyle, PathObject, WindingRule,
};
use kurbo::{Affine, PathEl, Point, Rect};
use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, PixmapMut, Stroke, StrokeDash,
    Transform,
};

/// Colour of the `papermargin` icon in `!Draw`'s `paper` window template.
const PAPER_MARGIN: [u8; 3] = [0xdd, 0xdd, 0xdd];

/// Viewport transform mapping RISC OS Draw units (Y-up) into pixel space (Y-down).
#[derive(Debug, Clone, Copy)]
pub struct ViewTransform {
    /// Affine transform from Draw units -> screen pixels.
    pub affine: Affine,
    /// Scale factor (pixels per Draw unit), used for stroke widths and dash lengths.
    pub scale: f32,
}

impl ViewTransform {
    /// Fits `bounds` (in Draw units) inside `(width, height)` pixels with `margin_px` padding.
    pub fn fit_bounds(bounds: Rect, width: u32, height: u32, margin_px: f64) -> Self {
        let avail_w = ((width as f64) - 2.0 * margin_px).max(1.0);
        let avail_h = ((height as f64) - 2.0 * margin_px).max(1.0);
        let bw = bounds.width().abs().max(1.0);
        let bh = bounds.height().abs().max(1.0);
        let scale = (avail_w / bw).min(avail_h / bh);

        let cx = 0.5 * (bounds.x0 + bounds.x1);
        let cy = 0.5 * (bounds.y0 + bounds.y1);
        let px_cx = 0.5 * (width as f64);
        let px_cy = 0.5 * (height as f64);

        // RISC OS Draw Y increases upwards; screen Y increases downwards.
        let affine = Affine::translate((px_cx, px_cy))
            * Affine::scale_non_uniform(scale, -scale)
            * Affine::translate((-cx, -cy));

        Self {
            affine,
            scale: scale as f32,
        }
    }

    pub fn map_point(&self, pt: Point) -> Point {
        self.affine * pt
    }
}

/// Renders a `DrawDocument` to an RGBA `tiny_skia::Pixmap`.
pub fn render_document_to_pixmap(
    doc: &DrawDocument,
    width: u32,
    height: u32,
    background: [u8; 4],
    view: ViewTransform,
) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(width, height)?;
    pixmap.fill(tiny_skia::Color::from_rgba8(
        background[0],
        background[1],
        background[2],
        background[3],
    ));
    render_objects(&mut pixmap.as_mut(), &doc.objects, view);
    Some(pixmap)
}

/// Draws the paper limits, which go below the objects (`0xe600`).
///
/// There is a strip along each edge, from the outer limits to the inner ones. Both ends
/// are included, so a printer without margins still gives a line one pixel wide.
pub fn render_paper_limits(
    pixmap: &mut PixmapMut<'_>,
    outer: DrawBBox,
    inner: DrawBBox,
    view: ViewTransform,
) {
    // The pixel that holds each corner. The allowance is for rounding in the transform.
    let pixel = |x: i32, y: i32| {
        let point = view.map_point(Point::new(f64::from(x), f64::from(y)));
        (
            (point.x + 1e-6).floor() as i32,
            (point.y - 1e-6).ceil() as i32 - 1,
        )
    };
    let (outer_left, outer_bottom) = pixel(outer.x0, outer.y0);
    let (outer_right, outer_top) = pixel(outer.x1, outer.y1);
    let (inner_left, inner_bottom) = pixel(inner.x0, inner.y0);
    let (inner_right, inner_top) = pixel(inner.x1, inner.y1);

    let (width, height) = (pixmap.width() as i32, pixmap.height() as i32);
    let mut paint = Paint {
        anti_alias: false,
        ..Paint::default()
    };
    let [r, g, b] = PAPER_MARGIN;
    paint.set_color_rgba8(r, g, b, 255);
    let mut strip = |x0: i32, y0: i32, x1: i32, y1: i32| {
        let (left, right) = (x0.min(x1).max(0), x0.max(x1).min(width - 1));
        let (top, bottom) = (y0.min(y1).max(0), y0.max(y1).min(height - 1));
        if left <= right && top <= bottom {
            let edges = [left, top, right + 1, bottom + 1].map(|edge| edge as f32);
            if let Some(rect) = tiny_skia::Rect::from_ltrb(edges[0], edges[1], edges[2], edges[3]) {
                pixmap.fill_rect(rect, &paint, Transform::identity(), None);
            }
        }
    };
    // `!Draw` stops each strip a pixel short of the next, which looks the same.
    strip(outer_left, outer_bottom, outer_right, inner_bottom);
    strip(inner_right, outer_bottom, outer_right, outer_top);
    strip(outer_left, outer_top, outer_right, inner_top);
    strip(outer_left, outer_bottom, inner_left, outer_top);
}

pub fn render_objects(pixmap: &mut PixmapMut<'_>, objects: &[DrawObject], view: ViewTransform) {
    for obj in objects {
        match obj {
            DrawObject::Path(path_obj) => render_path_object(pixmap, path_obj, view),
            DrawObject::Group(group) => render_objects(pixmap, &group.children, view),
            // Text (cosmic-text) & Sprite (,ff9) rendering expand in Stage 2
            _ => {}
        }
    }
}

fn render_path_object(pixmap: &mut PixmapMut<'_>, obj: &PathObject, view: ViewTransform) {
    let Some(skia_path) = kurbo_to_skia_path(&obj.path, view) else {
        return;
    };

    if let Some([r, g, b, a]) = obj.fill.to_rgba8() {
        let mut paint = Paint::default();
        paint.set_color_rgba8(r, g, b, a);
        paint.anti_alias = true;
        let fill_rule = match obj.style.winding {
            WindingRule::NonZero => FillRule::Winding,
            WindingRule::EvenOdd => FillRule::EvenOdd,
        };
        pixmap.fill_path(&skia_path, &paint, fill_rule, Transform::identity(), None);
    }

    if let Some([r, g, b, a]) = obj.outline.to_rgba8() {
        let mut paint = Paint::default();
        paint.set_color_rgba8(r, g, b, a);
        paint.anti_alias = true;

        // Outline width == 0 in RISC OS Draw means "thin" (1 pixel hairline).
        let width_px = if obj.outline_width <= 0 {
            1.0
        } else {
            ((obj.outline_width as f32) * view.scale).max(1.0)
        };

        let mut stroke = Stroke {
            width: width_px,
            line_cap: match obj.style.start_cap {
                CapStyle::Round => LineCap::Round,
                CapStyle::Square => LineCap::Square,
                CapStyle::Butt | CapStyle::Triangle => LineCap::Butt,
            },
            line_join: match obj.style.join {
                JoinStyle::Mitred => LineJoin::Miter,
                JoinStyle::Round => LineJoin::Round,
                JoinStyle::Bevelled => LineJoin::Bevel,
            },
            ..Stroke::default()
        };

        if let Some(dash) = &obj.style.dash {
            let intervals: Vec<f32> = dash
                .elements
                .iter()
                .map(|&d| ((d as f32) * view.scale).max(1.0))
                .collect();
            if intervals.len() >= 2 {
                let mut even_intervals = intervals;
                if even_intervals.len() % 2 == 1 {
                    let clone = even_intervals.clone();
                    even_intervals.extend(clone);
                }
                stroke.dash = StrokeDash::new(even_intervals, (dash.offset as f32) * view.scale);
            }
        }

        pixmap.stroke_path(&skia_path, &paint, &stroke, Transform::identity(), None);
    }
}

fn kurbo_to_skia_path(path: &kurbo::BezPath, view: ViewTransform) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                let p = view.map_point(p);
                pb.move_to(p.x as f32, p.y as f32);
            }
            PathEl::LineTo(p) => {
                let p = view.map_point(p);
                pb.line_to(p.x as f32, p.y as f32);
            }
            PathEl::CurveTo(c1, c2, p) => {
                let c1 = view.map_point(c1);
                let c2 = view.map_point(c2);
                let p = view.map_point(p);
                pb.cubic_to(
                    c1.x as f32,
                    c1.y as f32,
                    c2.x as f32,
                    c2.y as f32,
                    p.x as f32,
                    p.y as f32,
                );
            }
            PathEl::QuadTo(c, p) => {
                let c = view.map_point(c);
                let p = view.map_point(p);
                pb.quad_to(c.x as f32, c.y as f32, p.x as f32, p.y as f32);
            }
            PathEl::ClosePath => pb.close(),
        }
    }
    pb.finish()
}
