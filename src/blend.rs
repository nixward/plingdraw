//! The Select menu's Interpolate and Grade, ported from `!Draw` 1.47 (`0x23444`).
//!
//! Both replace a group of two matching paths with a group of paths that change
//! gradually from one to the other. An open path becomes bands, each filling the gap
//! between two neighbouring steps. A closed path becomes rings when interpolated, or
//! solid shapes on top of each other when graded.

use crate::drawfile::{DrawColor, DrawObject, GroupObject, PathObject};
use crate::selection::{Selection, selectable_bbox};
use crate::transform::{path_bbox, union};
use kurbo::{BezPath, PathEl, Point};

/// Most gradations `!Draw` makes; larger numbers are reduced to this (`0x194b8`).
pub const MAX_GRADATIONS: u32 = 255;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blend {
    Interpolate,
    Grade,
}

/// Whether Interpolate and Grade are available: the selection must be one group of
/// exactly two paths, with the same elements in the same order (`0x22ae4`).
///
/// A line matches a curve.
pub fn can_blend(doc: &[DrawObject], selection: &Selection) -> bool {
    selected_pair(doc, selection).is_some()
}

/// Replaces the selected group with a new one at the front, which holds `gradations`
/// paths and becomes selected.
///
/// Nothing happens if the group does not suit, or with fewer than two gradations.
pub fn blend(doc: &mut Vec<DrawObject>, selection: &mut Selection, kind: Blend, gradations: u32) {
    if gradations < 2 {
        return;
    }
    let Some((index, mut from, mut to)) = selected_pair(doc, selection) else {
        return;
    };
    // Graded shapes hide the ones behind them, so the larger goes at the back (`0x2339c`).
    // `!Draw` sizes the result before this, which is wrong if the dashes differ: see
    // `docs/fixes.md`.
    if kind == Blend::Grade && encloses(to, from) {
        std::mem::swap(&mut from, &mut to);
    }
    let count = gradations.min(MAX_GRADATIONS) as i32;
    let children: Vec<_> = (0..count)
        .map(|step| DrawObject::Path(gradation(from, to, kind, step, count)))
        .collect();
    let Some(bbox) = union(children.iter().filter_map(selectable_bbox)) else {
        return;
    };
    doc.remove(index);
    selection.clear();
    selection.add(doc.len());
    doc.push(DrawObject::Group(GroupObject {
        bbox,
        name: GroupObject::UNNAMED,
        children,
    }));
}

/// The selected group's index and its two paths, if they match.
fn selected_pair<'a>(
    doc: &'a [DrawObject],
    selection: &Selection,
) -> Option<(usize, &'a PathObject, &'a PathObject)> {
    let &[index] = selection.objects() else {
        return None;
    };
    let DrawObject::Group(group) = doc.get(index)? else {
        return None;
    };
    let [DrawObject::Path(from), DrawObject::Path(to)] = group.children.as_slice() else {
        return None;
    };
    let (a, b) = (from.path.elements(), to.path.elements());
    let matching = a.len() == b.len() && a.iter().zip(b).all(|(a, b)| elements_match(a, b));
    matching.then_some((index, from, to))
}

fn elements_match(a: &PathEl, b: &PathEl) -> bool {
    use PathEl::{ClosePath, CurveTo, LineTo, MoveTo};
    matches!(
        (a, b),
        (MoveTo(_), MoveTo(_))
            | (ClosePath, ClosePath)
            | (LineTo(_) | CurveTo(..), LineTo(_) | CurveTo(..))
    )
}

/// Whether `inner` is inside `outer` without touching its sides (`0x23338`).
fn encloses(outer: &PathObject, inner: &PathObject) -> bool {
    let (outer, inner) = (outer.bbox, inner.bbox);
    outer.x0 < inner.x0 && inner.x1 < outer.x1 && outer.y0 < inner.y0 && inner.y1 < outer.y1
}

/// Makes one path of the new group (`0x2339c`).
///
/// The winding rule, joins, cap styles and dashes are those of `from`.
fn gradation(from: &PathObject, to: &PathObject, kind: Blend, step: i32, count: i32) -> PathObject {
    let mix = |a, b| mix(a, b, step, count);
    let mut style = from.style.clone();
    style.cap_width = mix(from.style.cap_width.into(), to.style.cap_width.into()) as u16;
    style.cap_length = mix(from.style.cap_length.into(), to.style.cap_length.into()) as u16;

    let color = |a, b, if_transparent| mix_color(a, b, if_transparent, step, count);
    let mut path = PathObject {
        bbox: from.bbox,
        fill: color(from.fill, to.fill, DrawColor::WHITE),
        outline: color(from.outline, to.outline, DrawColor::BLACK),
        // Widths stop one step short of `to`, though colours reach it.
        outline_width: mix(from.outline_width, to.outline_width),
        style,
        path: geometry(from, to, kind, step, count),
    };
    path.bbox = path_bbox(&path);
    path
}

