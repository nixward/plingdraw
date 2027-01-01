//! Stage 3 Verification Tests:
//! - Measuring text with fonts installed on Linux, against boxes that `!Draw` 1.47 saved
//! - Drawing text
//!
//! These need the URW base 35 fonts (`fonts-urw-base35`) and a monospace font.

use kurbo::{Affine, Point, Rect, Shape};
use plingdraw::drawfile::{DrawBBox, DrawColor, DrawDocument, DrawObject, FontEntry, TextObject};
use plingdraw::fonts::{DrawingFonts, system_outlines};
use plingdraw::render::{ViewTransform, render_document_to_pixmap};
use plingdraw::selection::Selection;
use plingdraw::to_path::convert_to_path;
use plingdraw::transform::{FontMetrics, Stretch, stretch};
use tiny_skia::Pixmap;

const TRANSFORMED_TEXT: u32 = 12;
const EM: (i32, i32) = (10_000, 10_000);

fn table(names: &[&str]) -> DrawObject {
    let entry = |(id, name): (u8, &&str)| FontEntry {
        id,
        name: (*name).to_owned(),
    };
    DrawObject::FontTable((1..).zip(names).map(entry).collect())
}

fn fonts(names: &[&str]) -> DrawingFonts {
    DrawingFonts::new(&[table(names)])
}

/// Every text object in outline fonts, including those in groups.
fn texts(objects: &[DrawObject]) -> Vec<DrawObject> {
    let mut found = Vec::new();
    for object in objects {
        match object {
            DrawObject::Group(group) => found.extend(texts(&group.children)),
            DrawObject::Text(text) if text.font_id != 0 => found.push(object.clone()),
            DrawObject::Raw {
                object_type: TRANSFORMED_TEXT,
                ..
            } => found.push(object.clone()),
            _ => {}
        }
    }
    found
}

/// The box of a text object, and its font width.
fn measured(object: &DrawObject) -> ([i32; 4], f64) {
    let (bbox, size) = match object {
        DrawObject::Text(text) => (text.bbox, text.font_size_x),
        DrawObject::Raw {
            bbox: Some(bbox),
            payload,
            ..
        } => (
            *bbox,
            i32::from_le_bytes(payload[56..60].try_into().unwrap()),
        ),
        other => panic!("not text: {other:?}"),
    };
    ([bbox.x0, bbox.y0, bbox.x1, bbox.y1], f64::from(size))
}

/// Measures the text in a file again, and checks it against the boxes `!Draw` saved.
/// `tolerance` is a part of the font width. Returns how many objects there were.
fn check_boxes(bytes: &[u8], tolerance: f64) -> usize {
    let doc = DrawDocument::parse(bytes).unwrap();
    let fonts = DrawingFonts::new(&doc.objects);
    let reference = texts(&doc.objects);
    for draw in &reference {
        let mut ours = vec![draw.clone()];
        let mut selection = Selection::default();
        selection.add(0);
        stretch(&mut ours, &selection, Stretch { x: 1.0, y: 1.0 }, &fonts).unwrap();
        let ((ours, size), (theirs, _)) = (measured(&ours[0]), measured(draw));
        for (a, b) in ours.into_iter().zip(theirs) {
            let error = f64::from(a - b).abs() / size;
            assert!(error <= tolerance, "{ours:?} {theirs:?} {draw:?}");
        }
    }
    reference.len()
}

#[test]
fn stage3_boxes_of_text_match_draw() {
    let upright: [&[u8]; 3] = [
        include_bytes!("data/draw147_transform_0.aff"),
        include_bytes!("data/draw147_transform_1.aff"),
        include_bytes!("data/draw147_text_entry_2.aff"),
    ];
    let found: usize = upright.map(|file| check_boxes(file, 0.009)).iter().sum();
    assert_eq!(found, 8);
    // Homerton.Bold and Corpus.Medium differ more from their stand-ins.
    let clipboard = include_bytes!("data/draw147_clipboard_source.aff");
    assert_eq!(check_boxes(clipboard, 0.015), 3);
    let corpus = include_bytes!("data/draw147_clipboard_cut.aff");
    assert_eq!(check_boxes(corpus, 0.05), 1);
}

/// A quirk, listed in `docs/quirks.md`.
#[test]
fn stage3_boxes_of_rotated_and_sheared_text_match_draw() {
    let turned: [&[u8]; 4] = [
        include_bytes!("data/draw147_transform_2.aff"),
        include_bytes!("data/draw147_transform_3.aff"),
        include_bytes!("data/draw147_transform_4.aff"),
        include_bytes!("data/draw147_transform_5.aff"),
    ];
    let found: usize = turned.map(|file| check_boxes(file, 0.009)).iter().sum();
    assert_eq!(found, 8);

    // The ink of a turned letter does not reach the corners of its box.
    let fonts = fonts(&["Trinity.Medium"]);
    let at = Affine::rotate(45f64.to_radians());
    let bbox = fonts.text_box(1, EM, at, "O").unwrap();
    let ink = fonts.outlines(1, EM, at, "O").unwrap()[0].bounding_box();
    assert!(bbox.width() > ink.width() * 1.2);
}

