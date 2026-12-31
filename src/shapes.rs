//! Path construction for the shape tools, ported from `!Draw` 1.47.

use crate::drawdefs::KAPPA;
use kurbo::{BezPath, Point};

/// Radius of the circle `!Draw` builds at startup and scales for each ellipse (`0xa5a4`).
const TEMPLATE_RADIUS: i32 = 541_440;
/// 1/√2 to the precision `!Draw` stores (`0x2a2b8`), so not the more exact std constant.
#[allow(clippy::approx_constant)]
const FRAC_1_SQRT_2: f64 = 0.707_106_781;

/// Builds the path the Rectangle tool makes between two opposite corners (`0x1ebe8`).
///
/// It starts at `corner` and goes across before it goes up or down, so its direction
/// depends on which way it was dragged. The last line comes back to the start before
/// the path closes.
pub fn rectangle(corner: (i32, i32), drag: (i32, i32)) -> BezPath {
    let place = |x: i32, y: i32| Point::new(x.into(), y.into());
    let start = place(corner.0, corner.1);

    let mut path = BezPath::new();
    path.move_to(start);
    path.line_to(place(drag.0, corner.1));
    path.line_to(place(drag.0, drag.1));
    path.line_to(place(corner.0, drag.1));
    path.line_to(start);
    path.close_path();
    path
}

/// Builds the path the Ellipse tool makes when dragged from `centre` to `drag`.
///
/// Nodes sit at 45° to the axes, starting in the quadrant dragged towards, and
/// every coordinate is truncated (`0x1ec1c`). This matches `!Draw` to the unit.
pub fn ellipse(centre: (i32, i32), drag: (i32, i32)) -> BezPath {
    let template = circle_template(TEMPLATE_RADIUS);
    let radius = f64::from(TEMPLATE_RADIUS);
    let (cx, cy) = (f64::from(centre.0), f64::from(centre.1));
    let scale_x = (f64::from(drag.0) - cx) / radius;
    let scale_y = (f64::from(drag.1) - cy) / radius;
    let place = |(x, y): (i32, i32)| {
        Point::new(
            (f64::from(x) * scale_x + cx).trunc(),
            (f64::from(y) * scale_y + cy).trunc(),
        )
    };

    let mut path = BezPath::new();
    path.move_to(place(template[11]));
    for curve in template.chunks_exact(3) {
        path.curve_to(place(curve[0]), place(curve[1]), place(curve[2]));
    }
    path.close_path();
    path
}

/// Four Béziers around the origin; the start point equals the last one (`0x2a2c0`).
fn circle_template(radius: i32) -> [(i32, i32); 12] {
    let diagonal = f64::from(radius) * FRAC_1_SQRT_2;
    let node = diagonal as i32;
    let inner = (diagonal - diagonal * KAPPA) as i32;
    let outer = (diagonal + diagonal * KAPPA) as i32;
    [
        (inner, outer),
        (-inner, outer),
        (-node, node),
        (-outer, inner),
        (-outer, -inner),
        (-node, -node),
        (-inner, -outer),
        (inner, -outer),
        (node, -node),
        (outer, -inner),
        (outer, inner),
        (node, node),
    ]
}
