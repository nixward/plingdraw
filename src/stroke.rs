//! The shape of a path's line, with the caps that the Draw module gives it.

use crate::drawfile::{CapStyle, DashPattern, JoinStyle, PathStyle};
use kurbo::{BezPath, Cap, CubicBez, Join, PathEl, PathSeg, Point, Stroke, StrokeOpts, Vec2};

/// The limit that `!Draw` always uses for mitred joins (`0xcf34`).
pub(crate) const MITRE_LIMIT: f64 = 10.0;
/// A line with more dashes than this is treated as solid, as only a damaged file has one.
const MAX_DASHES: f64 = 100_000.0;
/// Curves that go further than this are turned into lines first. It is more than twice the largest
/// size that `!Draw` allows, and `kurbo` can take for ever over the ones in damaged files.
const MAX_CURVE: f64 = (1 << 24) as f64;
/// The length of a dash of 0, in Draw units. It has to have a direction for its caps.
const DOT: f64 = 1.0;

/// Whether both ends have the same cap, and it is not a triangle. Other libraries can only draw
/// those, so the rest need [`outline`].
pub(crate) fn has_simple_caps(style: &PathStyle) -> bool {
    style.start_cap == style.end_cap && style.start_cap != CapStyle::Triangle
}

/// The furthest that a path's line goes from the path.
pub(crate) fn reach(style: &PathStyle, width: f64) -> f64 {
    // Mitres go further than square caps.
    let mitre = MITRE_LIMIT / 2.0;
    let triangle = f64::from(style.cap_width.max(style.cap_length)) / 16.0;
    width.max(0.0) * (mitre + triangle * 2.0)
}

/// The area covered by a path's line, to be filled with the non-zero rule.
///
/// Empty if the width is 0, or if the path has no length.
pub(crate) fn outline(path: &BezPath, style: &PathStyle, width: f64, tolerance: f64) -> BezPath {
    if width <= 0.0 {
        return BezPath::new();
    }
    let flat;
    let furthest = furthest(path);
    let path = if furthest > MAX_CURVE {
        flat = flattened(path, tolerance.max(furthest * 1e-6));
        &flat
    } else {
        path
    };
    let dashed;
    let path = match style.dash.as_ref().and_then(dashes) {
        Some((offset, dashes)) if dash_count(path, &dashes) <= MAX_DASHES => {
            dashed = without_tiny_curves(kurbo::dash(path.iter(), offset, &dashes));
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
        let size = |sixteenths: u8| width * f64::from(sixteenths) / 16.0;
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

/// The largest coordinate in a path, without its sign.
fn furthest(path: &BezPath) -> f64 {
    let points = path.iter().flat_map(|element| match element {
        PathEl::MoveTo(to) | PathEl::LineTo(to) => [to; 3],
        PathEl::QuadTo(c, to) => [c, c, to],
        PathEl::CurveTo(c1, c2, to) => [c1, c2, to],
        PathEl::ClosePath => [Point::ORIGIN; 3],
    });
    points.fold(0.0, |most, p| most.max(p.x.abs()).max(p.y.abs()))
}

fn flattened(path: &BezPath, tolerance: f64) -> BezPath {
    let mut flat = BezPath::new();
    kurbo::flatten(path.iter(), tolerance, |element| flat.push(element));
    flat
}

/// Makes lines of curves that are about as short as a dot. `kurbo` never finishes the outline of
/// one with no length, and dashes can leave one at the end of a curve.
fn without_tiny_curves(path: impl Iterator<Item = PathEl>) -> BezPath {
    let mut at = Point::ORIGIN;
    path.map(|element| {
        let from = at;
        at = element.end_point().unwrap_or(at);
        match element {
            PathEl::CurveTo(c1, c2, to)
                if [c1, c2, to].iter().all(|p| p.distance(from) < 2.0 * DOT) =>
            {
                PathEl::LineTo(to)
            }
            _ => element,
        }
    })
    .collect()
}

/// The offset and lengths of a dash pattern, or `None` if it does not make dashes.
///
/// A dash of 0 is a dot, made only of its caps.
pub(crate) fn dashes(dash: &DashPattern) -> Option<(f64, Vec<f64>)> {
    let lengths: Vec<f64> = dash.elements.iter().map(|&d| d.into()).collect();
    let valid = lengths.iter().all(|&d| d >= 0.0) && lengths.iter().any(|&d| d > 0.0);
    valid.then(|| {
        let lengths = lengths.into_iter().map(|d| d.max(DOT)).collect();
        (dash.offset.into(), lengths)
    })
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
    use kurbo::{ParamCurveArclen, Shape};

    fn style(start_cap: CapStyle, end_cap: CapStyle, dashes: &[i32]) -> PathStyle {
        PathStyle {
            join: JoinStyle::Mitred,
            end_cap,
            start_cap,
            winding: crate::drawfile::WindingRule::NonZero,
            cap_width: 16,
            cap_length: 32,
            dash: Some(DashPattern {
                offset: 0,
                elements: dashes.to_vec(),
            }),
        }
    }

    /// `kurbo` used up the memory on these: a dash of 0 on a curve has no length.
    #[test]
    fn dashes_of_0_on_a_curve_are_dots() {
        let mut curve = BezPath::new();
        curve.move_to((0.0, 0.0));
        curve.curve_to(
            (40_000.0, 80_000.0),
            (80_000.0, -80_000.0),
            (120_000.0, 0.0),
        );
        let length = curve.segments().map(|s| s.arclen(1.0)).sum::<f64>();
        for caps in [
            (CapStyle::Triangle, CapStyle::Triangle),
            (CapStyle::Butt, CapStyle::Triangle),
            (CapStyle::Round, CapStyle::Butt),
            (CapStyle::Round, CapStyle::Round),
        ] {
            let outline = outline(&curve, &style(caps.0, caps.1, &[0, 4000]), 1280.0, 1.0);
            let bounds = outline.bounding_box();
            assert!(bounds.width() > 110_000.0, "{caps:?}: {bounds:?}");
            let starts = outline.iter().filter(|e| matches!(e, PathEl::MoveTo(_)));
            let dots = (length / 4000.0) as usize;
            assert!((dots..=3 * dots + 3).contains(&starts.count()), "{caps:?}");
        }
        // With square ends and no length there is nothing to see.
        let butt = style(CapStyle::Butt, CapStyle::Butt, &[0, 4000]);
        assert!(outline(&curve, &butt, 1280.0, 1.0).area().abs() < 1280.0 * length / 1000.0);
    }

    /// From files found by changing numbers at random.
    #[test]
    fn curves_that_go_too_far_are_finished() {
        let far = f64::from(i32::MIN);
        let mut curve = BezPath::new();
        curve.move_to((91_749.0, 232_881.0));
        curve.line_to((142_899.0, 283_422.0));
        curve.curve_to(
            (161_409.0, 315_836.0),
            (far, 339_088.0),
            (89_664.0, 301_493.0),
        );
        for dashes in [&[9216, 2304][..], &[i32::MAX / 2, 2304]] {
            let style = style(CapStyle::Triangle, CapStyle::Square, dashes);
            let bounds = outline(&curve, &style, 2111.0, 1.0).bounding_box();
            assert!(bounds.x0 < far / 4.0 && bounds.x1 > 142_899.0, "{bounds:?}");
        }
    }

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
