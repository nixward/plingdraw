//! Stage 1 Verification Tests:
//! - Parses synthetic and real Acorn RISC OS DrawFiles (`Sign,aff`, `Map,aff`)
//! - Verifies ColourTrans `0xBBGGRR00` decoding, `kurbo::BezPath` extraction, and lossless binary round-trip

use kurbo::{BezPath, Point};
use plingdraw::drawfile::{
    CapStyle, DRAW_MAJOR_VERSION, DashPattern, DrawBBox, DrawColor, DrawDocument, DrawObject,
    FontEntry, JoinStyle, OptionsObject, PathObject, PathStyle, TextObject, WindingRule,
};
use plingdraw::render::{ViewTransform, render_document_to_pixmap};
use std::path::Path;

const DRAW_TUTOR_DIR: &str = concat!(env!("PLINGDRAW_HOSTFS"), "/Documents/UserGuide/DrawTutor");

#[test]
fn stage1_colourtrans_rgb_encoding_and_transparency() {
    let c = DrawColor::from_rgb(0x12, 0x34, 0x56);
    assert_eq!(c.0, 0x5634_1200);
    assert_eq!(c.to_rgba8(), Some([0x12, 0x34, 0x56, 0xFF]));
    assert!(DrawColor::TRANSPARENT.is_transparent());
    assert_eq!(DrawColor::TRANSPARENT.to_rgba8(), None);
}

#[test]
fn stage1_synthetic_document_round_trip() {
    let mut curve = BezPath::new();
    curve.move_to(Point::new(1000.0, 2000.0));
    curve.curve_to(
        Point::new(1500.0, 4000.0),
        Point::new(3500.0, 4000.0),
        Point::new(4000.0, 2000.0),
    );
    curve.line_to(Point::new(2500.0, 500.0));
    curve.close_path();

    let bbox = DrawBBox {
        x0: 1000,
        y0: 500,
        x1: 4000,
        y1: 4000,
    };

    let original = DrawDocument {
        major_version: DRAW_MAJOR_VERSION,
        minor_version: 0,
        creator: *b"plingdraw   ",
        bbox,
        objects: vec![
            DrawObject::FontTable(vec![FontEntry {
                id: 1,
                name: "Trinity.Medium".to_owned(),
            }]),
            DrawObject::Path(PathObject {
                bbox,
                fill: DrawColor::from_rgb(10, 120, 240),
                outline: DrawColor::BLACK,
                outline_width: 1280,
                style: PathStyle {
                    join: JoinStyle::Round,
                    end_cap: CapStyle::Round,
                    start_cap: CapStyle::Square,
                    winding: WindingRule::EvenOdd,
                    cap_width: 0,
                    cap_length: 0,
                    dash: Some(DashPattern {
                        offset: 0,
                        elements: vec![2560, 1280],
                    }),
                },
                path: curve,
            }),
            DrawObject::Text(TextObject {
                bbox,
                fill: DrawColor::BLACK,
                background_hint: DrawColor::WHITE,
                font_id: 1,
                font_size_x: 12 * 640,
                font_size_y: 12 * 640,
                baseline_x: 1200,
                baseline_y: 1000,
                text: "Hello RISC OS !Draw".to_owned(),
            }),
        ],
    };

    let encoded = original.to_bytes();
    assert_eq!(
        encoded.len() % 4,
        0,
        "DrawFile output must be 4-byte aligned"
    );
    let reparsed = DrawDocument::parse(&encoded).expect("reparse serialized DrawDocument");
    assert_eq!(reparsed, original);
}

