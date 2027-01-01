//! The path edit menu, ported from `!Draw` 1.47 (`0x18b24`).
//!
//! Every entry works on the point last picked. The path's bounding box is not
//! recalculated until editing finishes, as with dragging.

use crate::drawdefs::{MAX_COORDINATE, PAPER_SIZES};
use crate::drawfile::DrawObject;
use crate::grid::{Grid, GridUnit};
use crate::path_edit::{PathEdit, PathPoint, PointKind, path_in, point, subpath_start, truncate};
use crate::path_entry::{Coord, thirds};
use kurbo::{BezPath, CubicBez, ParamCurve, PathEl, Point, Vec2};

/// A full turn, to the precision `!Draw` stores (`0x11e68`).
const TURN: f64 = 6.283_185_379_589_2;

/// The height of A0, which limits the coordinates that can be entered (`0x12310`).
const A0_HEIGHT: i32 = PAPER_SIZES[5].1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuEntry {
    ChangeToCurve,
    ChangeToLine,
    ChangeToMove,
    AddPoint,
    DeleteSegment,
    FlattenJoin,
    OpenPath,
    ClosePath,
    EnterCoordinate,
    SnapToGrid,
}

/// Converts a number typed into the coordinate dialog to Draw units (`0x120d4`).
///
/// Returns `None` if it is too large, which `!Draw` reports as an error.
pub fn entered_units(value: f64, unit: GridUnit) -> Option<i32> {
    let units = value * f64::from(unit.draw_units());
    // Adding a half and truncating rounds negative halves up, not away from zero.
    (units.abs() <= f64::from(MAX_COORDINATE)).then_some((units + 0.5) as i32)
}

impl PathEdit {
    /// Whether an entry can be chosen, or is greyed out (`0x18968`, `0x1b288`).
    ///
    /// Delete segment and Flatten join are available for moves, but do nothing.
    /// `grid_in_use` is whether the grid is shown or locked.
    pub fn is_available(&self, doc: &[DrawObject], entry: MenuEntry, grid_in_use: bool) -> bool {
        if entry == MenuEntry::SnapToGrid {
            return grid_in_use;
        }
        let Some((path, index)) = self.picked_element(doc) else {
            return false;
        };
        let elements = path.elements();
        let before = index.checked_sub(1).map(|i| elements[i]);
        let continues = before.is_some_and(is_segment);
        match (entry, elements[index]) {
            // A move can only be changed if the subpath before it is open.
            (MenuEntry::ChangeToCurve | MenuEntry::ChangeToLine, PathEl::MoveTo(_)) => continues,
            (MenuEntry::ChangeToCurve, element) => !matches!(element, PathEl::CurveTo(..)),
            (MenuEntry::ChangeToLine, element) => !matches!(element, PathEl::LineTo(_)),
            (MenuEntry::ChangeToMove, element) => {
                let next = elements.get(index + 1).copied();
                is_segment(element) && continues && next.is_some_and(is_segment)
            }
            // `!Draw` allows the last two on a move, where they do nothing (`0x18968`): see
            // `docs/fixes.md`.
            (MenuEntry::AddPoint | MenuEntry::DeleteSegment | MenuEntry::FlattenJoin, element) => {
                is_segment(element)
            }
            (MenuEntry::OpenPath, _) => is_closed(elements, index),
            (MenuEntry::ClosePath, _) => !is_closed(elements, index),
            _ => true,
        }
    }

    /// Makes a line a curve with the same shape, or joins two subpaths (`0x137e8`).
    pub fn change_to_curve(&mut self, doc: &mut [DrawObject]) {
        self.edit(doc, MenuEntry::ChangeToCurve, |elements, index| {
            let from = end(elements[index - 1])?;
            let to = end(elements[index])?;
            let (c1, c2) = thirds(truncate(from), truncate(to));
            elements[index] = PathEl::CurveTo(point(c1), point(c2), to);
            Some(index)
        });
    }

    /// Straightens a curve, or joins two subpaths with a line (`0x137e8`).
    pub fn change_to_line(&mut self, doc: &mut [DrawObject]) {
        self.edit(doc, MenuEntry::ChangeToLine, |elements, index| {
            elements[index] = PathEl::LineTo(end(elements[index])?);
            Some(index)
        });
    }

    /// Splits a subpath in two by taking out a segment (`0x138e8`).
    ///
    /// Splitting a closed subpath makes two closed ones, both from the same start.
    /// Splitting an open one starts the second half at the end of the segment.
    ///
    /// This differs from `!Draw` on purpose (see `docs/fixes.md`). For a curve in an open subpath, it starts
    /// the second half at the curve's first control point, which moves the next segment.
    pub fn change_to_move(&mut self, doc: &mut [DrawObject]) {
        self.edit(doc, MenuEntry::ChangeToMove, |elements, index| {
            if is_closed(elements, index) {
                let start = elements[subpath_start(elements, index)];
                let (start, end) = (end(start)?, end(elements[index])?);
                let split = [
                    PathEl::LineTo(start),
                    PathEl::ClosePath,
                    PathEl::MoveTo(start),
                    PathEl::LineTo(end),
                ];
                elements.splice(index..=index, split);
            } else {
                elements[index] = PathEl::MoveTo(end(elements[index])?);
            }
            Some(index)
        });
    }

