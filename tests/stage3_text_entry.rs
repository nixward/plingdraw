//! Stage 3 Verification Tests:
//! - The text tool and text edit dialog, replaying a session in `!Draw` 1.47
//!
//! `!Draw` running in RPCEmu saved `data/draw147_text_entry_1.aff` part-way through
//! the actions replayed below, and `_2.aff` at the end. One screen pixel is 512 Draw
//! units.

use kurbo::{Affine, Rect};
use plingdraw::drawfile::{DrawBBox, DrawColor, DrawDocument, DrawObject, TextObject};
use plingdraw::path_entry::Coord;
use plingdraw::selection::Selection;
use plingdraw::text_entry::{MAX_EDITED_LEN, TextEntry, TextStyle, edit_text, editable_text};
use plingdraw::transform::{FontMetrics, NoFonts, TextFlags};

const TRANSFORMED_TEXT: u32 = 12;

/// Converts a pointer position in the reference session to Draw units.
fn px(x: i32, y: i32) -> Coord {
    ((x - 49) * 512, (908 - y) * 512)
}

fn type_text(tool: &mut TextEntry, text: &str) {
    for c in text.chars() {
        assert!(tool.type_char(c), "{c:?}");
    }
}

fn texts(objects: Vec<DrawObject>) -> Vec<TextObject> {
    let texts = objects.into_iter().filter_map(|object| match object {
        DrawObject::Text(text) => Some(text),
        _ => None,
    });
    texts.collect()
}

fn reference(bytes: &[u8]) -> Vec<TextObject> {
    texts(DrawDocument::parse(bytes).unwrap().objects)
}

/// Trinity.Medium as the RISC OS Font Manager measured it for the session.
struct Trinity;

impl FontMetrics for Trinity {
    /// Boxes from the reference file, relative to the baseline.
    fn text_box(
        &self,
        font: u8,
        _: (i32, i32),
        at: Affine,
        _: TextFlags,
        text: &str,
    ) -> Option<Rect> {
        assert_eq!(font, 1);
        let ink = match text {
            "Agp" => Rect::new(65.0, -1785.0, 6944.0, 5536.0),
            "two" => Rect::new(57.0, -81.0, 6035.0, 4750.0),
            "three" => Rect::new(179.0, -128.0, 25305.0, 8729.0),
            "four" => Rect::new(256.0, -128.0, 21388.0, 8729.0),
            _ => return None,
        };
        Some(at.transform_rect_bbox(ink))
    }

    fn line_height(&self, font: u8, size: (i32, i32)) -> Option<i32> {
        assert_eq!(font, 1);
        match size {
            (4096, 8192) => Some(38 * 256),
            (12_800, 12_800) => Some(60 * 256),
            _ => None,
        }
    }
}

#[test]
fn stage3_text_session_matches_draw() {
    let mut doc = Vec::new();
    let mut tool = TextEntry::default();
    let mut add = |object: Option<TextObject>| doc.extend(object.map(DrawObject::Text));

    add(tool.click(px(80, 640), &NoFonts));
    type_text(&mut tool, "hello");
    add(tool.click(px(80, 660), &NoFonts));
    type_text(&mut tool, "abc");
    tool.delete_char();
    add(tool.new_line(&NoFonts));
    type_text(&mut tool, "next");
    add(tool.new_line(&NoFonts));
    add(tool.new_line(&NoFonts));
    type_text(&mut tool, "gap");
    tool.cancel();
    assert!(!tool.type_char('z'));
    // A double-click completes the line at the first click, then abandons a new one.
    add(tool.click(px(80, 760), &NoFonts));
    type_text(&mut tool, "dbl");
    add(tool.click(px(200, 760), &NoFonts));
    add(tool.finish(&NoFonts));
    // One more Delete than there are characters.
    add(tool.click(px(80, 780), &NoFonts));
    type_text(&mut tool, "abc");
    (0..4).for_each(|_| tool.delete_char());
    type_text(&mut tool, "x");
    // ADJUST click.
    add(tool.finish(&NoFonts));
    add(tool.click(px(80, 800), &NoFonts));
    type_text(&mut tool, "ret");
    // Changing to select mode.
    add(tool.finish(&NoFonts));

    let first = reference(include_bytes!("data/draw147_text_entry_1.aff"));
    assert_eq!(texts(doc.clone()), first);

    // Edit "x", then delete "dbl" by leaving it empty.
    let mut selection = Selection::default();
    selection.add(4);
    assert!(edit_text(&mut doc, &mut selection, "xyZzy", &NoFonts));
    assert_eq!(selection.objects(), [4]);
    selection.clear();
    selection.add(3);
    assert!(edit_text(&mut doc, &mut selection, "", &NoFonts));
    assert!(selection.is_empty());

    // An outline font, which gets larger while the third line is being typed.
    let trinity = TextStyle {
        font_id: 1,
        ..TextStyle::default()
    };
    tool.set_style(trinity);
    let mut add = |object: Option<TextObject>| doc.extend(object.map(DrawObject::Text));
    add(tool.click(px(250, 640), &Trinity));
    type_text(&mut tool, "Agp");
    add(tool.new_line(&Trinity));
    type_text(&mut tool, "two");
    add(tool.new_line(&Trinity));
    type_text(&mut tool, "three");
    tool.set_style(TextStyle {
        font_size: (12_800, 12_800),
        ..trinity
    });
    add(tool.new_line(&Trinity));
    type_text(&mut tool, "four");
    add(tool.new_line(&Trinity));
    add(tool.finish(&Trinity));

    let second = reference(include_bytes!("data/draw147_text_entry_2.aff"));
    assert_eq!(texts(doc), second);
}

