//! 2D vector rasterizer for `DrawDocument` backed by `kurbo` + `tiny-skia`.

use crate::drawfile::{
    CapStyle, DrawBBox, DrawColor, DrawDocument, DrawObject, JoinStyle, PathObject, TAGGED,
    TextObject, WindingRule, decode_latin1, read_u32, tagged_contents,
};
use crate::fonts::{DrawingFonts, system_outlines};
use crate::grid::{Grid, GridKind, SIN_60};
use crate::jpeg;
use crate::sprite::{DESKTOP_COLOURS, Sprite};
use crate::stroke;
use crate::text_area;
use crate::transform::{
    FontMetrics, JPEG, SPRITE, TEXT_AREA, TRANSFORMED_SPRITE, TRANSFORMED_TEXT, TextFlags, affine,
    field, natural_size, point, read_coord, read_matrix, text_matrix, text_string,
};
use kurbo::{Affine, BezPath, PathEl, Point, Rect, Shape};
use tiny_skia::{
    FillRule, LineCap, LineJoin, Mask, Paint, PathBuilder, Pixmap, PixmapMut, PixmapPaint, Stroke,
    StrokeDash, Transform,
};

/// Colour of the `papermargin` icon in `!Draw`'s `paper` window template.
const PAPER_MARGIN: [u8; 3] = [0xdd, 0xdd, 0xdd];

