//! Editing the points of a path, ported from `!Draw` 1.47.
//!
//! Only points can be picked, never the lines between them. Picking a segment means
//! clicking on its end or on one of its control points.

use crate::drawfile::{DrawBBox, DrawObject, PathObject};
use crate::path_entry::Coord;
use crate::selection::{HitScale, Selection, contains, topmost_at, touches};
use crate::transform::path_bbox;
use kurbo::{BezPath, PathEl, Point};

/// Handles shorter than this many Draw units are paired at equal lengths (`0x1145c`).
const SHORT_HANDLE: f64 = 256.0;

/// Which point of a path element this is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointKind {
    /// The end of a move, line or curve.
    End,
    /// The control point at the start of a curve.
    Control1,
    /// The control point at the end of a curve.
    Control2,
}

/// A point of a path, by index into its elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathPoint {
    pub element: usize,
    pub kind: PointKind,
}

impl PathPoint {
    fn new(element: usize, kind: PointKind) -> Self {
        Self { element, kind }
    }

    pub(crate) fn get(self, path: &BezPath) -> Option<Point> {
        match (*path.elements().get(self.element)?, self.kind) {
            (PathEl::MoveTo(p) | PathEl::LineTo(p), PointKind::End) => Some(p),
            (PathEl::CurveTo(c1, c2, p), kind) => Some(match kind {
                PointKind::Control1 => c1,
                PointKind::Control2 => c2,
                PointKind::End => p,
            }),
            _ => None,
        }
    }

    fn set(self, path: &mut BezPath, to: Point) {
        match (path.elements_mut().get_mut(self.element), self.kind) {
            (Some(PathEl::MoveTo(p) | PathEl::LineTo(p)), PointKind::End)
            | (Some(PathEl::CurveTo(p, _, _)), PointKind::Control1)
            | (Some(PathEl::CurveTo(_, p, _)), PointKind::Control2)
            | (Some(PathEl::CurveTo(_, _, p)), PointKind::End) => *p = to,
            _ => {}
        }
    }
}

/// Finds the point of a path nearest to the pointer, if it is close enough (`0x10884`).
///
/// Of points in the same place, the last one wins. The closing segment of a closed path is
/// therefore picked instead of the move it returns to, and a curve's second control point is
/// picked before its first, and its first before its end. `!Draw` does this for all points
/// within reach, even if another is nearer: see `docs/fixes.md`.
pub fn point_at(path: &BezPath, at: Coord, scale: HitScale) -> Option<PathPoint> {
    let area = pointer_box(at, scale);
    let pointer = point(at);
    let mut nearest: Option<(PathPoint, f64)> = None;
    for element in (0..path.elements().len()).rev() {
        for kind in [PointKind::Control2, PointKind::Control1, PointKind::End] {
            let candidate = PathPoint::new(element, kind);
            let Some(position) = candidate.get(path) else {
                continue;
            };
            let distance = position.distance_squared(pointer);
            if contains(area, truncate(position)) && nearest.is_none_or(|(_, d)| distance < d) {
                nearest = Some((candidate, distance));
            }
        }
    }
    nearest.map(|(point, _)| point)
}

/// A path being edited, and the point last picked in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathEdit {
    pub(crate) object: usize,
    pub(crate) picked: Option<PathPoint>,
    from_select: bool,
}

impl PathEdit {
    /// Starts editing a path that was selected or has just been drawn (`0x115bc`).
    ///
    /// `from_select` says whether it was reached from select mode. If so, ADJUST
    /// double-clicks do nothing, and leaving selects the path again.
    pub fn open(doc: &[DrawObject], object: usize, from_select: bool) -> Option<Self> {
        path_in(doc, object)?;
        Some(Self {
            object,
            picked: None,
            from_select,
        })
    }

    /// ADJUST click with a drawing tool and nothing entered yet (`0x13698`).
    ///
    /// Edits the topmost object if it is a path. The same click can pick a point.
    pub fn enter(doc: &[DrawObject], at: Coord, scale: HitScale) -> Option<Self> {
        let mut edit = Self::open(doc, topmost_at(doc, at, scale)?, false)?;
        edit.picked = edit.point_at(doc, at, scale);
        Some(edit)
    }

    pub fn object(&self) -> usize {
        self.object
    }

    /// The highlighted point. The segment that it belongs to is highlighted too.
    pub fn picked(&self) -> Option<PathPoint> {
        self.picked
    }

    /// ADJUST click: picks a point, or moves on to another path (`0x10ef8`).
    ///
    /// A click within the path's bounding box that misses its points changes nothing.
    /// Returns false if there is no path here, which means calling [`Self::leave`].
    #[must_use]
    pub fn adjust_click(&mut self, doc: &mut [DrawObject], at: Coord, scale: HitScale) -> bool {
        if self.pick(doc, at, scale) {
            return true;
        }
        self.update_bbox(doc);
        let Some(object) = topmost_at(doc, at, scale).filter(|&o| path_in(doc, o).is_some()) else {
            return false;
        };
        self.switch_to(doc, object, at, scale);
        true
    }

