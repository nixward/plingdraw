//! Convert to path in the Select menu, ported from `!Draw` 1.47: turns text into the
//! outlines of its letters.

use crate::drawfile::{
    DrawBBox, DrawColor, DrawObject, GroupObject, PathObject, PathStyle, WindingRule,
    decode_latin1, read_u32,
};
use crate::selection::Selection;
use crate::transform::{
    FontMetrics, TRANSFORMED_TEXT, affine, field, path_bbox, point, read_coord, text_matrix,
    text_string, update_bbox,
};
use kurbo::{Affine, BezPath, PathEl, Point, QuadBez};

/// Whether Convert to path can be chosen (`0x18fa4`).
///
/// It needs a group, whatever is in it, or text that is not in the system font.
pub fn can_convert(doc: &[DrawObject], selection: &Selection) -> bool {
    let mut selected = selection.objects().iter().filter_map(|&i| doc.get(i));
    selected.any(|object| match object {
        DrawObject::Group(_) => true,
        DrawObject::Text(text) => text.font_id != 0,
        DrawObject::Raw {
            object_type: TRANSFORMED_TEXT,
            payload,
            ..
        } => payload
            .get(field::TEXT_FONT)
            .is_some_and(|&font_id| font_id != 0),
        _ => false,
    })
}

/// Converts the selected text to paths, including any in groups (`0x23b90`).
///
/// Text becomes a group with a path for each letter, or just the path if there is only
/// one. It stays selected. System font text and text areas do not change.
///
/// Text in a missing font does not change either, although `!Draw` deletes it: see
/// `docs/fixes.md`.
pub fn convert_to_path(doc: &mut [DrawObject], selection: &Selection, fonts: &dyn FontMetrics) {
    for &index in selection.objects() {
        if let Some(object) = doc.get_mut(index) {
            convert(object, fonts);
            update_bbox(object, fonts);
        }
    }
}

/// Converts one object and anything inside it (`0x23970`).
fn convert(object: &mut DrawObject, fonts: &dyn FontMetrics) {
    let converted = match object {
        DrawObject::Group(group) => {
            for child in &mut group.children {
                convert(child, fonts);
            }
            None
        }
        DrawObject::Text(text) if text.font_id != 0 => {
            let baseline = point((text.baseline_x, text.baseline_y));
            let size = (text.font_size_x, text.font_size_y);
            let at = Affine::translate(baseline.to_vec2());
            fonts
                .outlines(text.font_id, size, at, &text.text)
                .map(|letters| outlined(letters, text.fill, text.bbox))
        }
        DrawObject::Raw {
            object_type: TRANSFORMED_TEXT,
            bbox: Some(bbox),
            payload,
        } if payload.len() >= field::TEXT_STRING && payload[field::TEXT_FONT] != 0 => {
            let size = read_coord(payload, field::TEXT_SIZE);
            let at = affine(text_matrix(payload));
            let text = decode_latin1(text_string(payload));
            let fill = DrawColor(read_u32(payload, field::TEXT_FILL));
            fonts
                .outlines(payload[field::TEXT_FONT], size, at, &text)
                .map(|letters| outlined(letters, fill, *bbox))
        }
        _ => None,
    };
    if let Some(converted) = converted {
        *object = converted;
    }
}

/// Makes the object that replaces a text object (`0x236e4`).
///
/// Text with no ink, such as spaces, becomes an empty group that keeps `text_bbox`.
fn outlined(letters: Vec<BezPath>, fill: DrawColor, text_bbox: DrawBBox) -> DrawObject {
    let mut paths: Vec<_> = letters
        .into_iter()
        .filter(|letter| !letter.is_empty())
        .map(|letter| letter_path(letter, fill))
        .collect();
    if paths.len() == 1 {
        return paths.remove(0);
    }
    DrawObject::Group(GroupObject {
        bbox: text_bbox,
        name: GroupObject::UNNAMED,
        children: paths,
    })
}

/// A letter, with the style the Font Manager gives it.
fn letter_path(letter: BezPath, fill: DrawColor) -> DrawObject {
    let mut path = PathObject {
        bbox: DrawBBox {
            x0: 0,
            y0: 0,
            x1: 0,
            y1: 0,
        },
        fill,
        outline: DrawColor::TRANSPARENT,
        outline_width: 0,
        style: PathStyle {
            winding: WindingRule::EvenOdd,
            ..PathStyle::default()
        },
        path: storable(letter),
    };
    path.bbox = path_bbox(&path);
    DrawObject::Path(path)
}

/// Makes a path that a DrawFile can hold: whole units, and only cubic curves.
///
/// TrueType fonts have quadratic curves, which have exact cubic equivalents.
fn storable(path: BezPath) -> BezPath {
    let (mut start, mut last) = (Point::ORIGIN, Point::ORIGIN);
    let mut stored = BezPath::new();
    for element in path {
        match element {
            PathEl::MoveTo(p) => {
                stored.move_to(p.round());
                start = p;
            }
            PathEl::LineTo(p) => stored.line_to(p.round()),
            PathEl::QuadTo(c, p) => {
                let curve = QuadBez::new(last, c, p).raise();
                stored.curve_to(curve.p1.round(), curve.p2.round(), p.round());
            }
            PathEl::CurveTo(c1, c2, p) => stored.curve_to(c1.round(), c2.round(), p.round()),
            PathEl::ClosePath => stored.close_path(),
        }
        last = element.end_point().unwrap_or(start);
    }
    stored
}