    /// Divides a segment in two at its middle (`0x117b0`).
    ///
    /// `!Draw` truncates at every step of dividing a curve, and this only at the end,
    /// so the new points of a curve can differ by a unit or so.
    pub fn add_point(&mut self, doc: &mut [DrawObject]) {
        self.edit(doc, MenuEntry::AddPoint, |elements, index| {
            let from = end(elements[index - 1])?;
            let whole = |p: Point| point(truncate(p));
            let halves = match elements[index] {
                PathEl::CurveTo(c1, c2, to) => {
                    let (a, b) = CubicBez::new(from, c1, c2, to).subdivide();
                    [a, b].map(|c| PathEl::CurveTo(whole(c.p1), whole(c.p2), whole(c.p3)))
                }
                PathEl::LineTo(to) => {
                    [PathEl::LineTo(whole(from.midpoint(to))), PathEl::LineTo(to)]
                }
                _ => return None,
            };
            elements.splice(index..=index, halves);
            Some(index)
        });
    }

    /// Takes out a segment, joining the ones either side of it (`0x118ec`).
    ///
    /// A closed subpath stays closed: without its last segment, it starts from where
    /// that segment did. A subpath with no segments left is removed.
    ///
    /// Returns false if nothing is left, in which case the object has been deleted
    /// and editing is over. Do not call [`Self::leave`]; nothing becomes selected.
    #[must_use]
    pub fn delete_segment(&mut self, doc: &mut Vec<DrawObject>) -> bool {
        self.edit(doc, MenuEntry::DeleteSegment, |elements, index| {
            let next = elements.get(index + 1).copied();
            let closes = next == Some(PathEl::ClosePath);
            let last = closes || !next.is_some_and(is_segment);
            if last && matches!(elements[index - 1], PathEl::MoveTo(_)) {
                elements.drain(index - 1..=index + usize::from(closes));
                return None;
            }
            let start = subpath_start(elements, index);
            if closes {
                elements[start] = PathEl::MoveTo(end(elements[index - 1])?);
            }
            elements.remove(index);
            match (closes, last) {
                (true, _) => Some(start + 1),
                (false, true) => None,
                (false, false) => Some(index),
            }
        });
        if path_in(doc, self.object).is_some_and(|p| p.path.elements().is_empty()) {
            doc.remove(self.object);
            return false;
        }
        true
    }

    /// Makes the path smooth where the segment meets the next one (`0x11a6c`).
    ///
    /// Control points turn about the node without changing their distance from it. Two
    /// curves meet halfway, and a curve continues the direction of a line. Two lines
    /// are left alone, as is the end of an open subpath.
    pub fn flatten_join(&mut self, doc: &mut [DrawObject]) {
        self.edit(doc, MenuEntry::FlattenJoin, |elements, index| {
            let next = match elements.get(index + 1) {
                Some(PathEl::ClosePath) => subpath_start(elements, index) + 1,
                _ => index + 1,
            };
            let segment = elements[index];
            let Some(&following) = elements.get(next) else {
                return Some(index);
            };
            let node = end(segment)?;
            match (segment, following) {
                (PathEl::CurveTo(_, c2, _), PathEl::CurveTo(c1, ..)) => {
                    let (before, after) = (node - c2, c1 - node);
                    let turn = (angle(after) - angle(before) + 8.0 * TURN) % TURN;
                    let half_turn = if turn >= TURN / 2.0 { TURN / 2.0 } else { 0.0 };
                    let middle = angle(before) + turn / 2.0 + half_turn;
                    set_control2(&mut elements[index], node - along(middle, before));
                    set_control1(&mut elements[next], node + along(middle, after));
                }
                (PathEl::CurveTo(_, c2, _), PathEl::LineTo(to)) => {
                    let offset = along(angle(to - node), node - c2);
                    set_control2(&mut elements[index], node - offset);
                }
                (PathEl::LineTo(_), PathEl::CurveTo(c1, ..)) => {
                    let line = node - end(elements[index - 1])?;
                    let offset = along(angle(line), c1 - node);
                    set_control1(&mut elements[next], node + offset);
                }
                _ => {}
            }
            Some(index)
        });
    }

    /// Separates the ends of a closed subpath, moving the last one (`0x11e84`).
    ///
    /// The end moves by itself, without the control point beside it.
    pub fn open_path(&mut self, doc: &mut [DrawObject], grid: &Grid, locked: bool) {
        self.edit(doc, MenuEntry::OpenPath, |elements, index| {
            let last = last_of(elements, index);
            let offset = point(grid.nudge(locked)).to_vec2();
            let to = end(elements[last])? + offset;
            set_end(&mut elements[last], to);
            elements.remove(last + 1);
            Some(index)
        });
    }

