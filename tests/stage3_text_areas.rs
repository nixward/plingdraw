//! Stage 3 Verification Tests:
//! - Laying out and drawing text areas
//!
//! `data/text_areas.aff` was written for these tests and opened in `!Draw` 1.47. Where its lines
//! are split, and how far apart they are, was read from the screen. These need the URW base 35
//! fonts (`fonts-urw-base35`).

use plingdraw::drawfile::{DrawColor, DrawDocument, DrawObject};
use plingdraw::render::{ViewTransform, render_document_to_pixmap};
use plingdraw::text_area::{AreaLine, layout};

const TEXT_AREA: u32 = 9;
const POINT: f64 = 640.0;

fn areas(bytes: &[u8]) -> Vec<Vec<AreaLine>> {
    let doc = DrawDocument::parse(bytes).unwrap();
    let areas = doc.objects.iter().filter_map(|object| match object {
        DrawObject::Raw {
            object_type: TEXT_AREA,
            payload,
            ..
        } => Some(layout(payload)),
        _ => None,
    });
    areas.collect()
}

fn reference() -> Vec<Vec<AreaLine>> {
    areas(include_bytes!("data/text_areas.aff"))
}

/// A text area with these columns, as left, bottom, right and top in points.
fn area(columns: &[[i32; 4]], text: &str) -> Vec<u8> {
    let mut payload = vec![0; 16];
    let mut word = |value: i32| payload.extend(value.to_le_bytes());
    for column in columns {
        word(10);
        word(24);
        column.iter().for_each(|edge| word(edge * 640));
    }
    // The end of the columns, two reserved words, black, and white.
    [0, 0, 0, 0, !0xff].into_iter().for_each(&mut word);
    payload.extend(text.bytes());
    payload.push(0);
    payload
}

fn words(lines: &[AreaLine]) -> Vec<&str> {
    lines.iter().map(|line| line.text.as_str()).collect()
}

/// Distances between baselines, in points.
fn gaps(lines: &[AreaLine]) -> Vec<f64> {
    let pairs = lines.windows(2);
    pairs
        .map(|pair| ((pair[0].start.1 - pair[1].start.1) / POINT).round())
        .collect()
}

#[test]
fn stage3_text_areas_are_split_into_the_same_lines_as_draw() {
    let areas = reference();
    let fox = [
        "The quick brown fox jumps over the",
        "lazy dog and then goes home to sleep",
        "by the fire.",
    ];
    assert_eq!(words(&areas[0])[..3], fox);
    assert_eq!(words(&areas[1])[..4], [fox[0], fox[1], fox[2], "Short"]);
    assert_eq!(words(&areas[3])[..3], fox);
    assert_eq!(
        words(&areas[4]),
        [
            "The quick brown",
            "fox jumps over",
            "the lazy dog and",
            "then goes home",
            "to sleep by the",
            "fire. The quick brown",
            "fox jumps over the",
            "lazy dog and then",
            "goes home to sleep by",
            "the fire.",
            "The quick brown",
            // The second column.
            "fox jumps over",
            "the lazy dog and",
            "then goes home",
            "to sleep by the",
            "fire. ",
        ]
    );
    assert_eq!(
        words(&areas[5]),
        [
            "E=mc2 and bold text red under",
            "line none blue and the rest of it.",
            "Internationalisation unbelievable",
            "A line",
            "broken here",
            " Tabbed start big leading text",
            "that goes on for more lines ",
        ]
    );
    assert_eq!(
        words(&areas[6])[..2],
        ["Supercalifragilisticexpial", "idocious word"]
    );
    assert_eq!(
        words(&areas[7]),
        [
            "Missing font uses the other",
            "one and \\ backslash",
            "",
            "Heading after a font change",
            "more ",
        ]
    );
}

#[test]
fn stage3_text_area_lines_are_as_far_apart_as_in_draw() {
    let areas = reference();
    assert_eq!(gaps(&areas[0]), [10.0, 10.0, 20.0, 10.0, 10.0]);
    // The first baseline is one line below the top.
    assert_eq!(areas[0][0].start.1, 525_000.0 - 10.0 * POINT);
    assert_eq!(areas[4][11].start.1, 420_000.0 - 16.0 * POINT);
    // A change of leading starts after its line.
    assert_eq!(gaps(&areas[5])[4..], [20.0, 30.0]);
    // Each pair of new lines after the first adds a gap.
    assert_eq!(gaps(&areas[6])[1..3], [30.0, 20.0]);
    // The font change before a new line counts as an empty line.
    assert_eq!(gaps(&areas[7]), [10.0, 20.0, 20.0, 10.0]);
}

#[test]
fn stage3_text_areas_are_aligned_like_draw() {
    let areas = reference();
    let close = |a: f64, b: f64| assert!((a - b).abs() < 1.0, "{a} {b}");
    let (left, right) = (140_000.0 + POINT, 260_000.0 - POINT);
    for line in &areas[1] {
        close(line.start.0 + line.width, right);
        assert!(line.start.0 > left);
    }
    for line in &areas[2] {
        close(
            line.start.0 + line.width / 2.0,
            (270_000.0 + 390_000.0) / 2.0,
        );
    }
    // The last line of a paragraph is not spread out.
    let full = 120_000.0 - 2.0 * POINT;
    let widths: Vec<_> = areas[3].iter().map(|line| line.width).collect();
    close(widths[0], full);
    close(widths[1], full);
    assert!(widths[2] < full / 2.0);
}