#[test]
fn stage3_line_spacing_matches_draw() {
    let fonts = fonts(&["Trinity.Medium", "No.Such.Font"]);
    // From the session in `stage3_text_entry.rs`.
    assert_eq!(fonts.line_height(1, (4096, 8192)), Some(38 * 256));
    assert_eq!(fonts.line_height(1, (12_800, 12_800)), Some(60 * 256));
    assert_eq!(fonts.line_height(2, EM), None);
    assert_eq!(fonts.line_height(0, EM), None);
}

#[test]
fn stage3_fonts_are_found_by_their_risc_os_names() {
    let fonts = fonts(&[
        "Trinity.Medium",
        "trinity.BOLD",
        "\\FTrinity.Medium.Italic\\ELatin1",
        "Homerton.Medium.Oblique",
        "Corpus.Medium",
        "NewHall.Medium",
        "Selwyn",
        "Sidney",
        "Porterhouse",
    ]);
    let width = |id, text: &str| Some(fonts.text_box(id, EM, Affine::IDENTITY, text)?.width());
    for id in 1..=8 {
        assert!(width(id, "mi").unwrap() > 0.0, "{:?}", fonts.name(id));
    }
    // The styles are different fonts, and Corpus has one width for all characters.
    assert_ne!(width(1, "mi"), width(2, "mi"));
    assert_ne!(width(1, "mi"), width(3, "mi"));
    for id in [9, 10, 0] {
        assert_eq!(width(id, "mi"), None);
    }
}

/// `!Draw` does not ask for kerning, and the Font Manager has no ligatures.
#[test]
fn stage3_letters_are_not_kerned_or_joined() {
    let fonts = fonts(&["Trinity.Medium"]);
    let letters = |text| fonts.outlines(1, EM, Affine::IDENTITY, text).unwrap();
    let left = |letter: &kurbo::BezPath| letter.bounding_box().x0;
    let advance = left(&letters("AA")[1]) - left(&letters("AA")[0]);
    let gap = left(&letters("AV")[1]) - left(&letters("V")[0]);
    assert!((advance - gap).abs() < 1.0);
    assert_eq!(letters("fi").len(), 2);
}

#[test]
fn stage3_risc_os_characters_are_found() {
    let fonts = fonts(&["Trinity.Medium"]);
    let letter = |text: &str| fonts.outlines(1, EM, Affine::IDENTITY, text).unwrap();
    // 0x8D is a trade mark sign, which is higher and wider than a full stop.
    assert!(!letter("\u{8d}")[0].is_empty());
    assert!(
        letter("\u{97}")[0].bounding_box().width() > 4000.0,
        "en dash"
    );
    assert!(letter(" ")[0].is_empty());
    let empty = fonts.text_box(1, EM, Affine::translate((50.0, 70.0)), "  ");
    assert_eq!(empty, Some(Rect::new(50.0, 70.0, 50.0, 70.0)));
}

#[test]
fn stage3_system_font_fills_its_cells() {
    let size = (4000, 8000);
    let letters = system_outlines(size, Point::new(1000.0, 2000.0), "dpd");
    let boxes: Vec<_> = letters.iter().map(Shape::bounding_box).collect();
    // `text_bbox` has the same edges: 7/8 of the height above the baseline and 1/8 below.
    assert!((boxes[0].y1 - 9000.0).abs() < 1.0);
    assert!((boxes[1].y0 - 1000.0).abs() < 1.0);
    assert!((boxes[2].x0 - boxes[0].x0 - 8000.0).abs() < 1.0);
    assert!(boxes[0].x0 >= 1000.0 && boxes[2].x1 <= 13_000.0);
}

#[test]
fn stage3_text_becomes_the_outlines_that_were_drawn() {
    let doc = DrawDocument::parse(include_bytes!("data/draw147_transform_2.aff")).unwrap();
    let fonts = DrawingFonts::new(&doc.objects);
    let mut text = vec![texts(&doc.objects).remove(0)];
    let mut selection = Selection::default();
    selection.add(0);
    convert_to_path(&mut text, &selection, &fonts);
    let [DrawObject::Group(group)] = &text[..] else {
        panic!("expected a group");
    };
    assert_eq!(group.children.len(), "Rotate".len());
}