    /// Closes a subpath by moving its end to its start (`0x11f2c`).
    ///
    /// No segment is added. The end moves by itself, as in [`Self::open_path`].
    pub fn close_path(&mut self, doc: &mut [DrawObject]) {
        self.edit(doc, MenuEntry::ClosePath, |elements, index| {
            let last = last_of(elements, index);
            let start = end(elements[subpath_start(elements, index)])?;
            set_end(&mut elements[last], start);
            elements.insert(last + 1, PathEl::ClosePath);
            Some(index)
        });
    }

    /// The position to show in the coordinate dialog.
    pub fn coordinate(&self, doc: &[DrawObject]) -> Option<Coord> {
        self.picked?
            .get(&path_in(doc, self.object)?.path)
            .map(truncate)
    }

    /// Moves the picked point as if it had been dragged without Shift (`0x121e0`).
    ///
    /// A position too far off the paper is ignored without an error. The limits are
    /// one A0 height below zero and two above, both exclusive.
    pub fn enter_coordinate(&mut self, doc: &mut [DrawObject], to: Coord) {
        let allowed = |v: i32| -A0_HEIGHT < v && v < 2 * A0_HEIGHT;
        if allowed(to.0)
            && allowed(to.1)
            && let Some(drag) = self.grab(doc, false)
        {
            drag.pointer_moved(doc, to);
        }
    }

    /// Moves every end point in the path to the grid, not just one (`0x123ec`).
    ///
    /// Control points keep their offsets from the points they belong to.
    pub fn snap_to_grid(&mut self, doc: &mut [DrawObject], grid: &Grid) {
        let Some(DrawObject::Path(object)) = doc.get_mut(self.object) else {
            return;
        };
        let elements = object.path.elements_mut();
        for index in 0..elements.len() {
            let Some(from) = end(elements[index]) else {
                continue;
            };
            let (x, y) = truncate(from);
            let to = point(grid.snap(x, y));
            set_end(&mut elements[index], to);
            if let PathEl::CurveTo(_, c2, _) = &mut elements[index] {
                *c2 += to - from;
            }
            if let Some(PathEl::CurveTo(c1, _, _)) = elements.get_mut(index + 1) {
                *c1 += to - from;
            }
        }
    }

    /// Changes the elements of the path if the menu entry is available.
    ///
    /// The change returns the element that is picked afterwards, by its end. `!Draw`
    /// keeps the old offsets, which may no longer be those of a point.
    fn edit(
        &mut self,
        doc: &mut [DrawObject],
        entry: MenuEntry,
        change: impl FnOnce(&mut Vec<PathEl>, usize) -> Option<usize>,
    ) {
        if !self.is_available(doc, entry, false) {
            return;
        }
        let (Some(picked), Some(DrawObject::Path(object))) =
            (self.picked, doc.get_mut(self.object))
        else {
            return;
        };
        let mut elements = object.path.elements().to_vec();
        let element = change(&mut elements, picked.element);
        object.path = BezPath::from_vec(elements);
        // The point itself stays picked if it is still there.
        self.picked = element.map(|element| {
            let same = PathPoint { element, ..picked };
            if element == picked.element && same.get(&object.path).is_some() {
                same
            } else {
                PathPoint {
                    element,
                    kind: PointKind::End,
                }
            }
        });
    }

    fn picked_element<'a>(&self, doc: &'a [DrawObject]) -> Option<(&'a BezPath, usize)> {
        let path = &path_in(doc, self.object)?.path;
        let picked = self.picked?;
        picked.get(path)?;
        Some((path, picked.element))
    }
}

fn is_segment(element: PathEl) -> bool {
    matches!(element, PathEl::LineTo(_) | PathEl::CurveTo(..))
}

/// The last segment of the subpath containing `index`, or its move if it has none.
fn last_of(elements: &[PathEl], index: usize) -> usize {
    let rest = &elements[index + 1..];
    index + rest.iter().take_while(|&&e| is_segment(e)).count()
}

fn is_closed(elements: &[PathEl], index: usize) -> bool {
    elements.get(last_of(elements, index) + 1) == Some(&PathEl::ClosePath)
}

fn end(element: PathEl) -> Option<Point> {
    element.end_point()
}

fn set_end(element: &mut PathEl, to: Point) {
    if let PathEl::MoveTo(p) | PathEl::LineTo(p) | PathEl::CurveTo(_, _, p) = element {
        *p = to;
    }
}

fn set_control1(element: &mut PathEl, to: Point) {
    if let PathEl::CurveTo(p, _, _) = element {
        *p = to;
    }
}

fn set_control2(element: &mut PathEl, to: Point) {
    if let PathEl::CurveTo(_, p, _) = element {
        *p = to;
    }
}

fn angle(v: Vec2) -> f64 {
    v.y.atan2(v.x)
}

/// An offset in direction `angle` as long as `handle`, truncated to whole units.
fn along(angle: f64, handle: Vec2) -> Vec2 {
    let length = (handle.x * handle.x + handle.y * handle.y).sqrt();
    let (sin, cos) = angle.sin_cos();
    point(truncate(Point::new(length * cos, length * sin))).to_vec2()
}