/// Shape of one step (`0x23028`).
fn geometry(from: &PathObject, to: &PathObject, kind: Blend, step: i32, count: i32) -> BezPath {
    let pairs: Vec<_> = from.path.iter().zip(to.path.iter()).collect();
    let mut out = BezPath::new();
    for subpath in pairs.chunk_by(|_, (next, _)| !matches!(next, PathEl::MoveTo(_))) {
        let close = subpath
            .iter()
            .position(|(element, _)| matches!(element, PathEl::ClosePath));
        let edge = &subpath[..close.unwrap_or(subpath.len())];

        if close.is_some() && kind == Blend::Grade {
            // The last shape is exactly `to`.
            out.extend(edge_at(edge, step, count - 1));
            out.close_path();
            continue;
        }
        let near = edge_at(edge, step, count);
        let far = edge_at(edge, step + 1, count).reverse_subpaths();
        out.extend(&near);
        if close.is_some() {
            // Opposite directions leave a hole with either winding rule.
            out.extend(far);
        } else {
            // `!Draw` joins the ends with lines and does not close the band.
            out.extend(far.iter().map(|element| match element {
                PathEl::MoveTo(p) => PathEl::LineTo(p),
                other => other,
            }));
            if let Some(PathEl::MoveTo(start)) = near.elements().first() {
                out.line_to(*start);
            }
        }
    }
    out
}

/// The outline `step / steps` of the way between the two paths.
fn edge_at(pairs: &[(PathEl, PathEl)], step: i32, steps: i32) -> BezPath {
    let mix = |a: Point, b: Point| {
        let mix = |a, b| f64::from(mix(a as i32, b as i32, step, steps));
        Point::new(mix(a.x, b.x), mix(a.y, b.y))
    };
    pairs
        .iter()
        .map(|&pair| match pair {
            (PathEl::MoveTo(a), PathEl::MoveTo(b)) => PathEl::MoveTo(mix(a, b)),
            (PathEl::LineTo(a), PathEl::LineTo(b)) => PathEl::LineTo(mix(a, b)),
            (a, b) => {
                let (a, b) = (as_curve(a), as_curve(b));
                PathEl::CurveTo(mix(a[0], b[0]), mix(a[1], b[1]), mix(a[2], b[2]))
            }
        })
        .collect()
}

/// Points of a curve. A line has both control points at its end (`0x22d04`).
fn as_curve(element: PathEl) -> [Point; 3] {
    match element {
        PathEl::CurveTo(c1, c2, end) => [c1, c2, end],
        other => [other.end_point().unwrap_or_default(); 3],
    }
}

/// The value `step / steps` of the way from `a` to `b` (`0x22bec`).
///
/// Truncated after adding a half, so negative results come out up to one unit too high
/// (see `docs/quirks.md`).
fn mix(a: i32, b: i32, step: i32, steps: i32) -> i32 {
    if a == b || step == 0 {
        return a;
    }
    if step == steps {
        return b;
    }
    let (from, to) = (f64::from(a), f64::from(b));
    ((to - from) * f64::from(step) / f64::from(steps) + 0.5 + from) as i32
}

/// The colour of a step; the last is `b` (`0x22e20`).
///
/// If only one of them is transparent, `if_transparent` is used in its place. Channels
/// that decrease can end one too high, because `!Draw` rounds them the wrong way.
fn mix_color(
    a: DrawColor,
    b: DrawColor,
    if_transparent: DrawColor,
    step: i32,
    count: i32,
) -> DrawColor {
    let instead = if_transparent.to_rgba8();
    let (from, to) = match (a.to_rgba8(), b.to_rgba8()) {
        (None, None) => return a,
        (from, to) => (from.or(instead), to.or(instead)),
    };
    let (Some(from), Some(to)) = (from, to) else {
        return a;
    };
    let steps = count - 1;
    let [r, g, b] = [0, 1, 2].map(|i| {
        let (from, to) = (i32::from(from[i]), i32::from(to[i]));
        (from + (step * (to - from) + steps / 2) / steps) as u8
    });
    DrawColor::from_rgb(r, g, b)
}