#[test]
fn stage3_text_needs_a_caret_and_storable_characters() {
    let mut tool = TextEntry::default();
    assert!(tool.is_empty() && !tool.type_char('a'));
    tool.delete_char();
    assert!(tool.new_line(&NoFonts).is_none() && tool.finish(&NoFonts).is_none());
    assert!(tool.is_empty() && tool.preview(&NoFonts).is_none());

    tool.click((100, 200), &NoFonts);
    for c in ['\n', '\u{1f}', '\u{7f}', 'ā', '€'] {
        assert!(!tool.type_char(c), "{c:?}");
    }
    type_text(&mut tool, " ~\u{8b}é\u{ff}");
    let preview = tool.preview(&NoFonts).unwrap();
    assert_eq!((preview.baseline_x, preview.baseline_y), (100, 200));
    assert_eq!(tool.finish(&NoFonts).unwrap(), preview);
    assert_eq!(preview.text, " ~\u{8b}é\u{ff}");
}

#[test]
fn stage3_missing_fonts_use_the_font_size_for_line_spacing() {
    let mut tool = TextEntry::new(TextStyle {
        font_id: 3,
        font_size: (5000, 6000),
        ..TextStyle::default()
    });
    tool.click((0, 0), &NoFonts);
    tool.new_line(&NoFonts);
    assert_eq!(tool.preview(&NoFonts).unwrap().baseline_y, -6000);
}

fn selected(objects: &[usize]) -> Selection {
    let mut selection = Selection::default();
    objects.iter().for_each(|&index| selection.add(index));
    selection
}

/// Transformed text twice its normal size, saying "old" in the system font.
fn transformed_text() -> DrawObject {
    let mut payload = Vec::new();
    let one = 1 << 17;
    for word in [
        0, 0, 0, 0, one, 0, 0, one, 0, 0, 0, 0, -256, 0, 640, 640, 1000, 2000,
    ] {
        payload.extend(i32::to_le_bytes(word));
    }
    payload.extend(b"old\0");
    DrawObject::Raw {
        object_type: TRANSFORMED_TEXT,
        bbox: None,
        payload: payload.into(),
    }
}

#[test]
fn stage3_edit_replaces_transformed_text_and_keeps_it_aligned() {
    for (new, stored) in [
        ("abc", &b"abc\0"[..]),
        ("abcd", b"abcd\0\0\0\0"),
        ("caf\u{e9}\n!", b"caf\xe9!\0\0\0"),
    ] {
        let mut doc = vec![transformed_text()];
        assert!(edit_text(&mut doc, &mut selected(&[0]), new, &NoFonts));
        let DrawObject::Raw { payload, .. } = &doc[0] else {
            panic!("the type should not change");
        };
        assert_eq!(&payload[72..], stored, "{new}");
        // Only the box and the string change.
        let DrawObject::Raw { payload: old, .. } = transformed_text() else {
            unreachable!();
        };
        assert_eq!(payload[16..72], old[16..72]);
        assert_ne!(payload[..16], old[..16]);
    }
}

#[test]
fn stage3_edit_needs_a_single_text_object() {
    let mut tool = TextEntry::default();
    tool.click((0, 0), &NoFonts);
    type_text(&mut tool, "text");
    let text = DrawObject::Text(tool.finish(&NoFonts).unwrap());
    let sprite = DrawObject::Raw {
        object_type: 5,
        bbox: None,
        payload: vec![0; 60].into(),
    };
    let mut doc = vec![text.clone(), sprite, text];
    let before = doc.clone();
    for objects in [&[][..], &[1], &[0, 2], &[9]] {
        let mut selection = selected(objects);
        assert_eq!(editable_text(&doc, &selection), None);
        assert!(!edit_text(&mut doc, &mut selection, "", &NoFonts));
        assert_eq!(doc, before);
    }

    let mut selection = selected(&[2]);
    let long = "m".repeat(MAX_EDITED_LEN + 1);
    assert!(edit_text(&mut doc, &mut selection, &long, &NoFonts));
    let [.., DrawObject::Text(edited)] = &doc[..] else {
        panic!("expected text");
    };
    assert_eq!(edited.text.len(), MAX_EDITED_LEN);
    let width = MAX_EDITED_LEN as i32 * 4096;
    assert_eq!(
        edited.bbox,
        DrawBBox {
            x0: 0,
            y0: -1024,
            x1: width,
            y1: 7168
        }
    );
    assert_eq!(edited.fill, DrawColor::BLACK);
}