    /// ADJUST double-click: edits another path at the same place (`0x10f9c`).
    ///
    /// It goes down through the paths there, then back to the topmost. `!Draw` only goes
    /// back and forth between the top two: see `docs/fixes.md`.
    pub fn adjust_double_click(&mut self, doc: &mut [DrawObject], at: Coord, scale: HitScale) {
        if self.from_select || !self.pick(doc, at, scale) {
            return;
        }
        let below = (0..self.object).rev();
        let above = (self.object + 1..doc.len()).rev();
        let other = below
            .chain(above)
            .find(|&index| path_in(doc, index).is_some_and(|p| contains(p.bbox, at)));
        if let Some(object) = other {
            self.update_bbox(doc);
            self.switch_to(doc, object, at, scale);
        }
    }

    /// ADJUST drag: picks a point and starts moving it (`0x11464`, `0x114cc`).
    ///
    /// `at` must not be snapped to the grid. `paired` is whether Shift is held, which
    /// makes the control point across the node turn with the one being dragged.
    pub fn drag(
        &mut self,
        doc: &[DrawObject],
        at: Coord,
        scale: HitScale,
        paired: bool,
    ) -> Option<PointDrag> {
        self.picked = Some(self.point_at(doc, at, scale)?);
        self.grab(doc, paired)
    }

    /// Finds what moves with the picked point (`0x11138`).
    pub(crate) fn grab(&self, doc: &[DrawObject], paired: bool) -> Option<PointDrag> {
        let point = self.picked?;
        let path = &path_in(doc, self.object)?.path;
        Some(PointDrag {
            object: self.object,
            point,
            linked: match point.kind {
                PointKind::End => Linked::neighbours(path, point.element),
                _ if paired => Linked::partner(path, point),
                _ => Linked::Nothing,
            },
        })
    }

    /// Finishes editing: a SELECT click anywhere (`0x10df4`).
    ///
    /// Returns the selection to go back to, which is empty unless editing started
    /// from select mode.
    pub fn leave(self, doc: &mut [DrawObject]) -> Selection {
        self.update_bbox(doc);
        let mut selection = Selection::default();
        if self.from_select {
            selection.add(self.object);
        }
        selection
    }

    fn point_at(&self, doc: &[DrawObject], at: Coord, scale: HitScale) -> Option<PathPoint> {
        point_at(&path_in(doc, self.object)?.path, at, scale)
    }

    /// Picks a point; false if the pointer is not on this path at all (`0x10bcc`).
    ///
    /// The bounding box is only recalculated when editing finishes, so until then this
    /// uses the box from before any drags.
    pub(crate) fn pick(&mut self, doc: &[DrawObject], at: Coord, scale: HitScale) -> bool {
        let point = self.point_at(doc, at, scale);
        self.picked = point.or(self.picked);
        point.is_some()
            || path_in(doc, self.object).is_some_and(|p| touches(p.bbox, pointer_box(at, scale)))
    }

    fn switch_to(&mut self, doc: &[DrawObject], object: usize, at: Coord, scale: HitScale) {
        self.object = object;
        self.picked = self.point_at(doc, at, scale);
    }

    /// Recalculates the bounding box after editing (`0x10d84`).
    fn update_bbox(&self, doc: &mut [DrawObject]) {
        if let Some(DrawObject::Path(path)) = doc.get_mut(self.object) {
            path.bbox = path_bbox(path);
        }
    }
}

/// A point being dragged.
#[derive(Debug, Clone, PartialEq)]
pub struct PointDrag {
    object: usize,
    point: PathPoint,
    linked: Linked,
}

impl PointDrag {
    /// Puts the point at the pointer, which must be snapped if the grid is locked.
    ///
    /// The point jumps to the pointer, however far from its centre it was grabbed.
    pub fn pointer_moved(&self, doc: &mut [DrawObject], to: Coord) {
        let Some(DrawObject::Path(object)) = doc.get_mut(self.object) else {
            return;
        };
        let path = &mut object.path;
        let to = point(to);
        let Some(from) = self.point.get(path) else {
            return;
        };
        self.point.set(path, to);
        match self.linked {
            Linked::Nothing => {}
            Linked::Neighbours { start, controls } => {
                if let Some(start) = start {
                    start.set(path, to);
                }
                for control in controls.into_iter().flatten() {
                    if let Some(p) = control.get(path) {
                        control.set(path, p + (to - from));
                    }
                }
            }
            Linked::Partner {
                node,
                partner,
                ratio,
                angle,
            } => {
                if let Some(node) = node.get(path) {
                    let handle = to - node;
                    let (sin, cos) = (handle.y.atan2(handle.x) + angle).sin_cos();
                    let length = ratio * (handle.x * handle.x + handle.y * handle.y).sqrt();
                    let offset = truncate(Point::new(length * cos, length * sin));
                    partner.set(path, node + point(offset).to_vec2());
                }
            }
        }
    }
}

