//! The line and curve entry tools, ported from `!Draw` 1.47.
//!
//! While a path is being entered its last segment follows the pointer. Curve
//! control points are recalculated as it moves, using integer coordinates and
//! truncation that match `!Draw` to the unit.

use crate::drawfile::PathObject;
use crate::style::PathLook;
use kurbo::{BezPath, Point};

/// A position in Draw units.
pub type Coord = (i32, i32);

/// Lengths below this many Draw units count as zero (`0x13c48`).
const NEGLIGIBLE: f64 = 0.1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Element {
    Move(Coord),
    Line(Coord),
    Curve(Coord, Coord, Coord),
    Close,
}

impl Element {
    fn segment(curved: bool, end: Coord) -> Self {
        if curved {
            Self::Curve(end, end, end)
        } else {
            Self::Line(end)
        }
    }

    fn end(self) -> Option<Coord> {
        match self {
            Self::Move(p) | Self::Line(p) | Self::Curve(_, _, p) => Some(p),
            Self::Close => None,
        }
    }

    fn is_curve(self) -> bool {
        matches!(self, Self::Curve(..))
    }
}

/// Which of the four path tools is active; it can change part-way along a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathTool {
    pub curved: bool,
    pub closed: bool,
}

/// The points that are marked while a path is being entered.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EntryMarks {
    /// The ends that have been placed, which leaves out the one that follows the pointer.
    pub ends: Vec<Coord>,
    /// The control points that can still change, each after the end that it belongs to.
    pub handles: Vec<(Coord, Coord)>,
}

/// A path being entered.
#[derive(Debug, Clone)]
pub struct PathEntry {
    tool: PathTool,
    elements: Vec<Element>,
    /// Index of the current subpath's move, or `None` when the next click starts one.
    start: Option<usize>,
    pointer: Coord,
}

impl PathEntry {
    pub fn new(tool: PathTool) -> Self {
        Self {
            tool,
            elements: Vec::new(),
            start: None,
            pointer: (0, 0),
        }
    }

    pub fn tool(&self) -> PathTool {
        self.tool
    }

    /// True when nothing has been entered yet.
    pub fn is_empty(&self) -> bool {
        self.elements.is_empty()
    }

    /// The path so far, including the segment that follows the pointer.
    pub fn preview(&self) -> BezPath {
        to_bez_path(&self.elements)
    }

    /// The points to mark (`0xf0b0`).
    pub fn marks(&self) -> EntryMarks {
        let following = usize::from(self.start.is_some());
        let placed = &self.elements[..self.elements.len() - following];
        let mut handles = Vec::new();
        if self.start.is_some()
            && let Some(&before) = placed.last()
        {
            if let (Some(from), Some(&Element::Curve(c1, ..))) =
                (before.end(), self.elements.last())
            {
                handles.push((from, c1));
            }
            if let Element::Curve(_, c2, to) = before {
                handles.push((to, c2));
            }
        }
        EntryMarks {
            ends: placed.iter().filter_map(|element| element.end()).collect(),
            handles,
        }
    }

    /// Moves the end of the last segment to the pointer (`0x1eb64`).
    pub fn pointer_moved(&mut self, to: Coord) {
        self.pointer = to;
        if self.start.is_none() {
            return;
        }
        let last = self.elements.len() - 1;
        match &mut self.elements[last] {
            Element::Line(end) | Element::Curve(_, _, end) => *end = to,
            Element::Move(_) | Element::Close => return,
        }
        self.refit_last();
    }

    /// Fixes the point under the pointer and starts the next segment (`0x128cc`).
    pub fn click(&mut self, at: Coord) {
        self.pointer_moved(at);
        if self.start.is_none() {
            self.start = Some(self.elements.len());
            self.elements.push(Element::Move(at));
        }
        self.elements.push(Element::segment(self.tool.curved, at));
        self.smooth_last_node();
    }

    /// Changes tool, converting the segment that follows the pointer (`0x139f4`).
    pub fn set_tool(&mut self, tool: PathTool) {
        self.tool = tool;
        if self.start.is_some() {
            self.convert_last();
            self.refit_last();
        }
    }

