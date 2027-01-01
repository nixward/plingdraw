//! The shape of a path's line, with the caps that the Draw module gives it.

use crate::drawfile::{CapStyle, DashPattern, JoinStyle, PathStyle};
use kurbo::{BezPath, Cap, CubicBez, Join, PathEl, PathSeg, Point, Stroke, StrokeOpts, Vec2};

/// The limit that `!Draw` always uses for mitred joins (`0xcf34`).
pub(crate) const MITRE_LIMIT: f64 = 10.0;
/// A line with more dashes than this is treated as solid, as only a damaged file has one.
const MAX_DASHES: f64 = 100_000.0;

/// Whether both ends have the same cap, and it is not a triangle. Other libraries can only draw
/// those, so the rest need [`outline`].
pub(crate) fn has_simple_caps(style: &PathStyle) -> bool {
    style.start_cap == style.end_cap && style.start_cap != CapStyle::Triangle
}

/// The area covered by a path's line, to be filled with the non-zero rule.
///
/// Empty if the width is 0, or if the path has no length.
pub(crate) fn outline(path: &BezPath, style: &PathStyle, width: f64, tolerance: f64) -> BezPath {
    if width <= 0.0 {
        return BezPath::new();
    }
    let dashed;
    let path = match style.dash.as_ref().and_then(dashes) {
        Some((offset, dashes)) if dash_count(path, &dashes) <= MAX_DASHES => {
            dashed = kurbo::dash(path.iter(), offset, &dashes).collect();
            &dashed
        }
        _ => path,
    };
    // `kurbo` has no triangle caps, so those are added below.
    let cap = |cap| match cap {
        CapStyle::Butt | CapStyle::Triangle => Cap::Butt,
        CapStyle::Round => Cap::Round,
        CapStyle::Square => Cap::Square,
    };
    let join = match style.join {
        JoinStyle::Mitred => Join::Miter,
        JoinStyle::Round => Join::Round,
        JoinStyle::Bevelled => Join::Bevel,
    };
    let stroke = Stroke::new(width)
        .with_start_cap(cap(style.start_cap))
        .with_end_cap(cap(style.end_cap))
        .with_join(join)
        .with_miter_limit(MITRE_LIMIT);
    let mut outline = kurbo::stroke(path.iter(), &stroke, &StrokeOpts::default(), tolerance);

    let (start, end) = (style.start_cap, style.end_cap);
    if start == CapStyle::Triangle || end == CapStyle::Triangle {
        let size = |sixteenths: u16| width * f64::from(sixteenths) / 16.0;
        let (side, length) = (size(style.cap_width), size(style.cap_length));
        for (from, to) in open_ends(path) {
            if start == CapStyle::Triangle {
                add_triangle(&mut outline, from, side, length);
            }
            if end == CapStyle::Triangle {
                add_triangle(&mut outline, to, side, length);
            }
        }
    }
    outline
}

/// The offset and lengths of a dash pattern, or `None` if it does not make dashes.
pub(crate) fn dashes(dash: &DashPattern) -> Option<(f64, Vec<f64>)> {
    let lengths: Vec<f64> = dash.elements.iter().map(|&d| d.into()).collect();
    let valid = lengths.iter().all(|&d| d >= 0.0) && lengths.iter().any(|&d| d > 0.0);
    valid.then(|| (dash.offset.into(), lengths))
}

fn dash_count(path: &BezPath, dashes: &[f64]) -> f64 {
    let length: f64 = path
        .segments()
        .map(|segment| match segment {
            PathSeg::Line(line) => (line.p1 - line.p0).hypot(),
            // The length of the control polygon is never too short.
            curve => {
                let CubicBez { p0, p1, p2, p3 } = curve.to_cubic();
                (p1 - p0).hypot() + (p2 - p1).hypot() + (p3 - p2).hypot()
            }
        })
        .sum();
    length / dashes.iter().sum::<f64>() * dashes.len() as f64
}

/// Where a line ends, and the direction it points in there.
type End = (Point, Vec2);

/// The ends of each subpath that is not closed. One with no length has no direction, so it has
/// no caps, as in the Draw module.
fn open_ends(path: &BezPath) -> Vec<(End, End)> {
    let mut ends = Vec::new();
    let (mut first, mut last) = (None, None);
    let mut finish = |first: &mut Option<End>, last: &mut Option<End>| {
        ends.extend(first.take().zip(last.take()));
    };
    let (mut at, mut start) = (Point::ORIGIN, Point::ORIGIN);
    for element in path {
        let curve = match element {
            PathEl::MoveTo(to) => {
                finish(&mut first, &mut last);
                (at, start) = (to, to);
                continue;
            }
            PathEl::ClosePath => {
                (first, last) = (None, None);
                at = start;
                continue;
            }
            PathEl::LineTo(to) => [at, to, to],
            PathEl::QuadTo(c, to) => [c, c, to],
            PathEl::CurveTo(c1, c2, to) => [c1, c2, to],
        };
        // A control point can be in the same place as the end that it belongs to.
        let [c1, c2, to] = curve;
        let direction = |from: Point, towards: [Point; 3]| {
            let vector = towards.map(|point| point - from);
            vector.into_iter().find(|v| v.hypot2() > 0.0)
        };
        if let Some(out) = direction(at, [c1, c2, to]) {
            first.get_or_insert((at, -out.normalize()));
        }
        if let Some(back) = direction(to, [c2, c1, at]) {
            last = Some((to, -back.normalize()));
        }
        at = to;
    }
    finish(&mut first, &mut last);
    ends
}

/// Adds a triangle that is `side` wide on each side of the line, and as long as `length`.
///
/// It goes round in the same direction as the outlines from `kurbo`, as otherwise there would
/// be a hole where they overlap.
fn add_triangle(outline: &mut BezPath, (at, direction): End, side: f64, length: f64) {
    let across = Vec2::new(-direction.y, direction.x) * side;
    outline.move_to(at - across);
    outline.line_to(at + direction * length);
    outline.line_to(at + across);
    outline.close_path();
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::Shape;

    /// Overlapping shapes cancel out if they go round in opposite directions.
    #[test]
    fn triangles_go_round_in_the_same_direction_as_lines() {
        let (at, to) = (Point::new(3.0, 5.0), Point::new(-40.0, 90.0));
        let line = kurbo::Line::new(at, to).to_path(0.1);
        let stroke = Stroke::new(8.0).with_caps(Cap::Butt);
        let stroked = kurbo::stroke(line.iter(), &stroke, &StrokeOpts::default(), 0.1);
        let [(from, to)] = open_ends(&line)[..] else {
            panic!("one line has two ends");
        };
        for end in [from, to] {
            let mut triangle = BezPath::new();
            add_triangle(&mut triangle, end, 8.0, 16.0);
            assert!((triangle.area() * stroked.area().signum() - 128.0).abs() < 1e-9);
        }
    }
}
