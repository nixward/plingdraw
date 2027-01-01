//! Stage 3 Verification Tests:
//! - The Style menu, compared with a session in `!Draw` 1.47
//!
//! `data/draw147_style_before.aff` is `draw147_transform_2.aff` with a text area added.
//! Everything in it was selected, and `!Draw` in RPCEmu saved the other files after each
//! group of changes below.

use kurbo::BezPath;
use plingdraw::clipboard::font_number;
use plingdraw::drawdefs::{CAP_SIZES, DASH_PATTERNS, FONT_SIZES};
use plingdraw::drawfile::*;
use plingdraw::selection::Selection;
use plingdraw::style::{CurrentStyle, PathLook, ShownStyle, StyleChange, change_selection};
use plingdraw::text_entry::TextEntry;
use plingdraw::transform::NoFonts;

const BLUE: DrawColor = DrawColor::from_rgb(0, 0x44, 0x99);
const YELLOW: DrawColor = DrawColor::from_rgb(0xee, 0xee, 0);
const RED: DrawColor = DrawColor::from_rgb(0xdd, 0, 0);

fn before() -> Vec<DrawObject> {
    load(include_bytes!("data/draw147_style_before.aff"))
}

fn load(bytes: &[u8]) -> Vec<DrawObject> {
    DrawDocument::parse(bytes).unwrap().objects
}

fn everything(doc: &[DrawObject]) -> Selection {
    let mut all = Selection::default();
    // The first three are the font table and settings, which cannot be selected.
    (3..doc.len()).for_each(|index| all.add(index));
    all
}

fn dashes(index: usize) -> Option<DashPattern> {
    Some(DashPattern {
        offset: 0,
        elements: DASH_PATTERNS[index].to_vec(),
    })
}

/// Makes the first group of changes, for `draw147_style_1.aff`.
fn step_1(doc: &mut Vec<DrawObject>, current: &mut CurrentStyle) {
    let mut selection = everything(doc);
    let selwyn = font_number(doc, &mut selection, "Selwyn");
    let changes = [
        StyleChange::LinePattern(dashes(3)),
        StyleChange::Join(JoinStyle::Round),
        StyleChange::StartCap(CapStyle::Triangle),
        StyleChange::EndCap(CapStyle::Square),
        StyleChange::Winding(WindingRule::NonZero),
        StyleChange::Font(selwyn),
        StyleChange::FontHeight(FONT_SIZES[1]),
        StyleChange::typed_line_width(3.3),
    ];
    make(doc, &selection, current, &changes);
}

/// Makes the second group of changes, for `draw147_style_2.aff`.
fn step_2(doc: &mut [DrawObject], current: &mut CurrentStyle) {
    let changes = [
        StyleChange::TextColour(RED),
        StyleChange::Background(DrawColor::TRANSPARENT),
        StyleChange::LineColour(BLUE),
        StyleChange::FillColour(YELLOW),
        StyleChange::Font(0),
        StyleChange::FontSize(FONT_SIZES[4]),
        StyleChange::EndCap(CapStyle::Triangle),
        StyleChange::CapWidth(CAP_SIZES[2]),
        StyleChange::typed_cap_height(1.7),
        StyleChange::typed_line_width(3.5),
    ];
    let selection = everything(doc);
    make(doc, &selection, current, &changes);
}

fn make(
    doc: &mut [DrawObject],
    selection: &Selection,
    current: &mut CurrentStyle,
    changes: &[StyleChange],
) {
    for change in changes {
        change_selection(doc, selection, change, &NoFonts);
        current.change(change);
    }
}

/// Everything but the boxes, as there are no real fonts to measure text with here.
fn without_boxes(objects: &[DrawObject]) -> Vec<DrawObject> {
    let none = DrawBBox {
        x0: 0,
        y0: 0,
        x1: 0,
        y1: 0,
    };
    let mut objects = objects.to_vec();
    for object in &mut objects {
        match object {
            DrawObject::Path(path) => path.bbox = none,
            DrawObject::Text(text) => text.bbox = none,
            DrawObject::Group(group) => {
                group.bbox = none;
                group.children = without_boxes(&group.children);
            }
            DrawObject::Raw {
                object_type: 12,
                bbox,
                payload,
            } => {
                *bbox = None;
                payload[..16].fill(0);
            }
            _ => {}
        }
    }
    objects
}

fn for_each_path(objects: &mut [DrawObject], visit: &mut dyn FnMut(&mut PathObject)) {
    for object in objects {
        match object {
            DrawObject::Path(path) => visit(path),
            DrawObject::Group(group) => for_each_path(&mut group.children, visit),
            _ => {}
        }
    }
}