/// Size of the characters in an error shown in a drawing, in Draw units (`0xdefc`).
const ERROR_TEXT_SIZE: (i32, i32) = (4096, 8192);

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

    /// The pixel that holds a point. The allowance is for rounding in the transform.
    fn pixel(&self, x: f64, y: f64) -> (i32, i32) {
        let point = self.map_point(Point::new(x, y));
        (
            (point.x + 1e-6).floor() as i32,
            (point.y - 1e-6).ceil() as i32 - 1,
        )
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
    let fonts = DrawingFonts::new(&doc.objects);
    render_objects(&mut pixmap.as_mut(), &doc.objects, &fonts, view);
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
    let pixel = |x: i32, y: i32| view.pixel(f64::from(x), f64::from(y));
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

/// Draws the grid, which goes above the objects (`0x175d4`).
///
/// There is a cross at each major point and a dot at each minor one. `dot` is the size of a
/// RISC OS pixel in pixels, and `sheet` is the part of the drawing that can be seen.
pub fn render_grid(
    pixmap: &mut PixmapMut<'_>,
    grid: &Grid,
    colour: [u8; 3],
    sheet: DrawBBox,
    dot: u32,
    view: ViewTransform,
) {
    let (width, height) = (pixmap.width() as i32, pixmap.height() as i32);
    let seen = view
        .affine
        .inverse()
        .transform_rect_bbox(Rect::new(0.0, 0.0, width.into(), height.into()))
        .intersect(sheet_rect(sheet));
    if seen.is_zero_area() {
        return;
    }
    let mut marks = Marks {
        on: vec![false; (width * height) as usize],
        size: (width, height),
        dot: dot.max(1) as i32,
        view,
    };
    match grid.kind {
        GridKind::Rectangular => marks.rectangular(grid, seen),
        GridKind::Isometric => marks.isometric(grid, seen),
    }
    let [r, g, b] = colour;
    let colour = tiny_skia::ColorU8::from_rgba(r, g, b, 255).premultiply();
    for (pixel, on) in pixmap.pixels_mut().iter_mut().zip(marks.on) {
        if on {
            *pixel = colour;
        }
    }
}

fn sheet_rect(sheet: DrawBBox) -> Rect {
    Rect::new(
        sheet.x0.into(),
        sheet.y0.into(),
        sheet.x1.into(),
        sheet.y1.into(),
    )
}

/// Pixels of the grid. `!Draw` plots with exclusive or, so a pixel plotted twice is clear.
struct Marks {
    on: Vec<bool>,
    size: (i32, i32),
    dot: i32,
    view: ViewTransform,
}

impl Marks {
    /// Size of a RISC OS pixel in Draw units.
    fn pixel_size(&self) -> f64 {
        f64::from(self.dot) / f64::from(self.view.scale)
    }

    fn plot(&mut self, (x, y): (i32, i32)) {
        for y in y.max(0)..(y + self.dot).min(self.size.1) {
            for x in x.max(0)..(x + self.dot).min(self.size.0) {
                let on = &mut self.on[(y * self.size.0 + x) as usize];
                *on = !*on;
            }
        }
    }

    fn point(&mut self, x: f64, y: f64) {
        self.plot(self.view.pixel(x, y));
    }

    /// 7 pixels wide and 5 high.
    fn cross(&mut self, x: f64, y: f64) {
        let (x, y) = self.view.pixel(x, y);
        for along in -3..=3 {
            self.plot((x + along * self.dot, y));
        }
        for up in [-2, -1, 1, 2] {
            self.plot((x, y + up * self.dot));
        }
    }

    /// Grid numbers of the points on one axis, with room for crosses that are partly seen.
    fn range(&self, from: f64, to: f64, step: f64) -> std::ops::RangeInclusive<i64> {
        let margin = 8.0 * self.pixel_size();
        ((from - margin) / step).floor() as i64..=((to + margin) / step).ceil() as i64
    }

    fn rectangular(&mut self, grid: &Grid, seen: Rect) {
        let pixel = self.pixel_size();
        let (major_x, major_y) = (grid.x.spacing, grid.y.spacing);
        // Points closer than a pixel fill the window.
        let minor_x = (major_x / f64::from(grid.x.divisions)).max(pixel);
        let minor_y = (major_y / f64::from(grid.y.divisions)).max(pixel);
        for row in self.range(seen.y0, seen.y1, minor_y) {
            for column in self.range(seen.x0, seen.x1, minor_x) {
                self.point(column as f64 * minor_x, row as f64 * minor_y);
            }
        }
        if major_x < pixel || major_y < pixel {
            return;
        }
        for row in self.range(seen.y0, seen.y1, major_y) {
            for column in self.range(seen.x0, seen.x1, major_x) {
                self.cross(column as f64 * major_x, row as f64 * major_y);
            }
        }
    }

    /// Uses the settings for X, although snapping uses those for Y: see `docs/quirks.md`.
    fn isometric(&mut self, grid: &Grid, seen: Rect) {
        let (major, divisions) = (grid.x.spacing as i32, grid.x.divisions);
        // `!Draw` has no limit, and takes very long over such a grid: see `docs/fixes.md`.
        if f64::from(major) < self.pixel_size() || major < 2 {
            return;
        }
        let (minor, row_height) = (major / divisions, major / 2);
        let half_minor = row_height / divisions;
        let minor_width = (f64::from(minor) * SIN_60) as i32;
        // Two columns, because every other one is half a step higher.
        let width = (f64::from(major) * SIN_60 * 2.0) as i32;
        let minor_seen = f64::from(minor) * 64.0 >= self.pixel_size();

        // Lines go up from each cross, so start one step lower.
        let rows = self.range(seen.y0 - f64::from(major), seen.y1, row_height.into());
        for row in rows {
            let y = row * i64::from(row_height);
            let offset = if row & 1 == 0 { 0 } else { width / 2 };
            for column in self.range(
                seen.x0 - f64::from(width),
                seen.x1 + f64::from(width),
                width.into(),
            ) {
                let x = column * i64::from(width) + i64::from(offset);
                self.cross(x as f64, y as f64);
                if !minor_seen {
                    continue;
                }
                for step in 1..i64::from(divisions) {
                    let up = (y + step * i64::from(half_minor)) as f64;
                    let across = step * i64::from(minor_width);
                    self.point(x as f64, (y + step * i64::from(minor)) as f64);
                    self.point((x + across) as f64, up);
                    self.point((x - across) as f64, up);
                }
            }
        }
    }
}

pub fn render_objects(
    pixmap: &mut PixmapMut<'_>,
    objects: &[DrawObject],
    fonts: &DrawingFonts,
    view: ViewTransform,
) {
    for obj in objects {
        match obj {
            DrawObject::Path(path_obj) => render_path_object(pixmap, path_obj, view),
            DrawObject::Group(group) => render_objects(pixmap, &group.children, fonts, view),
            DrawObject::Text(text) => render_text(pixmap, text, fonts, view),
            DrawObject::Raw {
                object_type: TRANSFORMED_TEXT,
                bbox: Some(bbox),
                payload,
            } if payload.len() >= field::TEXT_STRING => {
                render_transformed_text(pixmap, payload, *bbox, fonts, view);
            }
            DrawObject::Raw {
                object_type: TEXT_AREA,
                payload,
                ..
            } => render_text_area(pixmap, payload, view),
            DrawObject::Raw {
                object_type: SPRITE,
                bbox: Some(bbox),
                payload,
            } => {
                // The picture fills the box (`0xd3bc`).
                let area = bbox.to_kurbo_rect();
                let place = |_: &Sprite| {
                    Affine::translate(area.origin().to_vec2())
                        * Affine::scale_non_uniform(area.width(), area.height())
                };
                render_sprite(pixmap, &payload[field::SPRITE..], *bbox, place, view);
            }
            DrawObject::Raw {
                object_type: TRANSFORMED_SPRITE,
                bbox: Some(bbox),
                payload,
            } if payload.len() >= field::TRANSFORMED_SPRITE => {
                // The matrix is for the picture at its natural size (`0xd634`).
                let matrix = affine(read_matrix(payload, field::MATRIX));
                let place = |sprite: &Sprite| {
                    let size = natural_size(sprite);
                    matrix * Affine::scale_non_uniform(size.x, size.y)
                };
                let sprite = &payload[field::TRANSFORMED_SPRITE..];
                render_sprite(pixmap, sprite, *bbox, place, view);
            }
            DrawObject::Raw {
                object_type: JPEG,
                bbox: Some(bbox),
                payload,
            } if payload.len() >= field::JPEG_DATA => render_jpeg(pixmap, payload, *bbox, view),
            // Only the object in it is drawn, not what follows (`0xde0c`).
            DrawObject::Raw {
                object_type: TAGGED,
                payload,
                ..
            } => render_objects(pixmap, tagged_contents(payload).as_slice(), fonts, view),
            _ => {}
        }
    }
}

/// Draws a sprite. `place` gives the transform from a square of size 1, with its origin at the
/// bottom left, to the drawing.
///
/// Pixels are not smoothed when the sprite is scaled, as in `!Draw`. One that cannot be
/// decoded becomes an error.
fn render_sprite(
    pixmap: &mut PixmapMut<'_>,
    sprite: &[u8],
    bbox: DrawBBox,
    place: impl FnOnce(&Sprite) -> Affine,
    view: ViewTransform,
) {
    let sprite = match Sprite::parse(sprite) {
        Ok(sprite) => sprite,
        Err(error) => return render_error(pixmap, &error.to_string(), bbox, view),
    };
    let Some(mut picture) = Pixmap::new(sprite.width as u32, sprite.height as u32) else {
        return;
    };
    let colours = sprite.to_rgba8();
    for (pixel, colour) in picture.pixels_mut().iter_mut().zip(colours.chunks_exact(4)) {
        let [r, g, b, a] = [0, 1, 2, 3].map(|channel| colour[channel]);
        *pixel = tiny_skia::ColorU8::from_rgba(r, g, b, a).premultiply();
    }
    draw_picture(pixmap, &picture, place(&sprite), view);
}

/// Draws a JPEG. `payload` is the object without its type and
/// size. One that cannot be decoded becomes an error.
fn render_jpeg(pixmap: &mut PixmapMut<'_>, payload: &[u8], bbox: DrawBBox, view: ViewTransform) {
    let length = read_u32(payload, field::JPEG_DATA - 4) as usize;
    let data = &payload[field::JPEG_DATA..];
    let picture = match jpeg::decode(data.get(..length).unwrap_or(data)) {
        Ok(picture) => picture,
        Err(error) => return render_error(pixmap, &error, bbox, view),
    };
    // The matrix is for the picture at the size in the object.
    let (width, height) = read_coord(payload, field::JPEG_SIZE);
    let matrix = affine(read_matrix(payload, field::JPEG_MATRIX));
    let place = matrix * Affine::scale_non_uniform(width.into(), height.into());
    draw_picture(pixmap, &picture, place, view);
}

/// Draws a picture. `place` is as for [`render_sprite`].
fn draw_picture(pixmap: &mut PixmapMut<'_>, picture: &Pixmap, place: Affine, view: ViewTransform) {
    // Rows go down from the top.
    let (width, height) = (f64::from(picture.width()), f64::from(picture.height()));
    let from_pixels = Affine::new([1.0 / width, 0.0, 0.0, -1.0 / height, 0.0, 1.0]);
    let at = (view.affine * place * from_pixels).as_coeffs();
    let [a, b, c, d, e, f] = at.map(|value| value as f32);
    let paint = PixmapPaint::default();
    let transform = Transform::from_row(a, b, c, d, e, f);
    pixmap.draw_pixmap(0, 0, picture.as_ref(), &paint, transform, None);
}

/// Draws a text area (`0x25a28`). Text can go outside its columns.
fn render_text_area(pixmap: &mut PixmapMut<'_>, payload: &[u8], view: ViewTransform) {
    for line in text_area::layout(payload) {
        for (shape, colour) in line.shapes {
            fill_letters(pixmap, &[shape], colour, None, view);
        }
    }
}

/// Draws a line of text, in the system font if its own is missing (`0xd1cc`).
fn render_text(
    pixmap: &mut PixmapMut<'_>,
    text: &TextObject,
    fonts: &DrawingFonts,
    view: ViewTransform,
) {
    let size = (text.font_size_x, text.font_size_y);
    let baseline = point((text.baseline_x, text.baseline_y));
    let at = Affine::translate(baseline.to_vec2());
    let letters = match text.font_id {
        0 => None,
        id => fonts.outlines(id, size, at, TextFlags::default(), &text.text),
    }
    .unwrap_or_else(|| system_outlines(size, baseline, &text.text));
    fill_letters(pixmap, &letters, text.fill, None, view);
}

/// Draws transformed text (`0xd840`). If its font is missing, `!Draw` shows the Font Manager's
/// error instead.
fn render_transformed_text(
    pixmap: &mut PixmapMut<'_>,
    payload: &[u8],
    bbox: DrawBBox,
    fonts: &DrawingFonts,
    view: ViewTransform,
) {
    let font_id = payload[field::TEXT_FONT];
    let fill = DrawColor(read_u32(payload, field::TEXT_FILL));
    if font_id == 0 || fill.is_transparent() {
        return;
    }
    let size = read_coord(payload, field::TEXT_SIZE);
    let text = decode_latin1(text_string(payload));
    let at = affine(text_matrix(payload));
    let flags = TextFlags::of(payload);
    match fonts.outlines(font_id, size, at, flags, &text) {
        Some(mut letters) => {
            letters.extend(fonts.underline(font_id, size, at, flags, &text));
            fill_letters(pixmap, &letters, fill, None, view);
        }
        None => {
            let name = fonts.name(font_id).unwrap_or_default();
            render_error(pixmap, &format!("{name} font not found"), bbox, view);
        }
    }
}

/// Fills an object's box with an error that stopped it being drawn (`0xdefc`).
fn render_error(pixmap: &mut PixmapMut<'_>, error: &str, bbox: DrawBBox, view: ViewTransform) {
    let Some(area) = kurbo_to_skia_path(&bbox.to_kurbo_rect().to_path(0.1), view) else {
        return;
    };
    let mut paint = Paint::default();
    let [r, g, b] = DESKTOP_COLOURS[1];
    paint.set_color_rgba8(r, g, b, 255);
    pixmap.fill_path(
        &area,
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );

    let Some(mut clip) = Mask::new(pixmap.width(), pixmap.height()) else {
        return;
    };
    clip.fill_path(&area, FillRule::Winding, false, Transform::identity());
    let (width, height) = ERROR_TEXT_SIZE;
    let columns = ((bbox.x1 - bbox.x0) / width).max(1) as usize;
    let characters: Vec<char> = error.chars().collect();
    let mut baseline = Point::new(bbox.x0.into(), f64::from(bbox.y1 - height * 7 / 8));
    for line in characters.chunks(columns) {
        let line: String = line.iter().collect();
        let letters = system_outlines(ERROR_TEXT_SIZE, baseline, &line);
        fill_letters(pixmap, &letters, DrawColor::BLACK, Some(&clip), view);
        baseline.y -= f64::from(height);
    }
}

/// Fills each letter by itself, so that letters which overlap do not leave holes.
fn fill_letters(
    pixmap: &mut PixmapMut<'_>,
    letters: &[BezPath],
    fill: DrawColor,
    clip: Option<&Mask>,
    view: ViewTransform,
) {
    let Some([r, g, b, a]) = fill.to_rgba8() else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color_rgba8(r, g, b, a);
    for letter in letters {
        if let Some(path) = kurbo_to_skia_path(letter, view) {
            pixmap.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                clip,
            );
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

        // `tiny-skia` has the same cap at both ends, and no triangles.
        let (start, end) = (obj.style.start_cap, obj.style.end_cap);
        if obj.outline_width > 0 && (start != end || start == CapStyle::Triangle) {
            let pixel = 1.0 / f64::from(view.scale);
            let width = f64::from(obj.outline_width).max(pixel);
            let outline = stroke::outline(&obj.path, &obj.style, width, 0.1 * pixel);
            if let Some(path) = kurbo_to_skia_path(&outline, view) {
                let rule = FillRule::Winding;
                pixmap.fill_path(&path, &paint, rule, Transform::identity(), None);
            }
            return;
        }

        let mut stroke = Stroke {
            width: width_px,
            miter_limit: stroke::MITRE_LIMIT as f32,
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