fn line(font_id: u8, text: &str) -> DrawObject {
    DrawObject::Text(TextObject {
        bbox: AREA,
        fill: DrawColor::from_rgb(200, 0, 0),
        background_hint: DrawColor::WHITE,
        font_id,
        font_size_x: 20_000,
        font_size_y: 20_000,
        baseline_x: 5000,
        baseline_y: 20_000,
        text: text.to_owned(),
    })
}

/// "H" turned by 90° anticlockwise, so that it goes up from its baseline at (40000, 20000).
fn turned(font_id: u8) -> DrawObject {
    let one = 1 << 16;
    let mut payload = Vec::new();
    let text = [0, 0, -256, font_id.into(), 20_000, 20_000, 40_000, 20_000];
    for word in [AREA.x0, AREA.y0, AREA.x1, AREA.y1, 0, one, -one, 0, 0, 0]
        .into_iter()
        .chain(text)
    {
        payload.extend(i32::to_le_bytes(word));
    }
    payload.extend(b"H\0\0\0");
    DrawObject::Raw {
        object_type: TRANSFORMED_TEXT,
        bbox: Some(AREA),
        payload,
    }
}

const AREA: DrawBBox = DrawBBox {
    x0: 0,
    y0: 0,
    x1: 64_000,
    y1: 64_000,
};

/// Draws objects with 1000 units to a pixel. The font table has Homerton.Bold as font 1, and
/// one that is missing as font 2.
fn draw(object: DrawObject) -> Pixmap {
    let doc = DrawDocument {
        major_version: 201,
        minor_version: 0,
        creator: *b"test        ",
        bbox: AREA,
        objects: vec![table(&["Homerton.Bold", "Porterhouse"]), object],
    };
    let view = ViewTransform::fit_bounds(AREA.to_kurbo_rect(), 64, 64, 0.0);
    render_document_to_pixmap(&doc, 64, 64, [255; 4], view).unwrap()
}

/// The box around pixels that are not white, in units of 1000 with Y upwards.
fn ink(pixmap: &Pixmap) -> Option<[i32; 4]> {
    let marked = (0..64).flat_map(|y| (0..64).map(move |x| (x, y)));
    marked
        .filter(|&(x, y)| {
            let pixel = pixmap.pixel(x, y).unwrap();
            pixel.red() < 250 || pixel.green() < 250 || pixel.blue() < 250
        })
        .map(|(x, y)| [x as i32, 63 - y as i32, x as i32 + 1, 64 - y as i32])
        .reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })
}

#[test]
fn stage3_text_is_drawn_on_its_baseline_in_its_colour() {
    let pixmap = draw(line(1, "HH"));
    let [left, bottom, right, top] = ink(&pixmap).unwrap();
    assert_eq!(bottom, 20);
    // Capitals are 0.72 em high, and an H in Homerton.Bold is 0.722 em wide.
    assert!((33..=36).contains(&top), "{top}");
    assert!((5..=8).contains(&left) && (32..=34).contains(&right));
    let solid = pixmap
        .pixels()
        .iter()
        .any(|pixel| (pixel.red(), pixel.green(), pixel.blue()) == (200, 0, 0));
    assert!(solid);
}

#[test]
fn stage3_transformed_text_is_drawn_through_its_matrix() {
    let [left, bottom, right, top] = ink(&draw(turned(1))).unwrap();
    assert_eq!(right, 40, "the baseline");
    assert!((24..=27).contains(&left), "{left}");
    assert!(bottom >= 20 && top <= 35);
}

#[test]
fn stage3_missing_fonts_are_drawn_like_draw() {
    // Upright text is in the system font, whose cells are as wide as the font size.
    let system = draw(line(0, "dp"));
    assert_eq!(draw(line(2, "dp")).data(), system.data());
    let [_, bottom, _, top] = ink(&system).unwrap();
    assert!((17..=18).contains(&bottom) && (37..=38).contains(&top));

    // Transformed text is an error in a light grey box.
    let error = draw(turned(2));
    assert_eq!(ink(&error), Some([0, 0, 64, 64]));
    let corner = error.pixel(0, 63).unwrap();
    assert_eq!([corner.red(), corner.green(), corner.blue()], [0xdd; 3]);
    assert!(error.pixels().iter().any(|pixel| pixel.red() < 64));

    // Transformed text cannot be in the system font, so nothing is drawn.
    assert_eq!(ink(&draw(turned(0))), None);
}

#[test]
fn stage3_text_with_no_colour_is_not_drawn() {
    let DrawObject::Text(mut text) = line(1, "H") else {
        unreachable!();
    };
    text.fill = DrawColor::TRANSPARENT;
    assert_eq!(ink(&draw(DrawObject::Text(text))), None);
}