/// See `docs/quirks.md`.
#[test]
fn stage3_the_last_line_of_a_text_area_ends_in_a_space_like_draw() {
    let areas = reference();
    assert_eq!(areas[1].last().unwrap().text, "End line ");
    assert_eq!(areas[1][3].text, "Short");
}

#[test]
fn stage3_words_are_split_at_soft_hyphens() {
    let text = "\\! 1\n\\F0 Trinity.Medium 12\n\\0\nun\\-believ\\-able\n";
    let lines = |width| layout(&area(&[[0, 0, width, 200]], text));
    assert_eq!(words(&lines(100)), ["unbelievable "]);
    assert_eq!(words(&lines(52)), ["unbeliev-", "able "]);
    assert_eq!(words(&lines(22))[0], "un-");
}

#[test]
fn stage3_text_area_colours_underlines_and_heights() {
    let colour = |r: u32, g: u32, b: u32| DrawColor(b << 24 | g << 16 | r << 8);
    let text = "\\! 1\n\\F0 Trinity.Medium 10\n\\0\na\\C255 0 0/\\U-25 15/b b\\U./\\V5/c\n";
    let lines = layout(&area(&[[0, 0, 200, 200]], text));
    let [line] = &lines[..] else {
        panic!("{lines:?}");
    };
    let colours: Vec<_> = line.shapes.iter().map(|(_, colour)| *colour).collect();
    let red = colour(255, 0, 0);
    // The underline is one shape, even under the space.
    assert_eq!(colours, [DrawColor::BLACK, red, red, red, red]);
    let boxes: Vec<_> = line
        .shapes
        .iter()
        .map(|(shape, _)| kurbo::Shape::bounding_box(shape))
        .collect();
    let (under, raised) = (boxes[3], boxes[4]);
    let em = 10.0 * POINT;
    assert!((line.start.1 - under.y1 - em * 25.0 / 256.0).abs() < 0.01);
    assert!((under.height() - em * 15.0 / 256.0).abs() < 0.01);
    assert!(under.x0 < boxes[1].x0 + 10.0 && under.x1 > boxes[2].x1);
    assert!((raised.y0 - boxes[0].y0 - 5.0 * POINT).abs() < 0.03 * em);

    // A transparent colour hides the whole paragraph, even the text before it.
    let text = "\\! 1\n\\F0 Trinity.Medium 10\n\\0\na \\C-1 -1 -1/b\n\n\\C0 0 0/c\n";
    let lines = layout(&area(&[[0, 0, 200, 200]], text));
    assert!(lines[0].shapes.is_empty());
    assert_eq!(lines[1].shapes.len(), 1);
}

#[test]
fn stage3_odd_text_areas_end() {
    for text in [
        "",
        "\\! 1",
        "\\! 1\nno font\n",
        "\\! 1\n\\F0 Nofont 12\n\\0\nmissing\n",
        "\\! 1\n\\F0 Trinity.Medium 12\n\\0\n\\L0\n\\P0\nWWWWWWWWWWWW WWWWW\n",
        "\\! 1\n\\F0 Trinity.Medium 12\n\\0\n\\L-5\nsome words\n",
        "\\! 1\n\\F0 Trinity.Medium 12\n\\0\n\\M500 500\nsome words\n",
        "\\! 1\n\\F0 Trinity.Medium 12\n\\0\n\\F\n\\F999 x 1\n\\C1/\\M/\\U/\\V/\\D/x\\",
        "\\! 1\n\\F300 x\n\\99\n\\100\n\\A",
    ] {
        layout(&area(&[[0, 0, 5, 100], [10, 0, 100, 100]], text));
        layout(&area(&[], text));
    }
    layout(&[]);
    layout(&[0; 30]);
}

/// The text area in Acorn's map, and that it goes on the picture.
#[test]
fn stage3_text_areas_are_drawn() {
    let text = "\\! 1\n\\F0 Trinity.Medium 40\n\\L40\n\\0\n\\C0 0 255/MMM\n";
    let payload = area(&[[0, 0, 200, 100]], text);
    let mut doc = DrawDocument::parse(include_bytes!("data/text_areas.aff")).unwrap();
    doc.objects = vec![DrawObject::Raw {
        object_type: TEXT_AREA,
        bbox: Some(doc.bbox),
        payload: payload.into(),
    }];
    let bounds = kurbo::Rect::new(0.0, 0.0, 200.0 * POINT, 100.0 * POINT);
    let view = ViewTransform::fit_bounds(bounds, 200, 100, 0.0);
    let pixmap = render_document_to_pixmap(&doc, 200, 100, [255; 4], view).unwrap();
    let blue = pixmap
        .pixels()
        .iter()
        .enumerate()
        .filter(|(_, p)| p.red() == 0);
    let rows: Vec<_> = blue.map(|(index, _)| index / 200).collect();
    assert!(rows.len() > 300);
    // The baseline is 40 points from the top.
    assert!(rows.iter().all(|row| (10..41).contains(row)), "{rows:?}");
}
