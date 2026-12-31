//! 2D vector rasterizer for `DrawDocument` backed by `kurbo` + `tiny-skia`.

use crate::drawfile::{CapStyle, DrawDocument, DrawObject, JoinStyle, PathObject, WindingRule};
use kurbo::{Affine, PathEl, Point, Rect};
use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, PixmapMut, Stroke, StrokeDash,
    Transform,
};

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
