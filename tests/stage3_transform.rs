//! Stage 3 Verification Tests:
//! - Rotating and stretching, compared with the same drags made in `!Draw` 1.47
//!
//! `data/draw147_transform_N.aff` was saved by `!Draw` in RPCEmu after drag N, with
//! everything selected. Each step starts from the file saved before it, so one
//! wrong step cannot hide another. One screen pixel is 512 Draw units.
//!
//! The drawing has a thick and a thin path, outline and system font text, a sprite,
//! and a group of one of each.

use kurbo::{Affine, BezPath, Point, Rect};
use plingdraw::drawfile::*;
use plingdraw::path_entry::Coord;
use plingdraw::selection::{HitScale, Part, Selection};
use plingdraw::style::{ShownStyle, StyleChange, change_selection};
use plingdraw::transform::*;

const STEPS: [&[u8]; 6] = [
    include_bytes!("data/draw147_transform_0.aff"),
    include_bytes!("data/draw147_transform_1.aff"),
    include_bytes!("data/draw147_transform_2.aff"),
    include_bytes!("data/draw147_transform_3.aff"),
    include_bytes!("data/draw147_transform_4.aff"),
    include_bytes!("data/draw147_transform_5.aff"),
];

/// The object whose handles were dragged.
const TRIANGLE: usize = 4;

fn step(number: usize) -> Vec<DrawObject> {
    DrawDocument::parse(STEPS[number]).unwrap().objects
}

/// Converts a pointer position in the reference session to Draw units.
fn px(x: i32, y: i32) -> Coord {
    ((x - 49) * 512, (1059 - y) * 512)
}

fn everything(doc: &[DrawObject]) -> Selection {
    let mut all = Selection::default();
    (3..doc.len()).for_each(|i| all.add(i));
    all
}

fn grabbed(doc: &[DrawObject], at: Coord) -> Option<(usize, Part)> {
    let scale = HitScale {
        zoom: 1.0,
        pixel: (512, 512),
    };
    everything(doc).hit(doc, at, scale)
}

fn rotate_step(number: usize, from: Coord, to: Coord) -> Vec<DrawObject> {
    let mut doc = step(number - 1);
    assert_eq!(grabbed(&doc, from), Some((TRIANGLE, Part::Rotate)));
    let drag = RotateDrag::new(&doc[TRIANGLE], from).unwrap();
    let all = everything(&doc);
    rotate(&mut doc, &all, drag.rotation(to).unwrap(), &NoFonts);
    doc
}

fn stretch_step(number: usize, from: Coord, to: Coord) -> Vec<DrawObject> {
    let mut doc = step(number - 1);
    assert_eq!(grabbed(&doc, from), Some((TRIANGLE, Part::Stretch)));
    let drag = StretchDrag::new(&doc[TRIANGLE], from).unwrap();
    let all = everything(&doc);
    stretch(&mut doc, &all, drag.stretch(to), &NoFonts).unwrap();
    doc
}

/// An object's words, split into its geometry and its bounding boxes.
///
/// Boxes of outline font text are left out, because they depend on the fonts.
fn words(objects: &[DrawObject]) -> (Vec<i32>, Vec<DrawBBox>) {
    fn walk(bytes: &[u8], geometry: &mut Vec<i32>, boxes: &mut Vec<DrawBBox>) {
        let word = |at: usize| i32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let mut at = 0;
        while at < bytes.len() {
            let (kind, size) = (word(at), word(at + 4) as usize);
            geometry.extend([kind, size as i32]);
            if kind != 12 && (kind != 1 || word(at + 32) == 0) {
                boxes.push(bbox(
                    word(at + 8),
                    word(at + 12),
                    word(at + 16),
                    word(at + 20),
                ));
            }
            let own_end = if kind == 6 { 36 } else { size };
            geometry.extend((at + 24..at + own_end).step_by(4).map(word));
            walk(&bytes[at + own_end..at + size], geometry, boxes);
            at += size;
        }
    }
    let bytes = DrawDocument {
        major_version: 201,
        minor_version: 0,
        creator: [0; 12],
        bbox: bbox(0, 0, 0, 0),
        objects: objects[3..].to_vec(),
    }
    .to_bytes();
    let (mut geometry, mut boxes) = (Vec::new(), Vec::new());
    walk(&bytes[40..], &mut geometry, &mut boxes);
    (geometry, boxes)
}

