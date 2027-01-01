//! Click and drag selection, ported from `!Draw` 1.47.
//!
//! Objects are picked by bounding box, never by outline. A selected object also
//! has a rotate handle at its top right and a stretch handle at its bottom right.

use crate::drawfile::{DRAW_UNITS_PER_OS_UNIT, DrawBBox, DrawObject, TAGGED, tagged_contents};
use crate::path_entry::Coord;

/// Width and height of the rotate and stretch handles, in OS units (`0x2033c`).
pub(crate) const HANDLE_SIZE: f64 = 16.0;

/// A RISC OS pixel is 2 OS units wide and high, which is 512 Draw units at 1:1.
const PIXEL: i32 = 512;

/// Screen properties that affect what a click hits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitScale {
    pub zoom: f64,
    /// Width and height of a screen pixel in Draw units at 1:1.
    pub pixel: (i32, i32),
}

impl HitScale {
    /// For a screen with square pixels.
    pub fn new(zoom: f64) -> Self {
        Self {
            zoom,
            pixel: (PIXEL, PIXEL),
        }
    }

    /// Handles stay the same size on screen, so they shrink in Draw units when zoomed in.
    pub(crate) fn handle_size(self) -> i32 {
        (HANDLE_SIZE * DRAW_UNITS_PER_OS_UNIT / self.zoom) as i32
    }
}

/// The part of a selected object under the pointer, and what dragging it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// Anywhere in the bounding box: moves the selection.
    Body,
    Rotate,
    Stretch,
}

/// What a drag in select mode does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drag {
    /// Moves, rotates or stretches the selection, using this object's part.
    Transform { object: usize, part: Part },
    /// Pulls out a box; pass its corners to [`Selection::add_in_box`].
    Box,
}

/// Which objects a selection box picks up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxRule {
    /// Any object the box overlaps or touches.
    Touching,
    /// Only objects entirely inside; `!Draw` uses this when Shift is held.
    Enclosed,
}

/// Selected top-level objects, by index into the document, lowest first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    objects: Vec<usize>,
}

impl Selection {
    pub fn objects(&self) -> &[usize] {
        &self.objects
    }

    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }

    pub fn contains(&self, object: usize) -> bool {
        self.objects.binary_search(&object).is_ok()
    }

    pub fn clear(&mut self) {
        self.objects.clear();
    }

    pub fn add(&mut self, object: usize) {
        if let Err(at) = self.objects.binary_search(&object) {
            self.objects.insert(at, object);
        }
    }

    pub fn remove(&mut self, object: usize) {
        if let Ok(at) = self.objects.binary_search(&object) {
            self.objects.remove(at);
        }
    }

    /// Finds the topmost selected object with its box or a handle at `at` (`0x2033c`).
    pub fn hit(&self, doc: &[DrawObject], at: Coord, scale: HitScale) -> Option<(usize, Part)> {
        self.objects.iter().rev().find_map(|&index| {
            let object = doc.get(index)?;
            part_at(object, at, scale).map(|part| (index, part))
        })
    }

    /// SELECT click: selects only the topmost object, or nothing (`0x20a3c`).
    ///
    /// A click on something already selected changes nothing, so that a drag
    /// starting there can act on the whole selection.
    ///
    /// Like the other clicks, this returns whether the selection changed, which is an undo
    /// step. `!Draw` starts one even if nothing was selected before or after: see
    /// `docs/fixes.md`.
    pub fn click(&mut self, doc: &[DrawObject], at: Coord, scale: HitScale) -> bool {
        if self.hit(doc, at, scale).is_some() {
            return false;
        }
        let was_empty = self.is_empty();
        self.clear();
        if let Some(object) = topmost_at(doc, at, scale) {
            self.add(object);
        }
        !(was_empty && self.is_empty())
    }

    /// ADJUST click: adds an object, or removes one already selected (`0x20d44`).
    pub fn adjust_click(&mut self, doc: &[DrawObject], at: Coord, scale: HitScale) -> bool {
        match self.hit(doc, at, scale) {
            Some((object, Part::Body)) => self.remove(object),
            Some((_, Part::Rotate | Part::Stretch)) => return false,
            None => match topmost_at(doc, at, scale) {
                Some(object) => self.add(object),
                None => return false,
            },
        }
        true
    }

    /// SELECT double-click: moves on to the next object down (`0x20ad4`).
    ///
    /// The Wimp reports a click first, so the object under the pointer is
    /// normally selected by now. Other selected objects are left alone.
    pub fn double_click(&mut self, doc: &[DrawObject], at: Coord, scale: HitScale) -> bool {
        if let Some((object, _)) = self.hit(doc, at, scale)
            && let Some(below) = next_below(doc, object, at, scale)
            && below != object
        {
            self.remove(object);
            self.add(below);
            return true;
        }
        false
    }

    /// Decides what a SELECT drag from `at` does (`0x20b68`).
    pub fn drag(&self, doc: &[DrawObject], at: Coord, scale: HitScale) -> Drag {
        match self.hit(doc, at, scale) {
            Some((object, part)) => Drag::Transform { object, part },
            None => Drag::Box,
        }
    }

    /// Whether an ADJUST drag from `at` pulls out a box (`0x20dec`).
    ///
    /// It needs a selection to add to, and does nothing on a selected object.
    pub fn adjust_drag(&self, doc: &[DrawObject], at: Coord, scale: HitScale) -> bool {
        !self.is_empty() && self.hit(doc, at, scale).is_none()
    }

    /// Adds the objects picked up by a box between two corners (`0x20e94`).
    ///
    /// This never removes objects, even for an ADJUST drag.
    pub fn add_in_box(&mut self, doc: &[DrawObject], from: Coord, to: Coord, rule: BoxRule) {
        let area = DrawBBox {
            x0: from.0.min(to.0),
            y0: from.1.min(to.1),
            x1: from.0.max(to.0),
            y1: from.1.max(to.1),
        };
        for (index, object) in doc.iter().enumerate() {
            let picked = selectable_bbox(object).is_some_and(|bbox| match rule {
                BoxRule::Touching => touches(bbox, area),
                BoxRule::Enclosed => encloses(area, bbox),
            });
            if picked {
                self.add(index);
            }
        }
    }
}

