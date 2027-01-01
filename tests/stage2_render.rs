//! Stage 2 Verification Tests:
//! - Drawing sprites, with their palettes and masks, stretched to their boxes or transformed
//! - Drawing what is in tagged objects
//! - Drawing and measuring triangle caps, compared with the live `!Draw`

use kurbo::ParamCurveArclen;
use plingdraw::drawfile::{CapStyle, DrawBBox, DrawDocument, DrawError, DrawObject, GroupObject};
use plingdraw::render::{ViewTransform, render_document_to_pixmap};
use plingdraw::style::PathLook;
use std::path::Path;
use tiny_skia::Pixmap;

/// Draw units in a pixel of these pictures.
const PIXEL: i32 = 512;

const fn area(x0: i32, y0: i32, x1: i32, y1: i32) -> DrawBBox {
    DrawBBox {
        x0: x0 * PIXEL,
        y0: y0 * PIXEL,
        x1: x1 * PIXEL,
        y1: y1 * PIXEL,
    }
}

fn words(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// A sprite of 90 dpi, 3 by 2 pixels, with 32 bits per pixel: red, green and blue above
/// black, white and a hole.
fn sprite() -> Vec<u8> {
    let header = 44;
    let row = 12;
    let (image, mask) = (header, header + 2 * row);
    let size = mask + 2 * 4;
    let mode = 6 << 27 | 90 << 14 | 90 << 1 | 1;
    let mut bytes = words(&[size]);
    bytes.extend(*b"test\0\0\0\0\0\0\0\0");
    bytes.extend(words(&[row / 4 - 1, 1, 0, 31, image, mask, mode]));
    bytes.extend(words(&[0x0000ff, 0x00ff00, 0xff0000]));
    bytes.extend(words(&[0x000000, 0xffffff, 0x123456]));
    bytes.extend(words(&[0b111, 0b011]));
    bytes
}

fn object(object_type: u32, bbox: DrawBBox, rest: &[u8]) -> DrawObject {
    let corners = [bbox.x0, bbox.y0, bbox.x1, bbox.y1];
    let mut payload = words(&corners.map(|edge| edge as u32));
    payload.extend_from_slice(rest);
    DrawObject::Raw {
        object_type,
        bbox: Some(bbox),
        payload,
    }
}

fn transformed(bbox: DrawBBox, matrix: [i32; 6]) -> DrawObject {
    let mut rest = words(&matrix.map(|word| word as u32));
    rest.extend(sprite());
    object(13, bbox, &rest)
}

fn document(object: DrawObject) -> DrawDocument {
    DrawDocument {
        major_version: 201,
        minor_version: 0,
        creator: *b"test        ",
        bbox: area(0, 0, 8, 8),
        objects: vec![object],
    }
}

/// A letter for each pixel of a picture of 8 by 8, from the top down.
fn draw(object: DrawObject) -> Vec<String> {
    let scale = 1.0 / f64::from(PIXEL);
    let view = ViewTransform {
        affine: kurbo::Affine::new([scale, 0.0, 0.0, -scale, 0.0, 8.0]),
        scale: scale as f32,
    };
    let grey = [0x80, 0x80, 0x80, 0xff];
    let pixmap = render_document_to_pixmap(&document(object), 8, 8, grey, view).unwrap();
    let row = |row: &[tiny_skia::PremultipliedColorU8]| {
        row.iter()
            .map(|p| match (p.red(), p.green(), p.blue()) {
                (0x80, 0x80, 0x80) => '.',
                (0xff, 0, 0) => 'R',
                (0, 0xff, 0) => 'G',
                (0, 0, 0xff) => 'B',
                (0, 0, 0) => 'K',
                (0xff, 0xff, 0xff) => 'W',
                other => panic!("unexpected colour {other:?}"),
            })
            .collect()
    };
    pixmap.pixels().chunks(8).map(row).collect()
}

const STRETCHED: [&str; 8] = [
    "........", ".RRGGBB.", ".RRGGBB.", ".RRGGBB.", ".KKWW...", ".KKWW...", ".KKWW...", "........",
];

#[test]
fn stage2_sprites_fill_their_boxes_without_smoothing() {
    let sprite = object(5, area(1, 1, 7, 7), &sprite());
    assert_eq!(draw(sprite.clone()), STRETCHED);
    let group = DrawObject::Group(GroupObject {
        bbox: area(1, 1, 7, 7),
        name: GroupObject::UNNAMED,
        children: vec![sprite],
    });
    assert_eq!(draw(group), STRETCHED);
}

#[test]
fn stage2_transformed_sprites_start_at_their_natural_size() {
    const ONE: i32 = 1 << 16;
    // A pixel at 90 dpi is as large as one of these.
    let plain = transformed(area(1, 1, 4, 3), [ONE, 0, 0, ONE, PIXEL, PIXEL]);
    assert_eq!(draw(plain)[5..], [".RGB....", ".KW.....", "........"]);

    // A quarter turn anticlockwise, about the bottom left corner.
    let turned = transformed(area(1, 1, 3, 4), [0, ONE, -ONE, 0, 3 * PIXEL, PIXEL]);
    assert_eq!(
        draw(turned)[4..],
        [".B......", ".GW.....", ".RK.....", "........"]
    );

    let mirrored = transformed(
        area(1, 1, 7, 5),
        [-2 * ONE, 0, 0, 2 * ONE, 7 * PIXEL, PIXEL],
    );
    assert_eq!(
        draw(mirrored)[3..],
        [".BBGGRR.", ".BBGGRR.", "...WWKK.", "...WWKK.", "........"]
    );
}

#[test]
fn stage2_a_bad_sprite_becomes_an_error() {
    let mut damaged = sprite();
    damaged.truncate(60);
    let scale = 1.0 / f64::from(PIXEL);
    let view = ViewTransform {
        affine: kurbo::Affine::new([scale, 0.0, 0.0, -scale, 0.0, 8.0]),
        scale: scale as f32,
    };
    for rest in [&damaged[..], &[]] {
        let doc = document(object(5, area(1, 1, 7, 7), rest));
        let picture = render_document_to_pixmap(&doc, 8, 8, [255; 4], view).unwrap();
        let corner = picture.pixel(1, 6).unwrap();
        assert_eq!((corner.red(), corner.blue()), (0xdd, 0xdd));
    }
}

/// An object as it is in a file.
fn record(object: DrawObject) -> Vec<u8> {
    document(object).to_bytes().split_off(40)
}

/// A tagged object with a box that is wrong, as `!Draw` does not use it.
fn tagged(contents: &[u8]) -> DrawObject {
    object(
        7,
        area(0, 0, 1, 1),
        &[&words(&[0x1234])[..], contents].concat(),
    )
}

/// Lines 10 points wide with each kind of cap. The file was made by hand with wrong boxes, then
/// `!Draw` loaded it, measured the paths and saved it.
fn caps() -> DrawDocument {
    DrawDocument::parse(include_bytes!("data/draw147_caps.aff")).unwrap()
}

/// `!Draw` measures curves with less precision, and rounds.
const BOX_TOLERANCE: i32 = 15;

#[test]
fn stage2_lines_with_caps_and_dashes_are_measured_like_draw() {
    let mut count = 0;
    for object in caps().objects {
        let DrawObject::Path(path) = object else {
            continue;
        };
        count += 1;
        // A dot is the only thing that is not measured: a line with no length and round caps.
        let length: f64 = path.path.segments().map(|s| s.arclen(1.0)).sum();
        if length == 0.0 && path.style.start_cap == CapStyle::Round {
            continue;
        }
        let ours = PathLook::of(&path).path_object(path.path.clone()).bbox;
        let sides = |b: DrawBBox| [b.x0, b.y0, b.x1, b.y1];
        for (ours, draw) in sides(ours).into_iter().zip(sides(path.bbox)) {
            assert!(
                (ours - draw).abs() <= BOX_TOLERANCE,
                "{path:?}: {ours} is not {draw}"
            );
        }
    }
    assert_eq!(count, 17);
}

/// Checked against a screenshot of the file in the live program: the same pixels are covered,
/// apart from those at the edges.
#[test]
fn stage2_triangle_caps_are_drawn_like_draw() {
    const TALL: i32 = 800;
    let scale = 1.0 / f64::from(PIXEL);
    let view = ViewTransform {
        affine: kurbo::Affine::new([scale, 0.0, 0.0, -scale, 0.0, TALL.into()]),
        scale: scale as f32,
    };
    let white = [255; 4];
    let picture = render_document_to_pixmap(&caps(), 700, TALL as u32, white, view).unwrap();
    let inked = |x: i32, y: i32| {
        let pixel = picture.pixel((x / PIXEL) as u32, (TALL - y / PIXEL) as u32);
        pixel.unwrap().red() < 128
    };
    // From 60000 to 200000, 6400 wide, with the sizes of the caps as multiples of that.
    let triangle = |y: i32, side: i32, length: i32| {
        // Just inside the corner at the side of the line, and just inside the point.
        let (corner, point) = (side * 6400 - 1500, length * 6400 - 1800);
        let start = inked(59_400, y + corner - 600) && inked(60_000 - point, y);
        let end = inked(200_600, y + corner - 600) && inked(200_000 + point, y);
        (start, end)
    };
    assert_eq!(triangle(30_000, 1, 2), (true, false));
    assert_eq!(triangle(60_000, 1, 2), (false, true));
    assert_eq!(triangle(90_000, 1, 2), (true, true));
    assert_eq!(triangle(120_000, 2, 1), (true, true));
    assert_eq!(triangle(150_000, 4, 4), (true, true));
    // Outside the triangle, and where the line goes into it.
    assert!(!inked(50_000, 90_000 + 4000));
    assert!(inked(60_000, 90_000) && inked(200_000, 90_000));
    // Each dash has both caps: this one is from 110000 to 140000.
    assert!(inked(100_000, 270_000) && inked(150_000, 270_000));
    assert!(inked(109_400, 270_000 + 10_000) && !inked(125_000, 270_000 + 5000));
    // A thin line and one with no length have none, and nor does a closed path.
    assert!(!inked(53_600, 330_000) && !inked(250_000, 330_000 + 5000));
    assert!(!inked(239_500, 230_000));
}

/// Tried in the live program.
#[test]
fn stage2_the_object_in_a_tagged_object_is_drawn_like_draw() {
    let sprite = object(5, area(1, 1, 7, 7), &sprite());
    assert_eq!(draw(tagged(&record(sprite.clone()))), STRETCHED);
    assert_eq!(
        draw(tagged(&record(tagged(&record(sprite.clone()))))),
        STRETCHED
    );
    let group = DrawObject::Group(GroupObject {
        bbox: area(1, 1, 7, 7),
        name: GroupObject::UNNAMED,
        children: vec![tagged(&record(sprite.clone()))],
    });
    assert_eq!(draw(tagged(&record(group))), STRETCHED);

    // What follows the object is for another program, even if it looks like an object.
    let hidden = object(5, area(0, 0, 8, 8), &self::sprite());
    let both = [record(sprite), record(hidden)].concat();
    assert_eq!(draw(tagged(&both)), STRETCHED);
}

#[test]
fn stage2_damaged_tagged_objects_are_not_drawn() {
    let whole = record(object(5, area(1, 1, 7, 7), &sprite()));
    for length in [0, 4, 8, 24, whole.len() - 4] {
        let object = tagged(&whole[..length]);
        let bytes = document(object.clone()).to_bytes();
        assert_eq!(
            DrawDocument::parse(&bytes).unwrap().objects[..],
            [object.clone()][..]
        );
        assert_eq!(draw(object), ["........"; 8], "{length} bytes");
    }
}

#[test]
fn stage2_tagged_objects_cannot_be_nested_too_deeply() {
    let mut nested = object(5, area(1, 1, 7, 7), &sprite());
    for _ in 0..50 {
        nested = tagged(&record(nested));
    }
    assert!(DrawDocument::parse(&document(nested.clone()).to_bytes()).is_ok());
    assert_eq!(draw(nested.clone()), STRETCHED);
    for _ in 0..100 {
        nested = tagged(&record(nested));
    }
    let error = DrawDocument::parse(&document(nested).to_bytes()).unwrap_err();
    assert!(matches!(error, DrawError::GroupsTooDeep { .. }));
}

fn hostfs() -> std::path::PathBuf {
    Path::new("/home/nick/RPCEmu/machines/New Machine/hostfs").join("Documents/UserGuide/DrawTutor")
}

/// How many different greys there are in a box of a drawing, drawn with 2 pixels to a point.
fn greys(doc: &DrawDocument, bbox: DrawBBox) -> usize {
    let (width, height) = ((bbox.x1 - bbox.x0) / 512, (bbox.y1 - bbox.y0) / 512);
    let (width, height) = (width as u32, height as u32);
    let view = ViewTransform::fit_bounds(bbox.to_kurbo_rect(), width, height, 0.0);
    let picture: Pixmap = render_document_to_pixmap(doc, width, height, [255; 4], view).unwrap();
    let mut colours: Vec<_> = picture.pixels().iter().map(|p| p.red()).collect();
    colours.sort_unstable();
    colours.dedup();
    colours.len()
}

#[test]
fn stage2_the_photos_in_the_map_are_drawn() {
    let Ok(bytes) = std::fs::read(hostfs().join("Map,aff")) else {
        eprintln!("Map,aff is not on this computer");
        return;
    };
    let doc = DrawDocument::parse(&bytes).unwrap();
    fn sprites(objects: &[DrawObject], found: &mut Vec<DrawBBox>) {
        for object in objects {
            match object {
                DrawObject::Group(group) => sprites(&group.children, found),
                DrawObject::Raw {
                    object_type: 5,
                    bbox: Some(bbox),
                    ..
                } => found.push(*bbox),
                _ => {}
            }
        }
    }
    let mut found = Vec::new();
    sprites(&doc.objects, &mut found);
    assert_eq!(found.len(), 2);
    for bbox in found {
        assert!(greys(&doc, bbox) >= 12, "{bbox:?}");
    }
}