/// Every word but the bounding boxes must be the same, apart from `rounding`.
///
/// That lists coordinates, as ours and then `!Draw`'s, whose exact value is whole.
/// RPCEmu keeps extended precision where `!Draw` asks for double, so there the
/// truncated results are a unit apart.
///
/// `!Draw` measures flattened paths, so its boxes may differ slightly.
fn assert_matches(actual: &[DrawObject], number: usize, rounding: &[(i32, i32)]) {
    let (geometry, boxes) = words(actual);
    let (expected_geometry, expected_boxes) = words(&step(number));
    assert_eq!(geometry.len(), expected_geometry.len());
    let differences: Vec<_> = geometry
        .into_iter()
        .zip(expected_geometry)
        .filter(|(a, e)| a != e)
        .collect();
    assert_eq!(differences, rounding, "step {number}");

    assert_eq!(boxes.len(), expected_boxes.len());
    for (a, e) in boxes.into_iter().zip(expected_boxes) {
        for (a, e) in [(a.x0, e.x0), (a.y0, e.y0), (a.x1, e.x1), (a.y1, e.y1)] {
            assert!((a - e).abs() <= 64, "step {number}: {a} vs {e}");
        }
    }
}

fn bbox(x0: i32, y0: i32, x1: i32, y1: i32) -> DrawBBox {
    DrawBBox { x0, y0, x1, y1 }
}

#[test]
fn stage3_stretch_matches_draw() {
    assert_matches(
        &stretch_step(1, px(620, 574), px(651, 555)),
        1,
        &[(59_999, 60_000), (259_731, 259_730)],
    );
}

#[test]
fn stage3_rotate_matches_draw() {
    assert_matches(&rotate_step(2, px(651, 449), px(583, 402)), 2, &[]);
}

#[test]
fn stage3_stretching_rotated_objects_matches_draw() {
    assert_matches(&stretch_step(3, px(652, 607), px(620, 631)), 3, &[]);
}

#[test]
fn stage3_mirroring_matches_draw() {
    assert_matches(
        &stretch_step(4, px(620, 631), px(430, 400)),
        4,
        &[(339_275, 339_274)],
    );
}

#[test]
fn stage3_rotating_mirrored_objects_matches_draw() {
    assert_matches(&rotate_step(5, px(505, 393), px(540, 470)), 5, &[]);
}

fn path(points: &[(f64, f64)]) -> DrawObject {
    let mut path = BezPath::new();
    path.move_to(points[0]);
    points[1..].iter().for_each(|&p| path.line_to(p));
    let bounds = Rect::from_points(points[0], points[points.len() - 1]);
    DrawObject::Path(PathObject {
        bbox: DrawBBox::from_kurbo_rect(bounds),
        fill: DrawColor::TRANSPARENT,
        outline: DrawColor::BLACK,
        outline_width: 0,
        style: PathStyle::default(),
        path,
    })
}

fn first_only() -> Selection {
    let mut selection = Selection::default();
    selection.add(0);
    selection
}

fn bounds(object: &DrawObject) -> DrawBBox {
    match object {
        DrawObject::Path(o) => o.bbox,
        DrawObject::Text(o) => o.bbox,
        DrawObject::Group(o) => o.bbox,
        DrawObject::Raw { bbox, .. } => bbox.unwrap(),
        _ => panic!("no bounding box"),
    }
}

#[test]
fn stage3_rotate_drag_measures_the_turn_from_where_it_started() {
    let object = path(&[(0.0, 0.0), (2000.0, 1000.0)]);
    let drag = RotateDrag::new(&object, (2000, 500)).unwrap();
    let quarter = drag.rotation((1000, 9000)).unwrap();
    assert!((quarter.sin - 1.0).abs() < 1e-12 && quarter.cos.abs() < 1e-12);
    assert_eq!(drag.rotation((7000, 500)), Some(Rotation::NONE));
    // There is no direction from the centre to itself.
    assert_eq!(drag.rotation((1000, 500)), None);
    assert_eq!(RotateDrag::new(&object, (1000, 500)), None);
}

#[test]
fn stage3_stretch_drag_scales_by_the_change_in_size() {
    let object = path(&[(0.0, 0.0), (2000.0, 1000.0)]);
    let drag = StretchDrag::new(&object, (2100, -100)).unwrap();
    assert_eq!(drag.stretch((3100, -600)), Stretch { x: 1.5, y: 1.5 });
    assert_eq!(drag.stretch((-1900, 1900)), Stretch { x: -1.0, y: -1.0 });

    // A horizontal line cannot be made taller.
    let line = path(&[(0.0, 0.0), (2000.0, 0.0)]);
    let drag = StretchDrag::new(&line, (2100, 0)).unwrap();
    assert_eq!(drag.stretch((2100, -500)), Stretch { x: 1.0, y: 1.0 });
}