    /// Whether the subpath has a fixed segment, so that [`Self::end_subpath`] does something.
    pub fn can_end_subpath(&self) -> bool {
        self.subpath_len() >= 3
    }

    /// Ends the current subpath so that the next click starts another (`0x13760`).
    ///
    /// Does nothing until the subpath has at least one fixed segment.
    pub fn end_subpath(&mut self) {
        if !self.can_end_subpath() {
            return;
        }
        if self.tool.closed {
            self.close_subpath();
        } else {
            self.elements.pop();
        }
        self.start = None;
    }

    /// Removes the last fixed point, keeping the segment to the pointer (`0x13288`).
    pub fn delete_point(&mut self) {
        match self.start {
            None => self.reopen_last_subpath(),
            // Only the start point is fixed, so the whole subpath goes.
            Some(start) if self.subpath_len() == 2 => {
                self.elements.truncate(start);
                self.start = None;
            }
            Some(_) => {
                self.elements.remove(self.elements.len() - 2);
                self.refit_last();
            }
        }
    }

    /// Completes the path (`0x12f7c`), or returns `None` if it has no segments.
    pub fn finish(mut self) -> Option<PathObject> {
        if self.subpath_len() == 2 {
            self.delete_point();
        }
        self.end_subpath();
        if self.elements.is_empty() {
            return None;
        }
        Some(new_path_object(to_bez_path(&self.elements)))
    }

    /// Elements in the current subpath: the move, fixed segments and the last one.
    fn subpath_len(&self) -> usize {
        self.start.map_or(0, |start| self.elements.len() - start)
    }

    fn convert_last(&mut self) {
        if let Some(last) = self.elements.last_mut()
            && let Some(end) = last.end()
            && last.is_curve() != self.tool.curved
        {
            *last = Element::segment(self.tool.curved, end);
        }
    }

    fn refit_last(&mut self) {
        let last = self.elements.len() - 1;
        fit_thirds(&mut self.elements, last);
        self.smooth_last_node();
    }

    /// Smooths the join between the last two segments, if there are two.
    fn smooth_last_node(&mut self) {
        if self.subpath_len() >= 3 {
            let last = self.elements.len() - 1;
            smooth_node(&mut self.elements, last - 2, last - 1, last);
        }
    }

    /// Brings the last segment back to the start point and closes (`0x12eb4`).
    fn close_subpath(&mut self) {
        let Some(start) = self.start else { return };
        let Some(origin) = self.elements[start].end() else {
            return;
        };
        let last = self.elements.len() - 1;
        match &mut self.elements[last] {
            Element::Line(end) | Element::Curve(_, _, end) => *end = origin,
            Element::Move(_) | Element::Close => return,
        }
        // The control points are only smoothed here, not refitted to the new end.
        smooth_node(&mut self.elements, last - 2, last - 1, last);
        smooth_node(&mut self.elements, last - 1, last, start + 1);
        self.elements.push(Element::Close);
    }

    /// Makes the last segment of a finished subpath follow the pointer (`0x13140`).
    fn reopen_last_subpath(&mut self) {
        let Some(start) = self
            .elements
            .iter()
            .rposition(|e| matches!(e, Element::Move(_)))
        else {
            return;
        };
        if self.elements.last() == Some(&Element::Close) {
            self.elements.pop();
        }
        self.start = Some(start);
        self.convert_last();
        self.pointer_moved(self.pointer);
    }
}

/// A path with the style that `!Draw` starts with: a thin black outline and no fill.
///
/// Use [`PathLook::path_object`] for the style chosen in the Style menu.
pub(crate) fn new_path_object(path: BezPath) -> PathObject {
    PathLook::default().path_object(path)
}

/// Puts a curve's control points a third of the way along its chord (`0x13dc0`).
fn fit_thirds(elements: &mut [Element], index: usize) {
    let Some(from) = elements[index - 1].end() else {
        return;
    };
    if let Element::Curve(c1, c2, to) = &mut elements[index] {
        (*c1, *c2) = thirds(from, *to);
    }
}