/// The topmost object whose bounding box contains `at` (`0x1f290`).
pub fn topmost_at(doc: &[DrawObject], at: Coord, scale: HitScale) -> Option<usize> {
    (0..doc.len())
        .rev()
        .find(|&index| body_contains(&doc[index], at, scale))
}

/// The next object below `current` at `at`, wrapping round to the topmost (`0x1f15c`).
fn next_below(doc: &[DrawObject], current: usize, at: Coord, scale: HitScale) -> Option<usize> {
    topmost_at(&doc[..current], at, scale).or_else(|| topmost_at(doc, at, scale))
}

fn body_contains(object: &DrawObject, at: Coord, scale: HitScale) -> bool {
    selectable_bbox(object).is_some_and(|bbox| contains(widen(bbox, scale.pixel), at))
}

/// Tests the box, then the handles, of one selected object.
fn part_at(object: &DrawObject, at: Coord, scale: HitScale) -> Option<Part> {
    let bbox = widen(selectable_bbox(object)?, scale.pixel);
    if contains(bbox, at) {
        return Some(Part::Body);
    }
    let size = scale.handle_size();
    let (x, y) = at;
    if !(bbox.x1..=bbox.x1 + size).contains(&x) {
        return None;
    }
    if (bbox.y1..=bbox.y1 + size).contains(&y) && can_rotate(object) {
        return Some(Part::Rotate);
    }
    (bbox.y0 - size..=bbox.y0)
        .contains(&y)
        .then_some(Part::Stretch)
}

/// Bounding box of an object that can be selected (`0x1f15c`, `0xcc80`).
///
/// A tagged object is picked by the object inside it.
pub(crate) fn selectable_bbox(object: &DrawObject) -> Option<DrawBBox> {
    match object {
        DrawObject::FontTable(_) | DrawObject::Options(_) => None,
        DrawObject::Text(o) => Some(o.bbox),
        DrawObject::Path(o) => Some(o.bbox),
        DrawObject::Group(o) => Some(o.bbox),
        DrawObject::Raw {
            object_type: 7,
            payload,
            ..
        } => {
            // Payload: box (16), tag (4), then the inner type, size and box.
            let bytes = payload.get(28..44)?;
            let word = |i: usize| i32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
            Some(DrawBBox {
                x0: word(0),
                y0: word(4),
                x1: word(8),
                y1: word(12),
            })
        }
        DrawObject::Raw {
            object_type: 1 | 2 | 5 | 6 | 9 | 10 | 12 | 13 | 16,
            bbox,
            ..
        } => *bbox,
        DrawObject::Raw { .. } => None,
    }
}

/// Whether an object has a rotate handle (`0x1f360`).
pub(crate) fn can_rotate(object: &DrawObject) -> bool {
    match object {
        // Font 0 is the system font, which has no rotated form.
        DrawObject::Text(text) => text.font_id != 0,
        DrawObject::Path(_) => true,
        DrawObject::Group(group) => group.children.iter().any(can_rotate),
        // `!Draw` has no handle for these: see `docs/fixes.md`.
        DrawObject::Raw {
            object_type: TAGGED,
            payload,
            ..
        } => tagged_contents(payload).as_ref().is_some_and(can_rotate),
        DrawObject::Raw { object_type, .. } => matches!(object_type, 2 | 5 | 12..=16),
        DrawObject::FontTable(_) | DrawObject::Options(_) => false,
    }
}

/// Widens a box under a pixel across, so that thin objects can be hit (`0x1e810`).
fn widen(mut bbox: DrawBBox, pixel: (i32, i32)) -> DrawBBox {
    widen_axis(&mut bbox.x0, &mut bbox.x1, pixel.0);
    widen_axis(&mut bbox.y0, &mut bbox.y1, pixel.1);
    bbox
}

fn widen_axis(low: &mut i32, high: &mut i32, pixel: i32) {
    if *high - *low < pixel {
        *low -= pixel;
    }
    // Reached by an empty extent widened above, or one exactly a pixel across.
    if *high - *low == pixel {
        *high += pixel;
    }
}

pub(crate) fn contains(bbox: DrawBBox, (x, y): Coord) -> bool {
    (bbox.x0..=bbox.x1).contains(&x) && (bbox.y0..=bbox.y1).contains(&y)
}

pub(crate) fn touches(a: DrawBBox, b: DrawBBox) -> bool {
    a.x0 <= b.x1 && b.x0 <= a.x1 && a.y0 <= b.y1 && b.y0 <= a.y1
}

fn encloses(outer: DrawBBox, inner: DrawBBox) -> bool {
    outer.x0 <= inner.x0 && outer.y0 <= inner.y0 && inner.x1 <= outer.x1 && inner.y1 <= outer.y1
}
