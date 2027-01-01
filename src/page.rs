//! Draws objects with the operators of a PDF page. A PostScript file can use the same ones, as
//! it can define what they mean.

use crate::drawfile::{
    CapStyle, DRAW_UNITS_PER_POINT, DrawColor, JoinStyle, PathObject, WindingRule,
};
use crate::render::{Picture, Surface, THIN_LINE};
use crate::stroke;
use kurbo::{Affine, BezPath, PathEl, Point, QuadBez, Rect, Shape};
use std::fmt::Write;

/// How far the outline of a line with special caps can be from its real shape.
const TOLERANCE: f64 = 1.0;

/// Puts pictures in a kind of file.
pub(crate) trait Pictures {
    /// Draws a picture on a square of size 1, with its origin at the bottom left.
    fn draw(&mut self, body: &mut String, picture: &Picture<'_>);
}

/// A page being drawn, with lengths in Draw units.
pub(crate) struct Page<P> {
    pub(crate) body: String,
    pub(crate) pictures: P,
}

impl<P: Pictures> Page<P> {
    /// Starts a page with its bottom left at this point of the drawing.
    pub(crate) fn new(origin: Point, pictures: P) -> Self {
        let scale = 1.0 / DRAW_UNITS_PER_POINT;
        let to_page = Affine::scale(scale) * Affine::translate(-origin.to_vec2());
        let mut body = String::new();
        push_matrix(&mut body, to_page);
        Self { body, pictures }
    }

    fn push(&mut self, operators: std::fmt::Arguments<'_>) {
        // Writing to a string cannot fail.
        let _ = self.body.write_fmt(operators);
        self.body.push('\n');
    }

    /// Adds the points of a path, to a hundredth of a unit.
    fn trace(&mut self, path: &BezPath) {
        let round = |value: f64| (value * 100.0).round() / 100.0;
        let mut last = Point::ORIGIN;
        for element in path.iter() {
            let (points, operator) = match element {
                PathEl::MoveTo(p) => (vec![p], 'm'),
                PathEl::LineTo(p) => (vec![p], 'l'),
                PathEl::QuadTo(c, p) => {
                    let cubic = QuadBez::new(last, c, p).raise();
                    (vec![cubic.p1, cubic.p2, p], 'c')
                }
                PathEl::CurveTo(c1, c2, p) => (vec![c1, c2, p], 'c'),
                PathEl::ClosePath => (Vec::new(), 'h'),
            };
            for &point in &points {
                let _ = write!(self.body, "{} {} ", round(point.x), round(point.y));
                last = point;
            }
            self.body.push(operator);
            self.body.push('\n');
        }
    }

    /// Chooses the colour, width, ends, joins and dashes of lines.
    fn line(&mut self, path: &PathObject) {
        let style = &path.style;
        let width = if path.outline_width > 0 {
            path.outline_width
        } else {
            THIN_LINE
        };
        let cap = match style.start_cap {
            CapStyle::Butt | CapStyle::Triangle => 0,
            CapStyle::Round => 1,
            CapStyle::Square => 2,
        };
        let join = match style.join {
            JoinStyle::Mitred => 0,
            JoinStyle::Round => 1,
            JoinStyle::Bevelled => 2,
        };
        let (offset, dashes) = style
            .dash
            .as_ref()
            .and_then(stroke::dashes)
            .unwrap_or_default();
        let dashes: Vec<_> = dashes.iter().map(f64::to_string).collect();
        self.push(format_args!(
            "{} RG {width} w {cap} J {join} j {} M [{}] {offset} d",
            components(path.outline),
            stroke::MITRE_LIMIT,
            dashes.join(" ")
        ));
    }
}

fn push_matrix(body: &mut String, matrix: Affine) {
    for value in matrix.as_coeffs() {
        let _ = write!(body, "{value} ");
    }
    body.push_str("cm\n");
}

/// Red, green and blue, from 0 to 1. Only for colours that are not transparent.
fn components(colour: DrawColor) -> String {
    let [r, g, b, _] = colour.to_rgba8().unwrap_or_default();
    let [r, g, b] = [r, g, b].map(|value| (f64::from(value) / 255.0 * 1e4).round() / 1e4);
    format!("{r} {g} {b}")
}

/// The end of the name of an operator that fills.
fn star(rule: WindingRule) -> &'static str {
    match rule {
        WindingRule::NonZero => "",
        WindingRule::EvenOdd => "*",
    }
}

impl<P: Pictures> Surface for Page<P> {
    fn fill(&mut self, path: &BezPath, rule: WindingRule, colour: DrawColor, clip: Option<Rect>) {
        if colour.is_transparent() || path.is_empty() {
            return;
        }
        if let Some(clip) = clip {
            self.push(format_args!("q"));
            self.trace(&clip.to_path(0.1));
            self.push(format_args!("W n"));
        }
        self.push(format_args!("{} rg", components(colour)));
        self.trace(path);
        self.push(format_args!("f{}", star(rule)));
        if clip.is_some() {
            self.push(format_args!("Q"));
        }
    }

    fn path(&mut self, path: &PathObject) {
        let (rule, outline) = (path.style.winding, path.outline);
        if outline.is_transparent() {
            self.fill(&path.path, rule, path.fill, None);
            return;
        }
        if path.outline_width > 0 && !stroke::has_simple_caps(&path.style) {
            // Both ends must have the same cap, and there are no triangles, so the line becomes
            // a shape.
            self.fill(&path.path, rule, path.fill, None);
            let width = path.outline_width.into();
            let shape = stroke::outline(&path.path, &path.style, width, TOLERANCE);
            self.fill(&shape, WindingRule::NonZero, outline, None);
            return;
        }
        if path.path.is_empty() {
            return;
        }
        self.line(path);
        if path.fill.is_transparent() {
            self.trace(&path.path);
            self.push(format_args!("S"));
        } else {
            self.push(format_args!("{} rg", components(path.fill)));
            self.trace(&path.path);
            self.push(format_args!("B{}", star(rule)));
        }
    }

    fn picture(&mut self, picture: &Picture<'_>, place: Affine) {
        self.push(format_args!("q"));
        push_matrix(&mut self.body, place);
        self.pictures.draw(&mut self.body, picture);
        self.push(format_args!("Q"));
    }
}
