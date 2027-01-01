//! Draws objects as an SVG.

use crate::drawfile::{CapStyle, DrawColor, JoinStyle, PathObject, WindingRule};
use crate::render::{Picture, Surface, THIN_LINE};
use crate::stroke;
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use kurbo::{Affine, BezPath, PathEl, Point, Rect, Shape};
use std::fmt::Write;

/// How far the outline of a line with special caps can be from its real shape.
const TOLERANCE: f64 = 1.0;

/// An SVG with lengths in Draw units, which keeps the coordinates of paths exact.
pub(crate) struct Svg {
    body: String,
    /// The top left of the picture.
    origin: Point,
    size: (f64, f64),
    /// The last clip used, and how many there were.
    clip: Option<Rect>,
    clips: usize,
}

impl Svg {
    /// Makes an empty picture of this part of a drawing.
    pub(crate) fn new(bounds: Rect) -> Self {
        Self {
            body: String::new(),
            origin: Point::new(bounds.x0, bounds.y1),
            size: (bounds.width(), bounds.height()),
            clip: None,
            clips: 0,
        }
    }

    /// The file, with its size in points.
    pub(crate) fn finish(self, units_per_point: f64) -> String {
        let (width, height) = self.size;
        let (across, down) = (width / units_per_point, height / units_per_point);
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <svg xmlns=\"http://www.w3.org/2000/svg\" \
             xmlns:xlink=\"http://www.w3.org/1999/xlink\" \
             width=\"{across}pt\" height=\"{down}pt\" viewBox=\"0 0 {width} {height}\">\n\
             {}</svg>\n",
            self.body
        )
    }

    fn push(&mut self, element: std::fmt::Arguments<'_>) {
        // Writing to a string cannot fail.
        let _ = self.body.write_fmt(element);
        self.body.push('\n');
    }

    /// From the drawing to the picture, where Y goes down.
    fn flip(&self) -> Affine {
        Affine::new([1.0, 0.0, 0.0, -1.0, -self.origin.x, self.origin.y])
    }

    /// The `d` attribute of a path, to a hundredth of a unit.
    fn data(&self, path: &BezPath) -> String {
        let flip = self.flip();
        let at = |point: Point| {
            let point = flip * point;
            let round = |value: f64| (value * 100.0).round() / 100.0;
            Point::new(round(point.x), round(point.y))
        };
        let elements = path.iter().map(|element| match element {
            PathEl::MoveTo(p) => PathEl::MoveTo(at(p)),
            PathEl::LineTo(p) => PathEl::LineTo(at(p)),
            PathEl::QuadTo(c, p) => PathEl::QuadTo(at(c), at(p)),
            PathEl::CurveTo(c1, c2, p) => PathEl::CurveTo(at(c1), at(c2), at(p)),
            PathEl::ClosePath => PathEl::ClosePath,
        });
        BezPath::from_vec(elements.collect()).to_svg()
    }
}

/// A colour attribute's value.
fn paint(colour: DrawColor) -> String {
    match colour.to_rgba8() {
        Some([r, g, b, _]) => format!("#{r:02x}{g:02x}{b:02x}"),
        None => "none".to_owned(),
    }
}

/// Nothing for the rule that SVG uses by default.
fn fill_rule(rule: WindingRule) -> &'static str {
    match rule {
        WindingRule::NonZero => "",
        WindingRule::EvenOdd => " fill-rule=\"evenodd\"",
    }
}

