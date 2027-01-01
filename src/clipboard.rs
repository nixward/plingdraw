//! Cut, Copy and Paste in the Select menu, ported from `!Draw` 1.47.
//!
//! The clipboard holds a whole drawing, with the fonts its text uses. `!Draw` shares it
//! with other programs as a DrawFile, which [`DrawDocument::to_bytes`] and
//! [`DrawDocument::parse`] convert to and from.

use crate::arrange::{insert_selected, take};
use crate::drawfile::{
    DRAW_MAJOR_VERSION, DrawDocument, DrawObject, FontEntry, edit_tagged_contents,
};
use crate::object_type::{TAGGED, TRANSFORMED_TEXT, VIEW_SETTINGS};
use crate::path_entry::Coord;
use crate::selection::{Selection, selectable_bbox};
use crate::transform::{field, translate, union};
use std::collections::BTreeSet;

/// Copies the selection, for the clipboard (`0x15fa8`, `0x15e08`).
///
/// `None` means nothing is selected, and the clipboard should keep what it has.
pub fn copy(doc: &[DrawObject], selection: &Selection) -> Option<DrawDocument> {
    let selected = selection.objects().iter().filter_map(|&i| doc.get(i));
    let mut objects: Vec<_> = selected.cloned().collect();
    let bbox = union(objects.iter().filter_map(selectable_bbox))?;

    let mut used = BTreeSet::new();
    for_each_font(&mut objects, &mut |font_id| {
        used.insert(*font_id);
    });
    let fonts = font_table(doc).into_iter().flatten();
    let fonts: Vec<_> = fonts.filter(|f| used.contains(&f.id)).cloned().collect();
    if !fonts.is_empty() {
        objects.insert(0, DrawObject::FontTable(fonts));
    }
    Some(DrawDocument {
        major_version: DRAW_MAJOR_VERSION,
        minor_version: 0,
        creator: *b"Draw        ",
        bbox,
        objects,
    })
}

/// Copies the selection, then removes it from the drawing (`0x19320`).
pub fn cut(doc: &mut Vec<DrawObject>, selection: &mut Selection) -> Option<DrawDocument> {
    let copied = copy(doc, selection)?;
    take(doc, selection);
    Some(copied)
}

/// Pastes a drawing at the front, and selects what was pasted (`0x2b398`).
///
/// It replaces the selection, with its bottom left where the selection's was. If nothing
/// is selected, its bottom left goes at `pointer`, which must already be snapped if the
/// grid is locked. If that leaves no other objects in the drawing, it goes where it was
/// copied from.
///
/// `!Draw` also abandons any path or text being entered, but does not change tool.
pub fn paste(
    doc: &mut Vec<DrawObject>,
    selection: &mut Selection,
    clipboard: &DrawDocument,
    pointer: Coord,
) {
    let objects = objects_to_paste(clipboard, |name| font_number(doc, selection, name));
    paste_objects(doc, selection, objects, pointer);
}

/// The objects that [`paste`] adds. `number` finds the number of a font by its name.
pub(crate) fn objects_to_paste(
    clipboard: &DrawDocument,
    number: impl FnMut(&str) -> u8,
) -> Vec<DrawObject> {
    let objects = clipboard.objects.iter().filter(is_pasted);
    let mut objects: Vec<_> = objects.cloned().collect();
    renumber_fonts(&mut objects, &clipboard.objects, number);
    objects
}

/// The rest of [`paste`], once the fonts have their numbers in this drawing.
pub(crate) fn paste_objects(
    doc: &mut Vec<DrawObject>,
    selection: &mut Selection,
    objects: Vec<DrawObject>,
    pointer: Coord,
) {
    if objects.is_empty() {
        return;
    }
    let replaced = selection.objects().iter().filter_map(|&i| doc.get(i));
    let to = union(replaced.filter_map(selectable_bbox)).map_or(pointer, |b| (b.x0, b.y0));
    take(doc, selection);
    let move_there = doc.iter().any(|object| selectable_bbox(object).is_some());

    let from = union(objects.iter().filter_map(selectable_bbox));
    insert_selected(doc, selection, doc.len(), objects);
    if let Some(from) = from
        && move_there
    {
        // Only a damaged file has boxes that are too far apart for this.
        let by = (to.0.saturating_sub(from.x0), to.1.saturating_sub(from.y0));
        translate(doc, selection, by);
    }
}