#[test]
fn stage3_unselected_objects_do_not_change() {
    let mut doc = step(0);
    let before = doc.clone();
    let mut selection = Selection::default();
    selection.add(TRIANGLE);
    rotate(
        &mut doc,
        &selection,
        Rotation { sin: 1.0, cos: 0.0 },
        &NoFonts,
    );
    stretch(&mut doc, &selection, Stretch { x: 2.0, y: 2.0 }, &NoFonts).unwrap();
    for (index, (after, before)) in doc.iter().zip(&before).enumerate() {
        assert_eq!(after == before, index != TRIANGLE, "object {index}");
    }
}

#[test]
fn stage3_a_stretch_that_is_too_large_changes_nothing() {
    let mut doc = vec![path(&[(0.0, 0.0), (100_000.0, 100_000.0)])];
    let before = doc.clone();
    let selection = first_only();
    let scale = |by| Stretch { x: by, y: 1.0 };
    // Measured from the top of the box, although it is the bottom that moves.
    let maximum = 72.39776;
    assert_eq!(
        stretch(&mut doc, &selection, scale(80.0), &NoFonts),
        Err(TooLarge { maximum })
    );
    assert_eq!(doc, before);
    assert_eq!(stretch(&mut doc, &selection, scale(73.0), &NoFonts), Ok(()));
    assert_eq!(bounds(&doc[0]), bbox(0, 0, 7_300_000, 100_000));
}

/// Fields as in the file format, from the code only: no JPEG was tried in `!Draw`.
#[test]
fn stage3_jpegs_rotate_and_stretch_by_their_matrix() {
    let words = [
        0, 0, 2000, 1000, 2000, 1000, 90, 90, 65_536, 0, 0, 65_536, 0, 0, 0,
    ];
    let mut doc = vec![DrawObject::Raw {
        object_type: 16,
        bbox: Some(bbox(0, 0, 2000, 1000)),
        payload: words.iter().flat_map(|w: &i32| w.to_le_bytes()).collect(),
    }];
    let selection = first_only();
    rotate(
        &mut doc,
        &selection,
        Rotation { sin: 1.0, cos: 0.0 },
        &NoFonts,
    );
    assert_eq!(bounds(&doc[0]), bbox(500, -500, 1500, 1500));
    stretch(&mut doc, &selection, Stretch { x: 2.0, y: 0.5 }, &NoFonts).unwrap();
    assert_eq!(bounds(&doc[0]), bbox(500, 500, 2500, 1500));
}

/// From the code only: no text area was tried in `!Draw`.
#[test]
fn stage3_text_areas_stretch_only_with_one_column() {
    let area = |columns: i32| {
        let mut words = vec![0, 0, 1000 * columns, 500];
        for i in 0..columns {
            words.extend([10, 24, 1000 * i, 0, 1000 * (i + 1), 500]);
        }
        words.extend([0; 4]);
        DrawObject::Raw {
            object_type: 9,
            bbox: Some(bbox(0, 0, 1000 * columns, 500)),
            payload: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
        }
    };
    let double = Stretch { x: 2.0, y: 2.0 };
    let selection = first_only();

    let mut doc = vec![area(1)];
    stretch(&mut doc, &selection, double, &NoFonts).unwrap();
    assert_eq!(bounds(&doc[0]), bbox(0, -500, 2000, 500));

    let mut doc = vec![area(2)];
    stretch(&mut doc, &selection, double, &NoFonts).unwrap();
    assert_eq!(doc, [area(2)]);
    rotate(
        &mut doc,
        &selection,
        Rotation { sin: 1.0, cos: 0.0 },
        &NoFonts,
    );
    assert_eq!(doc, [area(2)]);
}

#[test]
fn stage3_fonts_measure_text_through_its_matrix() {
    struct Corner;
    impl FontMetrics for Corner {
        fn text_box(
            &self,
            _: u8,
            size: (i32, i32),
            at: Affine,
            _: TextFlags,
            _: &str,
        ) -> Option<Rect> {
            let far = Point::new(size.0.into(), size.1.into());
            Some(Rect::from_points(at * Point::ORIGIN, at * far))
        }
    }
    let mut doc = vec![DrawObject::Text(TextObject {
        bbox: bbox(1000, 1000, 2000, 2000),
        fill: DrawColor::BLACK,
        background_hint: DrawColor::WHITE,
        font_id: 1,
        font_size_x: 1000,
        font_size_y: 1000,
        baseline_x: 1000,
        baseline_y: 1000,
        text: "x".into(),
    })];
    let selection = first_only();
    stretch(&mut doc, &selection, Stretch { x: 2.0, y: 1.0 }, &Corner).unwrap();
    assert_eq!(bounds(&doc[0]), bbox(1000, 1000, 3000, 2000));
    rotate(
        &mut doc,
        &selection,
        Rotation { sin: 1.0, cos: 0.0 },
        &Corner,
    );
    assert_eq!(bounds(&doc[0]), bbox(1500, 500, 2500, 2500));
}