#[test]
#[cfg_attr(not(has_risc_os), ignore = "needs files from RISC OS")]
fn stage1_real_acorn_sign_and_map_drawfiles_parse_roundtrip_and_render() {
    let tutor_dir = Path::new(DRAW_TUTOR_DIR);
    // 1. Sign,aff (472 bytes: FontTable, Options, 2 Paths, 1 Text)
    let sign_bytes = std::fs::read(tutor_dir.join("Sign,aff")).expect("read Sign,aff");
    let sign_doc = DrawDocument::parse(&sign_bytes).expect("parse real Acorn Sign,aff");
    assert_eq!(sign_doc.major_version, 201);
    assert_eq!(&sign_doc.creator, b"Draw        ");
    assert_eq!(sign_doc.objects.len(), 5);

    let reencoded_sign = sign_doc.to_bytes();
    assert_eq!(reencoded_sign, sign_bytes, "Sign,aff must be byte-exact");
    let reparsed_sign = DrawDocument::parse(&reencoded_sign).expect("reparse Sign,aff");
    assert_eq!(
        reparsed_sign, sign_doc,
        "Sign,aff round-trip must be lossless"
    );

    let options = sign_doc.objects.iter().find_map(|o| match o {
        DrawObject::Options(options) => Some(options),
        _ => None,
    });
    assert_eq!(
        options,
        Some(&OptionsObject {
            paper_options: 0x110,
            zoom_divider: 2,
            entry_mode: 1 << 7,
            undo_buffer_bytes: 5000,
            ..OptionsObject::default()
        })
    );

    let bounds = sign_doc
        .drawable_bounds()
        .expect("Sign,aff drawable bounds");
    assert_eq!(DrawBBox::from_kurbo_rect(bounds), sign_doc.bbox);
    let view = ViewTransform::fit_bounds(bounds, 256, 256, 16.0);
    let pixmap = render_document_to_pixmap(&sign_doc, 256, 256, [255, 255, 255, 255], view)
        .expect("render Sign,aff");
    let non_white = pixmap
        .pixels()
        .iter()
        .filter(|px| (px.red(), px.green(), px.blue()) != (255, 255, 255))
        .count();
    assert!(
        non_white > 500,
        "Sign,aff should render visible non-white vector geometry (got {non_white} pixels)"
    );

    // 2. Map,aff (275,088 bytes: complex real-world multi-group Acorn DrawFile)
    let map_bytes = std::fs::read(tutor_dir.join("Map,aff")).expect("read Map,aff");
    let map_doc = DrawDocument::parse(&map_bytes).expect("parse real Acorn Map,aff");
    assert_eq!(map_doc.major_version, 201);
    assert!(!map_doc.objects.is_empty());

    let reencoded_map = map_doc.to_bytes();
    assert_eq!(reencoded_map, map_bytes, "Map,aff must be byte-exact");
    let reparsed_map = DrawDocument::parse(&reencoded_map).expect("reparse Map,aff");
    assert_eq!(reparsed_map, map_doc, "Map,aff round-trip must be lossless");
}

#[test]
fn stage1_options_round_trip_and_do_not_affect_bounds() {
    let options = DrawObject::Options(OptionsObject {
        grid_spacing: 2.54,
        ..OptionsObject::default()
    });
    let bbox = DrawBBox {
        x0: 1000,
        y0: 1000,
        x1: 2000,
        y1: 2000,
    };
    let doc = DrawDocument {
        major_version: DRAW_MAJOR_VERSION,
        minor_version: 0,
        creator: *b"plingdraw   ",
        bbox,
        objects: vec![options, text_object(bbox, "x")],
    };
    let bytes = doc.to_bytes();
    assert_eq!(bytes[40 + 4..40 + 8], 88u32.to_le_bytes());
    assert_eq!(DrawDocument::parse(&bytes).expect("reparse"), doc);
    assert_eq!(doc.drawable_bounds(), Some(bbox.to_kurbo_rect()));
}

#[test]
fn stage1_text_is_latin1_not_utf8() {
    let bbox = DrawBBox {
        x0: 0,
        y0: 0,
        x1: 1,
        y1: 1,
    };
    let encode = |text: &str| {
        let doc = DrawDocument {
            major_version: DRAW_MAJOR_VERSION,
            minor_version: 0,
            creator: *b"plingdraw   ",
            bbox,
            objects: vec![text_object(bbox, text)],
        };
        doc.to_bytes()
    };

    let bytes = encode("\u{a9} caf\u{e9} \u{8c}");
    let text_start = 40 + 52;
    assert_eq!(bytes[text_start..text_start + 9], *b"\xa9 caf\xe9 \x8c\0");
    let reparsed = DrawDocument::parse(&bytes).expect("reparse");
    assert_eq!(reparsed.to_bytes(), bytes);
    assert_eq!(encode("\u{20ac}")[text_start], b'?');
}

fn text_object(bbox: DrawBBox, text: &str) -> DrawObject {
    DrawObject::Text(TextObject {
        bbox,
        fill: DrawColor::BLACK,
        background_hint: DrawColor::WHITE,
        font_id: 0,
        font_size_x: 7680,
        font_size_y: 7680,
        baseline_x: 0,
        baseline_y: 0,
        text: text.to_owned(),
    })
}

#[test]
fn stage1_quadratic_curves_are_saved_with_the_same_shape() {
    use kurbo::{BezPath, Shape};
    // The second curve starts where the closed subpath did, not at the last point.
    let path =
        BezPath::from_svg("M0 0 Q3000 6000 6000 0 L6000 -3000 Z Q-3000 -6000 -6000 0").unwrap();
    let bbox = DrawBBox::from_kurbo_rect(path.bounding_box());
    let doc = DrawDocument {
        major_version: 201,
        minor_version: 0,
        creator: *b"plingdraw   ",
        bbox,
        objects: vec![DrawObject::Path(PathObject {
            bbox,
            fill: DrawColor::BLACK,
            outline: DrawColor::TRANSPARENT,
            outline_width: 0,
            style: PathStyle::default(),
            path,
        })],
    };
    let saved = DrawDocument::parse(&doc.to_bytes()).unwrap();
    let DrawObject::Path(saved) = &saved.objects[0] else {
        panic!("not a path");
    };
    let expected = BezPath::from_svg(
        "M0 0 C2000 4000 4000 4000 6000 0 L6000 -3000 Z C-2000 -4000 -4000 -4000 -6000 0",
    )
    .unwrap();
    assert_eq!(saved.path, expected);
}