/// Changes the font numbers of objects from another drawing to those of this one (`0x1408c`).
///
/// `number` finds the number of a font by its name. It is only called for fonts that are used.
pub(crate) fn renumber_fonts(
    objects: &mut [DrawObject],
    from: &[DrawObject],
    mut number: impl FnMut(&str) -> u8,
) {
    if let Some(fonts) = font_table(from) {
        for_each_font(objects, &mut |font_id| {
            let name = fonts.iter().find(|f| f.id == *font_id).map(|f| &f.name);
            // As in `!Draw`, a number that is not in the table becomes the system font.
            *font_id = name.map_or(0, |name| number(name));
        });
    }
}

/// Leaves out a drawing's font table and settings (`0x14194`, `0x146b4`).
pub(crate) fn is_pasted(object: &&DrawObject) -> bool {
    !matches!(
        object,
        DrawObject::FontTable(_)
            | DrawObject::Options(_)
            | DrawObject::Raw {
                object_type: VIEW_SETTINGS,
                ..
            }
    )
}

fn font_table(objects: &[DrawObject]) -> Option<&Vec<FontEntry>> {
    objects.iter().find_map(|object| match object {
        DrawObject::FontTable(fonts) => Some(fonts),
        _ => None,
    })
}

/// The drawing's number for a font, which is added if it is new (`0x19c6c`).
///
/// Returns 0, the system font, when all 255 numbers are taken.
pub fn font_number(doc: &mut Vec<DrawObject>, selection: &mut Selection, name: &str) -> u8 {
    let fonts = font_table(doc).map_or(&[][..], Vec::as_slice);
    if let Some(font) = fonts.iter().find(|f| f.name.eq_ignore_ascii_case(name)) {
        return font.id;
    }
    let Some(id) = (1..=u8::MAX).find(|&id| fonts.iter().all(|f| f.id != id)) else {
        return 0;
    };
    let entry = FontEntry {
        id,
        name: name.to_owned(),
    };
    let table = doc.iter_mut().find_map(|object| match object {
        DrawObject::FontTable(fonts) => Some(fonts),
        _ => None,
    });
    match table {
        Some(fonts) => fonts.push(entry),
        None => {
            // A font table must come before the text that uses it.
            doc.insert(0, DrawObject::FontTable(vec![entry]));
            let moved: Vec<_> = selection.objects().iter().map(|index| index + 1).collect();
            selection.clear();
            moved.into_iter().for_each(|index| selection.add(index));
        }
    }
    id
}

/// Visits the font number of each text object, including those in groups (`0x14008`).
///
/// `!Draw` leaves out text in tagged objects: see `docs/fixes.md`. A text area names its own
/// fonts.
pub(crate) fn for_each_font(objects: &mut [DrawObject], visit: &mut dyn FnMut(&mut u8)) {
    for object in objects {
        match object {
            DrawObject::Text(text) => visit(&mut text.font_id),
            DrawObject::Group(group) => for_each_font(&mut group.children, visit),
            DrawObject::Raw {
                object_type: TRANSFORMED_TEXT,
                payload,
                ..
            } => {
                if let Some(font_id) = payload.get_mut(field::TEXT_FONT) {
                    visit(font_id);
                }
            }
            DrawObject::Raw {
                object_type: TAGGED,
                payload,
                ..
            } => edit_tagged_contents(payload, |object| {
                for_each_font(std::slice::from_mut(object), visit);
            }),
            _ => {}
        }
    }
}