/// The control points that make a curve straight.
pub(crate) fn thirds(from: Coord, to: Coord) -> (Coord, Coord) {
    let third = ((to.0 - from.0) / 3, (to.1 - from.1) / 3);
    (
        (from.0 + third.0, from.1 + third.1),
        (to.0 - third.0, to.1 - third.1),
    )
}

/// Smooths the node where segment `mid` meets segment `next` (`0x13d24`).
///
/// Only the control points either side of that node move. A straight segment is
/// left alone and the curve beside it is made to continue its direction.
fn smooth_node(elements: &mut [Element], prev: usize, mid: usize, next: usize) {
    let (Some(a), Some(node), Some(b)) = (
        elements[prev].end(),
        elements[mid].end(),
        elements[next].end(),
    ) else {
        return;
    };
    let (outgoing, incoming) = match (elements[mid].is_curve(), elements[next].is_curve()) {
        (true, true) => (
            Some(curve_handle(a, node, b)),
            Some(curve_handle(b, node, a)),
        ),
        (true, false) => (None, Some(line_handle(b, node, a))),
        (false, true) => (Some(line_handle(a, node, b)), None),
        (false, false) => (None, None),
    };
    if let (Some(handle), Element::Curve(c1, _, _)) = (outgoing, &mut elements[next]) {
        *c1 = handle;
    }
    if let (Some(handle), Element::Curve(_, c2, _)) = (incoming, &mut elements[mid]) {
        *c2 = handle;
    }
}

/// Control point for the `node`-`to` curve when `from`-`node` is a curve too (`0x13ad8`).
///
/// `from` is reflected through the node to the same distance as `to`. The handle
/// is parallel to the line from there to `to`, and a third of `node`-`to` long.
fn curve_handle(from: Coord, node: Coord, to: Coord) -> Coord {
    let (from, node, to) = (point(from), point(node), point(to));
    let before = distance(from, node);
    let after = distance(node, to);
    let mirrored = if before < NEGLIGIBLE {
        Point::new((node.x * 2.0 + to.x) / 3.0, (to.y + node.y * 2.0) / 3.0)
    } else {
        let ratio = after / before;
        Point::new(
            (from.x - node.x) * ratio + node.x,
            (from.y - node.y) * ratio + node.y,
        )
    };
    let span = distance(mirrored, to);
    if span < NEGLIGIBLE {
        return truncate(node);
    }
    let scale = after / (span * 3.0);
    truncate(Point::new(
        (to.x - mirrored.x) * scale + node.x,
        (to.y - mirrored.y) * scale + node.y,
    ))
}

/// Control point for the `node`-`to` curve when `from`-`node` is straight (`0x13c50`).
fn line_handle(from: Coord, node: Coord, to: Coord) -> Coord {
    let (from, node, to) = (point(from), point(node), point(to));
    let line = distance(from, node);
    let curve = distance(node, to);
    if line == 0.0 {
        return truncate(node);
    }
    let scale = curve / (line * 3.0);
    truncate(Point::new(
        (node.x - from.x) * scale + node.x,
        (node.y - from.y) * scale + node.y,
    ))
}

/// Square root of the summed squares, as `!Draw` does it; `hypot` rounds differently.
fn distance(a: Point, b: Point) -> f64 {
    let (dx, dy) = (a.x - b.x, a.y - b.y);
    (dx * dx + dy * dy).sqrt()
}

fn point((x, y): Coord) -> Point {
    Point::new(x.into(), y.into())
}

fn truncate(p: Point) -> Coord {
    (p.x as i32, p.y as i32)
}

fn to_bez_path(elements: &[Element]) -> BezPath {
    let mut path = BezPath::new();
    for element in elements {
        match *element {
            Element::Move(p) => path.move_to(point(p)),
            Element::Line(p) => path.line_to(point(p)),
            Element::Curve(c1, c2, p) => path.curve_to(point(c1), point(c2), point(p)),
            Element::Close => path.close_path(),
        }
    }
    path
}