/// Points that move because another one is being dragged.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Linked {
    Nothing,
    /// Of an end point: the control points on both sides, which keep their offsets,
    /// and the start of the subpath if this point closes it.
    Neighbours {
        start: Option<PathPoint>,
        controls: [Option<PathPoint>; 2],
    },
    /// Of a control point: the one on the other side of the node.
    ///
    /// They are not mirrored. The angle between them and the ratio of their lengths
    /// stay as they were at the start of the drag.
    Partner {
        node: PathPoint,
        partner: PathPoint,
        ratio: f64,
        angle: f64,
    },
}

impl Linked {
    fn neighbours(path: &BezPath, element: usize) -> Self {
        let start = matches!(path.elements().get(element + 1), Some(PathEl::ClosePath))
            .then(|| PathPoint::new(subpath_start(path.elements(), element), PointKind::End));
        let own = PathPoint::new(element, PointKind::Control2);
        let next = PathPoint::new(following(path, element), PointKind::Control1);
        Self::Neighbours {
            start,
            controls: [own, next].map(|p| p.get(path).map(|_| p)),
        }
    }

    fn partner(path: &BezPath, dragged: PathPoint) -> Self {
        let (node, partner) = if dragged.kind == PointKind::Control1 {
            let Some(before) = preceding(path, dragged.element) else {
                return Self::Nothing;
            };
            (before, PathPoint::new(before, PointKind::Control2))
        } else {
            let after = following(path, dragged.element);
            (dragged.element, PathPoint::new(after, PointKind::Control1))
        };
        let node = PathPoint::new(node, PointKind::End);
        let (Some(at), Some(from), Some(other)) =
            (node.get(path), dragged.get(path), partner.get(path))
        else {
            return Self::Nothing;
        };
        let (handle, opposite) = (from - at, other - at);
        let length = |v: kurbo::Vec2| (v.x * v.x + v.y * v.y).sqrt();
        Self::Partner {
            node,
            partner,
            ratio: if length(handle) >= SHORT_HANDLE {
                length(opposite) / length(handle)
            } else {
                1.0
            },
            angle: opposite.y.atan2(opposite.x) - handle.y.atan2(handle.x),
        }
    }
}

/// The move that starts the subpath containing `element`.
pub(crate) fn subpath_start(elements: &[PathEl], element: usize) -> usize {
    elements[..=element]
        .iter()
        .rposition(|e| matches!(e, PathEl::MoveTo(_)))
        .unwrap_or(0)
}

/// The segment after `element`, going round to the first if the subpath closes here.
fn following(path: &BezPath, element: usize) -> usize {
    match path.elements().get(element + 1) {
        Some(PathEl::ClosePath) => subpath_start(path.elements(), element) + 1,
        _ => element + 1,
    }
}

/// The segment before `element`, going round from the first to the last (`0x11094`).
///
/// `None` for the first segment of an open subpath. `!Draw` goes round those as well, which
/// turns a control point at the far end: see `docs/fixes.md`.
fn preceding(path: &BezPath, element: usize) -> Option<usize> {
    let elements = path.elements();
    let before = element.saturating_sub(1);
    if !matches!(elements[before], PathEl::MoveTo(_)) {
        return Some(before);
    }
    let segments = elements[element..]
        .iter()
        .take_while(|e| matches!(e, PathEl::LineTo(_) | PathEl::CurveTo(..)))
        .count();
    let last = before + segments;
    matches!(elements.get(last + 1), Some(PathEl::ClosePath)).then_some(last)
}

pub(crate) fn path_in(doc: &[DrawObject], object: usize) -> Option<&PathObject> {
    match doc.get(object)? {
        DrawObject::Path(path) => Some(path),
        _ => None,
    }
}

/// The area around the pointer that a point has to be in (`0xbe1c`).
///
/// It extends 16 OS units each way, whatever the zoom.
fn pointer_box((x, y): Coord, scale: HitScale) -> DrawBBox {
    let reach = scale.handle_size();
    DrawBBox {
        x0: x - reach,
        y0: y - reach,
        x1: x + reach,
        y1: y + reach,
    }
}

pub(crate) fn point((x, y): Coord) -> Point {
    Point::new(x.into(), y.into())
}

pub(crate) fn truncate(p: Point) -> Coord {
    (p.x as i32, p.y as i32)
}