#[test]
fn stage3_style_changes_match_draw() {
    let (mut doc, mut current) = (before(), CurrentStyle::default());
    step_1(&mut doc, &mut current);
    let mut draw = load(include_bytes!("data/draw147_style_1.aff"));
    // 3.3 point is 2112 units, but RPCEmu's extra precision leaves it just below.
    for_each_path(&mut draw, &mut |path| {
        assert_eq!(path.outline_width, 2111);
        path.outline_width = 2112;
    });
    assert_eq!(without_boxes(&doc), without_boxes(&draw));

    step_2(&mut doc, &mut current);
    let draw = load(include_bytes!("data/draw147_style_2.aff"));
    assert_eq!(without_boxes(&doc), without_boxes(&draw));
    // System font text does not need the fonts to be measured.
    let text = |doc: &[DrawObject]| doc[6].clone();
    assert!(matches!(text(&doc), DrawObject::Text(_)));
    assert_eq!(text(&doc), text(&draw));
}

/// In the session, a rectangle and some text were drawn after the changes to the selection.
#[test]
fn stage3_new_objects_get_the_last_style_chosen_like_draw() {
    let (mut doc, mut current) = (before(), CurrentStyle::default());
    step_1(&mut doc, &mut current);
    step_2(&mut doc, &mut current);
    let draw = load(include_bytes!("data/draw147_style_3.aff"));
    let [.., DrawObject::Path(rectangle), DrawObject::Text(text)] = &draw[..] else {
        panic!("the last objects should be the rectangle and the text");
    };

    assert_eq!(current.path, PathLook::of(rectangle));
    let drawn = current.path.path_object(rectangle.path.clone());
    assert_eq!(PathLook::of(&drawn), current.path);

    let mut entry = TextEntry::new(current.text);
    entry.click((text.baseline_x, text.baseline_y), &NoFonts);
    "new".chars().for_each(|c| assert!(entry.type_char(c)));
    assert_eq!(entry.finish(&NoFonts).as_ref(), Some(text));
}

/// `!Draw` was tried with a line width of 1000 and a font size of 0.5, which it ignored.
#[test]
fn stage3_typed_styles_are_brought_into_range() {
    for (points, units) in [
        (0.0, 0),
        (-1.0, 0),
        (999.99, 639_993),
        (1000.0, 639_999),
        (f64::INFINITY, 639_999),
    ] {
        let change = StyleChange::typed_line_width(points);
        assert_eq!(change, StyleChange::LineWidth(units), "{points}");
    }
    for (points, units) in [(0.5, 640), (1.0, 640), (1000.0, 639_999)] {
        let (size, height) = (
            StyleChange::typed_font_size(points),
            StyleChange::typed_font_height(points),
        );
        assert_eq!(size, StyleChange::FontSize(units), "{points}");
        assert_eq!(height, StyleChange::FontHeight(units), "{points}");
    }
    for (multiple, size) in [(-1.0, 0), (15.99, 255), (16.0, 255)] {
        let (width, height) = (
            StyleChange::typed_cap_width(multiple),
            StyleChange::typed_cap_height(multiple),
        );
        assert_eq!(width, StyleChange::CapWidth(size), "{multiple}");
        assert_eq!(height, StyleChange::CapHeight(size), "{multiple}");
    }
}

#[test]
fn stage3_style_menu_shows_the_last_object_of_each_kind() {
    let doc = before();
    let select = |indices: &[usize]| {
        let mut selection = Selection::default();
        indices.iter().for_each(|&index| selection.add(index));
        ShownStyle::of_selection(&doc, &selection)
    };
    // With nothing selected, the whole menu is greyed out.
    assert_eq!(select(&[]), ShownStyle::default());

    let path = select(&[3]);
    assert_eq!(path.path.unwrap().outline_width, 2560);
    assert_eq!((path.font, path.text_colours), (None, None));

    // The path and system font text in the group come after the others.
    let all = select(&[3, 4, 5, 6, 7, 8, 9]);
    assert_eq!(all.path.unwrap().outline_width, 640);
    assert_eq!(all.font, Some((0, (0x23f3, 0x1922))));
    assert_eq!(all.text_colours, Some((DrawColor::BLACK, DrawColor::WHITE)));

    // From the code only: text areas have colours but no font.
    let area = select(&[9]);
    assert_eq!((area.path, area.font), (None, None));
    assert!(area.text_colours.is_some());
}

#[test]
fn stage3_style_changes_leave_other_objects_alone() {
    let mut doc = before();
    let original = doc.clone();
    let mut selection = Selection::default();
    selection.add(4);
    change_selection(
        &mut doc,
        &selection,
        &StyleChange::LineColour(BLUE),
        &NoFonts,
    );
    for (index, (after, before)) in doc.iter().zip(&original).enumerate() {
        assert_eq!(after == before, index != 4, "object {index}");
    }
}

#[test]
fn stage3_new_paths_start_thin_and_black() {
    let mut path = BezPath::new();
    path.move_to((0.0, 0.0));
    path.line_to((1000.0, 500.0));
    let object = CurrentStyle::default().path.path_object(path);
    assert_eq!(
        (object.outline, object.outline_width),
        (DrawColor::BLACK, 0)
    );
    assert!(object.fill.is_transparent());
    let bbox = object.bbox;
    assert_eq!((bbox.x0, bbox.y0, bbox.x1, bbox.y1), (0, 0, 1000, 500));
}