/// The remaining objects of a damaged or hand-made file must not cause a panic.
#[test]
fn stage3_objects_with_missing_data_are_left_alone() {
    for object_type in [5, 9, 12, 13, 16] {
        let original = DrawObject::Raw {
            object_type,
            bbox: Some(bbox(0, 0, 1000, 1000)),
            payload: Vec::new().into(),
        };
        let mut doc = vec![original.clone()];
        let selection = first_only();
        rotate(
            &mut doc,
            &selection,
            Rotation { sin: 1.0, cos: 0.0 },
            &NoFonts,
        );
        stretch(&mut doc, &selection, Stretch { x: -1.0, y: 1.0 }, &NoFonts).unwrap();
        assert_eq!(doc, [original]);
    }
}

const TAG_DATA: &[u8] = b"data for the tag";

fn box_of(object: &DrawObject) -> DrawBBox {
    match object {
        DrawObject::Text(text) => text.bbox,
        DrawObject::Path(path) => path.bbox,
        DrawObject::Group(group) => group.bbox,
        DrawObject::Raw { bbox, .. } => bbox.unwrap(),
        other => panic!("not expected: {other:?}"),
    }
}

/// An object in a tagged object, with data after it.
fn tagged(contents: &DrawObject) -> DrawObject {
    let bbox = box_of(contents);
    let corners = [bbox.x0, bbox.y0, bbox.x1, bbox.y1];
    let mut payload: Vec<u8> = corners.iter().flat_map(|edge| edge.to_le_bytes()).collect();
    payload.extend(0x1234_u32.to_le_bytes());
    let document = DrawDocument {
        major_version: 201,
        minor_version: 0,
        creator: *b"test        ",
        bbox,
        objects: vec![contents.clone()],
    };
    payload.extend(&document.to_bytes()[40..]);
    payload.extend(TAG_DATA);
    DrawObject::Raw {
        object_type: 7,
        bbox: Some(bbox),
        payload: payload.into(),
    }
}

/// In `!Draw` tagged objects stay as they are: see `docs/fixes.md`.
#[test]
fn stage3_what_is_in_a_tagged_object_changes_as_it_would_by_itself() {
    let plain = step(0);
    let all = everything(&plain);
    let blue = DrawColor::from_rgb(0, 0, 255);
    type Change<'a> = &'a dyn Fn(&mut Vec<DrawObject>);
    let changes: [Change<'_>; 7] = [
        &|doc| transform(doc, &all, TransformEntry::Rotate(30.0), &NoFonts).unwrap(),
        &|doc| transform(doc, &all, TransformEntry::ScaleX(1.5), &NoFonts).unwrap(),
        // Mirroring turns text and sprites into other types.
        &|doc| transform(doc, &all, TransformEntry::ScaleY(-2.0), &NoFonts).unwrap(),
        &|doc| transform(doc, &all, TransformEntry::ScaleLines(3.0), &NoFonts).unwrap(),
        &|doc| transform(doc, &all, TransformEntry::Magnify(0.5), &NoFonts).unwrap(),
        &|doc| change_selection(doc, &all, &StyleChange::LineColour(blue), &NoFonts),
        &|doc| change_selection(doc, &all, &StyleChange::TextColour(blue), &NoFonts),
    ];
    for (number, change) in changes.iter().enumerate() {
        for depth in 1..=2 {
            let wrap = |doc: &[DrawObject]| -> Vec<_> {
                let wrap = |object: &DrawObject| (0..depth).fold(object.clone(), |o, _| tagged(&o));
                let (settings, drawn) = doc.split_at(3);
                let drawn = drawn.iter().map(wrap);
                settings.iter().cloned().chain(drawn).collect()
            };
            let mut expected = plain.clone();
            change(&mut expected);
            assert_ne!(expected, plain, "change {number} does nothing");
            let mut doc = wrap(&plain);
            change(&mut doc);
            assert_eq!(doc, wrap(&expected), "change {number}, depth {depth}");
        }
    }

    // The style that is shown, and the handle for rotating, are those of the contents too.
    for (index, object) in plain.iter().enumerate().skip(3) {
        let select = |doc: &[DrawObject]| {
            let mut one = Selection::default();
            one.add(0);
            let bbox = box_of(&doc[0]);
            let scale = HitScale::new(1.0);
            let handle = one.hit(doc, (bbox.x1 + 2000, bbox.y1 + 2000), scale);
            (ShownStyle::of_selection(doc, &one), handle)
        };
        let alone = std::slice::from_ref(object);
        assert_eq!(select(&[tagged(object)]), select(alone), "object {index}");
    }
}
