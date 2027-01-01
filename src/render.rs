//! 2D vector rasterizer for `DrawDocument` backed by `kurbo` + `tiny-skia`.

use crate::drawfile::{
    CapStyle, DrawBBox, DrawColor, DrawDocument, DrawObject, JoinStyle, PathObject, TextObject,
    WindingRule, decode_latin1, tagged_contents,
};
use crate::fonts::{DrawingFonts, rough_system_area, system_outlines};
use crate::grid::{Grid, GridKind, SIN_60};
use crate::object_type::{JPEG, SPRITE, TAGGED, TEXT_AREA, TRANSFORMED_SPRITE, TRANSFORMED_TEXT};
use crate::pictures;
use crate::raw::{Jpeg, TransformedSprite, TransformedText};
use crate::sprite::DESKTOP_COLOURS;
use crate::stroke;
use crate::text_area;
use crate::transform::{FontMetrics, TextFlags, affine, field, point};
use kurbo::{Affine, BezPath, PathEl, Point, Rect, Shape, Vec2};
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
///
/// At the top and right of the sheet, `!Draw` puts that line just outside it, where it cannot be
/// seen. Here it is just inside: see `docs/fixes.md`.
pub fn render_paper_limits(
    pixmap: &mut PixmapMut<'_>,
    outer: DrawBBox,
    inner: DrawBBox,
    sheet: DrawBBox,
    view: ViewTransform,
) {
    let pixel = |x: i32, y: i32| view.pixel(f64::from(x), f64::from(y));
    let (outer_left, outer_bottom) = pixel(outer.x0, outer.y0);
    let (outer_right, outer_top) = pixel(outer.x1, outer.y1);
    let (inner_left, inner_bottom) = pixel(inner.x0, inner.y0);
    let (inner_right, inner_top) = pixel(inner.x1, inner.y1);
    let inside_right = i32::from(outer.x1 == sheet.x1);
    let inside_top = i32::from(outer.y1 == sheet.y1);
    let inner_right = inner_right.min(outer_right - inside_right);
    let inner_top = inner_top.max(outer_top + inside_top);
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

/// How far apart dots and crosses must be, in RISC OS pixels. Crosses are 7 pixels wide.
const DOT_ROOM: f64 = 3.0;
const CROSS_ROOM: f64 = 8.0;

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

    /// Whether marks this far apart leave enough of the drawing to see between them.
    fn has_room(&self, spacing: f64, pixels: f64) -> bool {
        spacing >= pixels * self.pixel_size()
    }

    /// Marks that are too close together are left out. `!Draw` fills the window with them: see
    /// `docs/fixes.md`.
    fn rectangular(&mut self, grid: &Grid, seen: Rect) {
        let (major_x, major_y) = (grid.x.spacing, grid.y.spacing);
        let minor_x = major_x / f64::from(grid.x.divisions);
        let minor_y = major_y / f64::from(grid.y.divisions);
        let crosses = self.has_room(major_x.min(major_y), CROSS_ROOM);
        let (dots_x, dots_y) = if self.has_room(minor_x.min(minor_y), DOT_ROOM) {
            (minor_x, minor_y)
        } else {
            (major_x, major_y)
        };
        // The dot in the middle of a cross is there even if there are no others.
        if self.has_room(dots_x.min(dots_y), DOT_ROOM) {
            for row in self.range(seen.y0, seen.y1, dots_y) {
                for column in self.range(seen.x0, seen.x1, dots_x) {
                    self.point(column as f64 * dots_x, row as f64 * dots_y);
                }
            }
        }
        if crosses {
            for row in self.range(seen.y0, seen.y1, major_y) {
                for column in self.range(seen.x0, seen.x1, major_x) {
                    self.cross(column as f64 * major_x, row as f64 * major_y);
                }
            }
        }
    }

    /// Uses the settings for Y, as snapping does. `!Draw` uses those for X: see `docs/fixes.md`.
    fn isometric(&mut self, grid: &Grid, seen: Rect) {
        let (major, divisions) = (grid.y.spacing as i32, grid.y.divisions);
        // `!Draw` has no limit, and takes very long over such a grid: see `docs/fixes.md`.
        if !self.has_room(major.into(), DOT_ROOM) || major < 2 {
            return;
        }
        let crosses = self.has_room(major.into(), CROSS_ROOM);
        let (minor, row_height) = (major / divisions, major / 2);
        let half_minor = row_height / divisions;
        let minor_width = (f64::from(minor) * SIN_60) as i32;
        // Two columns, because every other one is half a step higher.
        let width = (f64::from(major) * SIN_60 * 2.0) as i32;
        let minor_seen = self.has_room(minor.into(), DOT_ROOM);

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
                if crosses {
                    self.cross(x as f64, y as f64);
                } else {
                    self.point(x as f64, y as f64);
                }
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

/// Width of thin lines in exported files: a pixel at 1:1 in `!Draw`. They are always one pixel
/// wide on the screen, which would hardly be seen in a file with many more.
pub(crate) const THIN_LINE: i32 = 512;

/// Somewhere to draw objects. All positions are in Draw units.
pub(crate) trait Surface: Sized {
    /// Whether anything in this area would be seen, so that the rest need not be prepared.
    fn sees(&self, _area: Rect) -> bool {
        true
    }

    /// Draws things that belong together.
    fn group(&mut self, draw: impl FnOnce(&mut Self)) {
        draw(self);
    }

    /// Fills a path, only inside `clip` if there is one.
    fn fill(&mut self, path: &BezPath, rule: WindingRule, colour: DrawColor, clip: Option<Rect>);

    /// Fills a path, then draws its line.
    fn path(&mut self, path: &PathObject);

    /// Draws a picture. `place` is the transform from a square of size 1, with its origin at the
    /// bottom left, to the drawing.
    fn picture(&mut self, picture: &Picture<'_>, place: Affine);
}

/// A picture that can be drawn.
pub(crate) enum Picture<'a> {
    /// Pixels are not smoothed when it is scaled, as in `!Draw`.
    Sprite(&'a Pixmap),
    /// The pixels, and the file that they came from.
    Jpeg(&'a Pixmap, &'a [u8]),
}

pub fn render_objects(
    pixmap: &mut PixmapMut<'_>,
    objects: &[DrawObject],
    fonts: &DrawingFonts,
    view: ViewTransform,
) {
    let mut canvas = Canvas {
        pixmap,
        view,
        thin_line: 1.0,
        clip: None,
    };
    draw_objects(&mut canvas, objects, fonts);
}

/// The fewest rows of pixels that are worth a thread.
const MIN_BAND: usize = 64;
/// More threads than this hardly help, as each goes through all the objects.
const MAX_BANDS: usize = 8;

/// The same for the screen, with a thread for each band of rows.
pub fn render_in_bands(
    pixmap: &mut Pixmap,
    objects: &[DrawObject],
    fonts: &DrawingFonts,
    view: ViewTransform,
) {
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    render_bands(pixmap, objects, fonts, view, threads.min(MAX_BANDS));
}

fn render_bands(
    pixmap: &mut Pixmap,
    objects: &[DrawObject],
    fonts: &DrawingFonts,
    view: ViewTransform,
    most: usize,
) {
    let (width, height) = (pixmap.width(), pixmap.height() as usize);
    let bands = (height / MIN_BAND).clamp(1, most.max(1));
    if objects.is_empty() || bands == 1 {
        render_objects(&mut pixmap.as_mut(), objects, fonts, view);
        return;
    }
    let rows = height.div_ceil(bands);
    let row_bytes = width as usize * tiny_skia::BYTES_PER_PIXEL;
    std::thread::scope(|scope| {
        for (index, band) in pixmap.data_mut().chunks_mut(rows * row_bytes).enumerate() {
            let up = Affine::translate((0.0, -((index * rows) as f64)));
            let view = ViewTransform {
                affine: up * view.affine,
                ..view
            };
            scope.spawn(move || {
                let height = (band.len() / row_bytes) as u32;
                if let Some(mut band) = PixmapMut::from_bytes(band, width, height) {
                    render_objects(&mut band, objects, fonts, view);
                }
            });
        }
    });
}

/// The same for an exported file.
pub(crate) fn render_for_export(
    pixmap: &mut PixmapMut<'_>,
    objects: &[DrawObject],
    fonts: &DrawingFonts,
    view: ViewTransform,
) {
    let mut canvas = Canvas {
        pixmap,
        view,
        thin_line: (THIN_LINE as f32 * view.scale).max(1.0),
        clip: None,
    };
    draw_objects(&mut canvas, objects, fonts);
}

pub(crate) fn draw_objects(
    surface: &mut impl Surface,
    objects: &[DrawObject],
    fonts: &DrawingFonts,
) {
    for obj in objects {
        match obj {
            DrawObject::Path(path) => surface.path(path),
            DrawObject::Group(group) => {
                surface.group(|surface| draw_objects(surface, &group.children, fonts));
            }
            DrawObject::Text(text) => draw_text(surface, text, fonts),
            DrawObject::Raw {
                object_type: TRANSFORMED_TEXT,
                payload,
                ..
            } => {
                if let Some(text) = TransformedText::new(payload) {
                    draw_transformed_text(surface, text, fonts);
                }
            }
            DrawObject::Raw {
                object_type: TEXT_AREA,
                payload,
                ..
            } => draw_text_area(surface, payload),
            DrawObject::Raw {
                object_type: SPRITE,
                bbox: Some(bbox),
                payload,
            } => {
                // The picture fills the box (`0xd3bc`).
                let area = bbox.to_kurbo_rect();
                if surface.sees(area) {
                    let place = Affine::translate(area.origin().to_vec2())
                        * Affine::scale_non_uniform(area.width(), area.height());
                    draw_sprite(surface, &payload[field::SPRITE..], *bbox, |_| place);
                }
            }
            DrawObject::Raw {
                object_type: TRANSFORMED_SPRITE,
                bbox: Some(bbox),
                payload,
            } => {
                if let Some(object) = TransformedSprite::new(payload) {
                    let matrix = affine(object.matrix());
                    let place = |size: Vec2| matrix * Affine::scale_non_uniform(size.x, size.y);
                    draw_sprite(surface, object.sprite(), *bbox, place);
                }
            }
            DrawObject::Raw {
                object_type: JPEG,
                bbox: Some(bbox),
                payload,
            } => {
                if let Some(jpeg) = Jpeg::new(payload) {
                    draw_jpeg(surface, jpeg, *bbox);
                }
            }
            // Only the object in it is drawn, not what follows (`0xde0c`).
            DrawObject::Raw {
                object_type: TAGGED,
                payload,
                ..
            } => draw_objects(surface, tagged_contents(payload).as_slice(), fonts),
            _ => {}
        }
    }
}

/// Draws a sprite. `place` is as for [`Surface::picture`], from the natural size of the sprite.
/// One that cannot be decoded becomes an error.
fn draw_sprite(
    surface: &mut impl Surface,
    sprite: &[u8],
    bbox: DrawBBox,
    place: impl FnOnce(Vec2) -> Affine,
) {
    match pictures::sprite(sprite) {
        Ok(sprite) => surface.picture(&Picture::Sprite(&sprite.pixels), place(sprite.size)),
        Err(error) => draw_error(surface, &error.to_string(), bbox),
    }
}

/// Draws a JPEG. One that cannot be decoded becomes an error, which goes in its box.
fn draw_jpeg(surface: &mut impl Surface, jpeg: Jpeg<'_>, bbox: DrawBBox) {
    let place = jpeg.place();
    let area = place.transform_rect_bbox(Rect::new(0.0, 0.0, 1.0, 1.0));
    if !surface.sees(area) && !surface.sees(bbox.to_kurbo_rect()) {
        return;
    }
    match pictures::jpeg(jpeg.file()) {
        Ok(picture) => surface.picture(&Picture::Jpeg(&picture, jpeg.file()), place),
        Err(error) => draw_error(surface, &error.to_string(), bbox),
    }
}

/// Draws a text area (`0x25a28`). Text can go outside its columns.
fn draw_text_area(surface: &mut impl Surface, payload: &[u8]) {
    for line in text_area::layout(payload) {
        for (shape, colour) in line.shapes {
            fill_letters(surface, &[shape], colour, None);
        }
    }
}

/// Draws a line of text, in the system font if its own is missing (`0xd1cc`).
fn draw_text(surface: &mut impl Surface, text: &TextObject, fonts: &DrawingFonts) {
    let size = (text.font_size_x, text.font_size_y);
    let baseline = point((text.baseline_x, text.baseline_y));
    let at = Affine::translate(baseline.to_vec2());
    let area = fonts
        .rough_area(text.font_id, size, at, &text.text)
        .unwrap_or_else(|| rough_system_area(size, baseline, &text.text));
    if !surface.sees(area) {
        return;
    }
    let letters = match text.font_id {
        0 => None,
        id => fonts.outlines(id, size, at, TextFlags::default(), &text.text),
    }
    .unwrap_or_else(|| system_outlines(size, baseline, &text.text));
    fill_letters(surface, &letters, text.fill, None);
}

/// Draws transformed text (`0xd840`), in the system font if its own is missing. `!Draw` shows the
/// Font Manager's error instead: see `docs/fixes.md`.
fn draw_transformed_text(
    surface: &mut impl Surface,
    object: TransformedText<'_>,
    fonts: &DrawingFonts,
) {
    let (font_id, fill) = (object.font_id(), object.fill());
    if font_id == 0 || fill.is_transparent() {
        return;
    }
    let (size, flags) = (object.size(), object.flags());
    let text = decode_latin1(object.string());
    let at = affine(object.matrix());
    let area = fonts
        .rough_area(font_id, size, at, &text)
        .unwrap_or_else(|| at.transform_rect_bbox(rough_system_area(size, Point::ORIGIN, &text)));
    if !surface.sees(area) {
        return;
    }
    let letters = match fonts.outlines(font_id, size, at, flags, &text) {
        Some(mut letters) => {
            letters.extend(fonts.underline(font_id, size, at, flags, &text));
            letters
        }
        None => system_outlines(size, Point::ORIGIN, &text)
            .into_iter()
            .map(|letter| at * letter)
            .collect(),
    };
    fill_letters(surface, &letters, fill, None);
}

/// Fills an object's box with an error that stopped it being drawn (`0xdefc`).
fn draw_error(surface: &mut impl Surface, error: &str, bbox: DrawBBox) {
    let area = bbox.to_kurbo_rect();
    let [r, g, b] = DESKTOP_COLOURS[1];
    let grey = DrawColor::from_rgb(r, g, b);
    surface.fill(&area.to_path(0.1), WindingRule::NonZero, grey, None);

    let (width, height) = ERROR_TEXT_SIZE;
    let columns = (bbox.x1.saturating_sub(bbox.x0) / width).max(1) as usize;
    let characters: Vec<char> = error.chars().collect();
    let mut baseline = Point::new(
        bbox.x0.into(),
        f64::from(bbox.y1) - f64::from(height * 7 / 8),
    );
    for line in characters.chunks(columns) {
        let line: String = line.iter().collect();
        let letters = system_outlines(ERROR_TEXT_SIZE, baseline, &line);
        fill_letters(surface, &letters, DrawColor::BLACK, Some(area));
        baseline.y -= f64::from(height);
    }
}

/// Fills each letter by itself, so that letters which overlap do not leave holes.
fn fill_letters(
    surface: &mut impl Surface,
    letters: &[BezPath],
    fill: DrawColor,
    clip: Option<Rect>,
) {
    surface.group(|surface| {
        for letter in letters {
            surface.fill(letter, WindingRule::NonZero, fill, clip);
        }
    });
}

/// Draws on pixels.
struct Canvas<'a, 'b> {
    pixmap: &'a mut PixmapMut<'b>,
    view: ViewTransform,
    /// Width of thin lines in pixels.
    thin_line: f32,
    /// The last clip used, as one is shared by many letters.
    clip: Option<(Rect, Mask)>,
}

impl Canvas<'_, '_> {
    fn paint(colour: DrawColor) -> Option<Paint<'static>> {
        let [r, g, b, a] = colour.to_rgba8()?;
        let mut paint = Paint::default();
        paint.set_color_rgba8(r, g, b, a);
        Some(paint)
    }

    fn mask(&self, area: Rect) -> Option<Mask> {
        let area = kurbo_to_skia_path(&area.to_path(0.1), self.view)?;
        let mut mask = Mask::new(self.pixmap.width(), self.pixmap.height())?;
        mask.fill_path(&area, FillRule::Winding, false, Transform::identity());
        Some(mask)
    }
}

/// Pixels outside the canvas where something can still have an effect inside it. The sharpest
/// corner of a line one pixel wide goes 5 pixels further than its path.
const SEEN_MARGIN: f64 = 8.0;

impl Surface for Canvas<'_, '_> {
    fn sees(&self, area: Rect) -> bool {
        let area = self.view.affine.transform_rect_bbox(area);
        let (width, height) = (self.pixmap.width(), self.pixmap.height());
        // If something is not a number, nothing is known about where it is.
        !(area.x1 < -SEEN_MARGIN
            || area.y1 < -SEEN_MARGIN
            || area.x0 > f64::from(width) + SEEN_MARGIN
            || area.y0 > f64::from(height) + SEEN_MARGIN)
    }

    fn fill(&mut self, path: &BezPath, rule: WindingRule, colour: DrawColor, clip: Option<Rect>) {
        let Some(paint) = Self::paint(colour) else {
            return;
        };
        if !self.sees(path.control_box()) {
            return;
        }
        let Some(path) = kurbo_to_skia_path(path, self.view) else {
            return;
        };
        if let Some(area) = clip
            && self.clip.as_ref().is_none_or(|(last, _)| *last != area)
        {
            self.clip = self.mask(area).map(|mask| (area, mask));
        }
        let mask = clip.and(self.clip.as_ref()).map(|(_, mask)| mask);
        let rule = match rule {
            WindingRule::NonZero => FillRule::Winding,
            WindingRule::EvenOdd => FillRule::EvenOdd,
        };
        let identity = Transform::identity();
        self.pixmap.fill_path(&path, &paint, rule, identity, mask);
    }

    fn path(&mut self, obj: &PathObject) {
        self.fill(&obj.path, obj.style.winding, obj.fill, None);
        let Some(paint) = Self::paint(obj.outline) else {
            return;
        };
        let reach = stroke::reach(&obj.style, obj.outline_width.into());
        if !self.sees(obj.path.control_box().inflate(reach, reach)) {
            return;
        }
        let scale = self.view.scale;
        if obj.outline_width > 0 && !stroke::has_simple_caps(&obj.style) {
            let pixel = 1.0 / f64::from(scale);
            let width = f64::from(obj.outline_width).max(pixel);
            let outline = stroke::outline(&obj.path, &obj.style, width, 0.1 * pixel);
            self.fill(&outline, WindingRule::NonZero, obj.outline, None);
            return;
        }

        let Some(path) = kurbo_to_skia_path(&obj.path, self.view) else {
            return;
        };
        let mut stroke = Stroke {
            // Outline width == 0 in RISC OS Draw means "thin" (1 pixel hairline).
            width: if obj.outline_width <= 0 {
                self.thin_line
            } else {
                ((obj.outline_width as f32) * scale).max(1.0)
            },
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
                .map(|&d| ((d as f32) * scale).max(1.0))
                .collect();
            if intervals.len() >= 2 {
                let mut even_intervals = intervals;
                if even_intervals.len() % 2 == 1 {
                    let clone = even_intervals.clone();
                    even_intervals.extend(clone);
                }
                stroke.dash = StrokeDash::new(even_intervals, (dash.offset as f32) * scale);
            }
        }

        self.pixmap
            .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }

    fn picture(&mut self, picture: &Picture<'_>, place: Affine) {
        let (Picture::Sprite(pixels) | Picture::Jpeg(pixels, _)) = picture;
        // Rows go down from the top.
        let (width, height) = (f64::from(pixels.width()), f64::from(pixels.height()));
        let from_pixels = Affine::new([1.0 / width, 0.0, 0.0, -1.0 / height, 0.0, 1.0]);
        let at = (self.view.affine * place * from_pixels).as_coeffs();
        let [a, b, c, d, e, f] = at.map(|value| value as f32);
        let paint = PixmapPaint::default();
        let transform = Transform::from_row(a, b, c, d, e, f);
        self.pixmap
            .draw_pixmap(0, 0, pixels.as_ref(), &paint, transform, None);
    }
}

pub(crate) fn kurbo_to_skia_path(path: &BezPath, view: ViewTransform) -> Option<tiny_skia::Path> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawfile::{PathStyle, Payload};

    const SIZE: u32 = 100;

    /// Whether anything is drawn in a window of 100 pixels, each one Draw unit, from the origin.
    fn is_seen(object: DrawObject) -> bool {
        let affine = Affine::new([1.0, 0.0, 0.0, -1.0, 0.0, f64::from(SIZE)]);
        let view = ViewTransform { affine, scale: 1.0 };
        let mut pixmap = Pixmap::new(SIZE, SIZE).unwrap();
        let fonts = DrawingFonts::default();
        render_objects(&mut pixmap.as_mut(), &[object], &fonts, view);
        pixmap.data().iter().any(|&byte| byte != 0)
    }

    /// Far from everything else, as in a damaged file.
    const WRONG_BOX: DrawBBox = DrawBBox {
        x0: 9000,
        y0: 9000,
        x1: 9001,
        y1: 9001,
    };

    fn line(points: &[(f64, f64)], outline_width: i32, style: PathStyle) -> DrawObject {
        let mut path = BezPath::new();
        path.move_to(points[0]);
        points[1..].iter().for_each(|&point| path.line_to(point));
        DrawObject::Path(PathObject {
            bbox: WRONG_BOX,
            fill: DrawColor::TRANSPARENT,
            outline: DrawColor::BLACK,
            outline_width,
            style,
            path,
        })
    }

    #[test]
    fn lines_that_reach_the_window_from_outside_are_drawn() {
        let style = PathStyle::default;
        assert!(is_seen(line(&[(10.0, 10.0), (20.0, 10.0)], 1, style())));
        assert!(is_seen(line(&[(-40.0, 0.0), (-40.0, 90.0)], 90, style())));
        // The tip of a mitre goes much further than half the width.
        let corner = [(-130.0, 38.0), (-30.0, 50.0), (-130.0, 62.0)];
        assert!(is_seen(line(&corner, 20, style())));
        assert!(!is_seen(line(&corner, 1, style())));
        // So does a long cap.
        let arrow = PathStyle {
            end_cap: CapStyle::Triangle,
            cap_width: 16,
            cap_length: 255,
            ..style()
        };
        assert!(is_seen(line(&[(-200.0, 50.0), (-100.0, 50.0)], 10, arrow)));
    }

    #[test]
    fn bands_look_the_same_as_the_whole_picture() {
        let data = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/");
        for name in [
            "port_saved",
            "text_areas",
            "draw147_caps",
            "draw147_style_3",
        ] {
            let file = std::fs::read(format!("{data}{name}.aff")).unwrap();
            let doc = DrawDocument::parse(&file).unwrap();
            let bounds = doc.drawable_bounds().unwrap();
            let (width, height) = (500, 701);
            let view = ViewTransform::fit_bounds(bounds, width, height, 10.0);
            let fonts = DrawingFonts::new(&doc.objects);
            let [whole, bands] = [1, 7].map(|bands| {
                let mut pixmap = Pixmap::new(width, height).unwrap();
                pixmap.fill(tiny_skia::Color::WHITE);
                render_bands(&mut pixmap, &doc.objects, &fonts, view, bands);
                pixmap
            });
            assert!(whole.data().iter().any(|&byte| byte != u8::MAX), "{name}");
            // `tiny-skia` divides a curve in other places if part of it is outside, which changes the
            // edges of a few shapes a little. A seam would change whole rows.
            let pairs = whole.data().iter().zip(bands.data());
            let changes: Vec<_> = pairs.map(|(a, b)| a.abs_diff(*b)).collect();
            let furthest = changes.iter().max().unwrap();
            assert!(*furthest <= 80, "{name}: {furthest}");
            let changed = changes.iter().filter(|&&change| change > 0).count();
            assert!(changed * 500 < changes.len(), "{name}: {changed}");
        }
    }

    #[test]
    fn text_is_drawn_even_if_its_box_is_wrong() {
        let text = |baseline_x| {
            DrawObject::Text(TextObject {
                bbox: WRONG_BOX,
                fill: DrawColor::BLACK,
                background_hint: DrawColor::WHITE,
                font_id: 0,
                font_size_x: 40,
                font_size_y: 40,
                baseline_x,
                baseline_y: 50,
                text: "HHHHHHHHHH".to_owned(),
            })
        };
        assert!(is_seen(text(10)));
        assert!(is_seen(text(-380)), "only the last letter");
        assert!(!is_seen(text(5000)));
    }

    #[test]
    fn the_error_for_a_jpeg_goes_in_its_box() {
        let bbox = DrawBBox {
            x0: 10,
            y0: 10,
            x1: 90,
            y1: 90,
        };
        // The matrix puts the picture somewhere else.
        let words = [
            10,
            10,
            90,
            90,
            80,
            80,
            90,
            90,
            1 << 16,
            0,
            0,
            1 << 16,
            9000,
            9000,
            0,
        ];
        let payload: Payload = words.into_iter().flat_map(i32::to_le_bytes).collect();
        assert!(is_seen(DrawObject::Raw {
            object_type: JPEG,
            bbox: Some(bbox),
            payload,
        }));
    }
}