/// The attributes of a path's line.
fn line(path: &PathObject) -> String {
    let style = &path.style;
    let width = if path.outline_width > 0 {
        path.outline_width
    } else {
        THIN_LINE
    };
    let mut line = format!(
        " stroke=\"{}\" stroke-width=\"{width}\"",
        paint(path.outline)
    );
    line.push_str(match style.start_cap {
        CapStyle::Round => " stroke-linecap=\"round\"",
        CapStyle::Square => " stroke-linecap=\"square\"",
        CapStyle::Butt | CapStyle::Triangle => "",
    });
    match style.join {
        JoinStyle::Mitred => {
            let _ = write!(line, " stroke-miterlimit=\"{}\"", stroke::MITRE_LIMIT);
        }
        JoinStyle::Round => line.push_str(" stroke-linejoin=\"round\""),
        JoinStyle::Bevelled => line.push_str(" stroke-linejoin=\"bevel\""),
    }
    if let Some((offset, dashes)) = style.dash.as_ref().and_then(stroke::dashes) {
        let dashes: Vec<_> = dashes.iter().map(f64::to_string).collect();
        let _ = write!(line, " stroke-dasharray=\"{}\"", dashes.join(" "));
        if offset != 0.0 {
            let _ = write!(line, " stroke-dashoffset=\"{offset}\"");
        }
    }
    line
}

impl Surface for Svg {
    fn group(&mut self, draw: impl FnOnce(&mut Self)) {
        self.push(format_args!("<g>"));
        draw(self);
        self.push(format_args!("</g>"));
    }

    fn fill(&mut self, path: &BezPath, rule: WindingRule, colour: DrawColor, clip: Option<Rect>) {
        if colour.is_transparent() || path.is_empty() {
            return;
        }
        if clip.is_some() && clip != self.clip {
            let area = self.data(&clip.unwrap_or_default().to_path(0.1));
            self.clips += 1;
            let id = self.clips;
            self.push(format_args!(
                "<clipPath id=\"clip{id}\"><path d=\"{area}\"/></clipPath>"
            ));
            self.clip = clip;
        }
        let clip = match clip {
            Some(_) => format!(" clip-path=\"url(#clip{})\"", self.clips),
            None => String::new(),
        };
        let (data, fill, rule) = (self.data(path), paint(colour), fill_rule(rule));
        self.push(format_args!(
            "<path fill=\"{fill}\"{rule}{clip} d=\"{data}\"/>"
        ));
    }

    fn path(&mut self, path: &PathObject) {
        let (rule, outline) = (path.style.winding, path.outline);
        if path.outline_width > 0
            && !outline.is_transparent()
            && !stroke::has_simple_caps(&path.style)
        {
            // SVG has the same cap at both ends, and no triangles, so the line becomes a shape.
            self.fill(&path.path, rule, path.fill, None);
            let width = path.outline_width.into();
            let shape = stroke::outline(&path.path, &path.style, width, TOLERANCE);
            self.fill(&shape, WindingRule::NonZero, outline, None);
            return;
        }
        if path.path.is_empty() || (path.fill.is_transparent() && outline.is_transparent()) {
            return;
        }
        let (data, fill, rule) = (self.data(&path.path), paint(path.fill), fill_rule(rule));
        let line = if outline.is_transparent() {
            String::new()
        } else {
            line(path)
        };
        self.push(format_args!(
            "<path fill=\"{fill}\"{rule}{line} d=\"{data}\"/>"
        ));
    }

    fn picture(&mut self, picture: &Picture<'_>, place: Affine) {
        let (pixels, kind, file) = match picture {
            Picture::Sprite(pixels) => match pixels.encode_png() {
                Ok(file) => (pixels, "png", BASE64_STANDARD.encode(file)),
                Err(_) => return,
            },
            Picture::Jpeg(pixels, file) => (pixels, "jpeg", BASE64_STANDARD.encode(file)),
        };
        let (width, height) = (pixels.width(), pixels.height());
        let size = (f64::from(width), f64::from(height));
        // Rows go down from the top.
        let from_pixels = Affine::new([1.0 / size.0, 0.0, 0.0, -1.0 / size.1, 0.0, 1.0]);
        let [a, b, c, d, e, f] = (self.flip() * place * from_pixels).as_coeffs();
        // `!Draw` does not smooth pictures, or turn photographs as their files say.
        self.push(format_args!(
            "<image width=\"{width}\" height=\"{height}\" preserveAspectRatio=\"none\" \
             transform=\"matrix({a} {b} {c} {d} {e} {f})\" image-rendering=\"optimizeSpeed\" \
             style=\"image-rendering:pixelated;image-orientation:none\" \
             xlink:href=\"data:image/{kind};base64,{file}\"/>"
        ));
    }
}
