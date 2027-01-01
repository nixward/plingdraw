//! Stage 5 Verification Tests:
//! - Files saved by the port pass the checks that `!Draw` makes when it loads them
//! - `!Draw` 1.47 loaded a file saved by the port and saved it again with the same contents
//!
//! To repeat the live check after a change to what is saved, see `docs/re-draw-binary.md`.

use kurbo::Shape;
use plingdraw::app::PlingDrawApp;
use plingdraw::arrange;
use plingdraw::blend::{Blend, blend};
use plingdraw::drawfile::{
    CapStyle, DashPattern, DrawBBox, DrawColor, DrawDocument, DrawObject, JoinStyle, PathStyle,
};
use plingdraw::fonts::DrawingFonts;
use plingdraw::selection::Selection;
use plingdraw::shapes::{ellipse, rectangle};
use plingdraw::style::PathLook;
use plingdraw::transform::{TransformEntry, transform, translate};
use std::fs;
use std::path::{Path, PathBuf};

const INCH: i32 = 46_080;
/// Objects go in a grid of these.
const CELL: (i32, i32) = (70_000, 75_000);

fn select(objects: impl IntoIterator<Item = usize>) -> Selection {
    let mut selection = Selection::default();
    objects.into_iter().for_each(|index| selection.add(index));
    selection
}

fn bbox(object: &DrawObject) -> DrawBBox {
    match object {
        DrawObject::Path(path) => path.bbox,
        DrawObject::Text(text) => text.bbox,
        DrawObject::Group(group) => group.bbox,
        DrawObject::Raw {
            bbox: Some(bbox), ..
        } => *bbox,
        other => panic!("{other:?} has no box"),
    }
}

/// Moves an object to a cell, counted from the bottom left.
fn put(mut object: DrawObject, (column, row): (i32, i32)) -> DrawObject {
    let from = bbox(&object);
    let to = (10_000 + column * CELL.0, 10_000 + row * CELL.1);
    let by = (to.0 - from.x0, to.1 - from.y0);
    translate(std::slice::from_mut(&mut object), &select([0]), by);
    object
}

/// An ellipse or rectangle with every kind of style.
fn styled(number: usize) -> DrawObject {
    let colours = [
        DrawColor::from_rgb(255, 200, 0),
        DrawColor::TRANSPARENT,
        DrawColor::from_rgb(0, 120, 255),
        DrawColor::from_rgb(230, 230, 230),
    ];
    let caps = [
        CapStyle::Butt,
        CapStyle::Round,
        CapStyle::Square,
        CapStyle::Triangle,
    ];
    let joins = [JoinStyle::Mitred, JoinStyle::Round, JoinStyle::Bevelled];
    let size = (20_000, 15_000);
    let path = match number {
        0 => rectangle((0, 0), (2 * size.0, 2 * size.1)),
        1 => ellipse((0, 0), size),
        // An open curve, which shows its caps.
        _ => kurbo::CubicBez::new((0.0, 0.0), (9e3, 4e4), (3e4, -2e4), (4e4, 2e4)).to_path(1.0),
    };
    let look = PathLook {
        fill: colours[number],
        outline: DrawColor::from_rgb(number as u8 * 60, 0, 0),
        outline_width: [0, 640, 1280, 2560][number],
        style: PathStyle {
            join: joins[number % 3],
            start_cap: caps[number],
            end_cap: caps[3 - number],
            cap_width: 24,
            cap_length: 48,
            dash: (number == 1).then(|| DashPattern {
                offset: 1000,
                elements: vec![5000, 2500, 1000],
            }),
            ..PathStyle::default()
        },
    };
    DrawObject::Path(look.path_object(path))
}

fn tagged(contents: DrawObject) -> DrawObject {
    let bbox = bbox(&contents);
    let corners = [bbox.x0, bbox.y0, bbox.x1, bbox.y1];
    let mut payload: Vec<u8> = corners.iter().flat_map(|edge| edge.to_le_bytes()).collect();
    payload.extend(0x1234_u32.to_le_bytes());
    let document = DrawDocument {
        major_version: 201,
        minor_version: 0,
        creator: *b"test        ",
        bbox,
        objects: vec![contents],
    };
    payload.extend(&document.to_bytes()[40..]);
    payload.extend(*b"data for the tag");
    DrawObject::Raw {
        object_type: 7,
        bbox: Some(bbox),
        payload: payload.into(),
    }
}

/// Makes a drawing with every type of object, and saves it with the app.
fn saved(folder: &Path) -> Vec<u8> {
    let accents = folder.join("accents.txt");
    fs::write(&accents, "Café £5 ½ ÷ ß").unwrap();
    let insert = |name| Path::new("tests/insert").join(name);
    let mut app = PlingDrawApp::new(None);
    let files: Vec<PathBuf> = vec![
        insert("sign,aff"),
        insert("spr,ff9"),
        insert("cm,c85"),
        insert("many,fff"),
        accents,
    ];
    for file in files {
        // The bottom left corner, where nothing is, so that text areas are not replaced.
        app.insert_files(&[file], Some((-20 * INCH, -20 * INCH)));
    }
    let first = folder.join("first.aff");
    assert!(app.save_file(&first));
    let mut doc = DrawDocument::parse(&fs::read(&first).unwrap()).unwrap();
    let fonts = DrawingFonts::new(&doc.objects);

    let (settings, drawn): (Vec<_>, Vec<_>) = doc.objects.into_iter().partition(|object| {
        matches!(
            object,
            DrawObject::FontTable(_)
                | DrawObject::Options(_)
                | DrawObject::Raw {
                    object_type: 17,
                    ..
                }
        )
    });
    // Each object as it was inserted, then turned, then mirrored.
    let mut objects = Vec::new();
    for (column, object) in drawn.into_iter().enumerate() {
        let column = column as i32;
        let mut turned = [object.clone()];
        let mut mirrored = turned.clone();
        let edit = |object: &mut [DrawObject], entry| {
            transform(object, &select([0]), entry, &fonts).unwrap();
        };
        edit(&mut turned, TransformEntry::Rotate(30.0));
        edit(&mut mirrored, TransformEntry::ScaleX(-1.0));
        edit(&mut mirrored, TransformEntry::Magnify(0.7));
        objects.push(put(object, (column, 0)));
        objects.extend(turned.map(|object| put(object, (column, 1))));
        objects.extend(mirrored.map(|object| put(object, (column, 2))));
    }
    for number in 0..4 {
        objects.push(put(styled(number), (number as i32, 3)));
    }
    objects.push(put(tagged(put(styled(0), (4, 3))), (4, 3)));

    // A group with a group of shapes between two ellipses in it.
    let mut pair: Vec<_> = [INCH / 2, INCH / 8]
        .map(|radius| {
            let look = PathLook {
                fill: DrawColor::from_rgb((radius / 100) as u8, 90, 200),
                ..PathLook::default()
            };
            DrawObject::Path(look.path_object(ellipse((0, 0), (radius, radius))))
        })
        .into();
    let mut selection = select([0, 1]);
    arrange::group(&mut pair, &mut selection);
    blend(&mut pair, &mut selection, Blend::Interpolate, 5);
    pair.push(styled(3));
    selection.add(1);
    arrange::group(&mut pair, &mut selection);
    objects.extend(pair.into_iter().map(|object| put(object, (5, 3))));

    doc.objects = settings;
    doc.objects.extend(objects);
    fs::write(&first, doc.to_bytes()).unwrap();
    let mut app = PlingDrawApp::new(Some(&first));
    let last = folder.join("last.aff");
    assert!(app.save_file(&last));
    fs::read(last).unwrap()
}

fn saved_now(test: &str) -> Vec<u8> {
    let name = format!("plingdraw-stage5-{test}-{}", std::process::id());
    let folder = std::env::temp_dir().join(name);
    fs::create_dir_all(&folder).unwrap();
    let bytes = saved(&folder);
    fs::remove_dir_all(&folder).unwrap();
    bytes
}

fn word(bytes: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

/// The checks that `!Draw` makes (`0xc880`), and that nothing is left over. Returns the box of
/// all the objects.
fn check(objects: &[u8]) -> Option<DrawBBox> {
    let mut rest = objects;
    let mut all: Option<DrawBBox> = None;
    while !rest.is_empty() {
        let (kind, size) = (word(rest, 0), word(rest, 4) as usize);
        assert_eq!(size % 4, 0, "type {kind}");
        let (object, after) = rest.split_at(size);
        rest = after;
        let (least, has_box) = match kind {
            0 => (8, false),
            1 => (52, true),
            2 => (40, true),
            5 => (24, true),
            6 => (36, true),
            7 => (36, false),
            9 => (48, true),
            11 => (88, false),
            12 => (80, true),
            13 => (48, true),
            16 => (68, true),
            17 => (44, false),
            _ => panic!("unknown type {kind}"),
        };
        assert!(size >= least, "type {kind} has {size} bytes");
        let bbox = |at| DrawBBox {
            x0: word(object, at),
            y0: word(object, at + 4),
            x1: word(object, at + 8),
            y1: word(object, at + 12),
        };
        let bbox = match kind {
            7 => check(&object[28..28 + word(object, 32) as usize]),
            _ => has_box.then(|| bbox(8)),
        };
        if let Some(b) = bbox {
            assert!(b.x0 <= b.x1 && b.y0 <= b.y1, "type {kind}: {b:?}");
            all = Some(all.map_or(b, |a| DrawBBox {
                x0: a.x0.min(b.x0),
                y0: a.y0.min(b.y0),
                x1: a.x1.max(b.x1),
                y1: a.y1.max(b.y1),
            }));
        }
        match kind {
            1 => assert!(object[52..].contains(&0), "text has an end"),
            12 => assert!(object[80..].contains(&0), "text has an end"),
            2 => check_path(object),
            6 => assert_eq!(
                check(&object[36..]),
                bbox,
                "a group's box is that of its objects"
            ),
            16 => assert_eq!((68 + word(object, 64) as usize).next_multiple_of(4), size),
            _ => {}
        }
    }
    all
}

fn check_path(object: &[u8]) {
    let mut at = 40;
    if word(object, 36) & 0x80 != 0 {
        at += 8 + 4 * word(object, 44) as usize;
    }
    assert_eq!(word(object, at), 2, "a path starts with a move");
    loop {
        at += match word(object, at) {
            0 => break,
            2 | 8 => 12,
            5 => 4,
            6 => 28,
            tag => panic!("unknown tag {tag}"),
        };
    }
    assert_eq!(at + 4, object.len(), "a path ends with its object");
}

fn check_file(file: &[u8]) {
    assert_eq!(&file[..4], b"Draw");
    assert_eq!((word(file, 4), word(file, 8)), (201, 0));
    let header = [24, 28, 32, 36].map(|at| word(file, at));
    let all = check(&file[40..]).unwrap();
    assert_eq!(header, [all.x0, all.y0, all.x1, all.y1]);
}

#[test]
fn stage5_saved_files_pass_the_checks_of_draw() {
    check_file(&saved_now("checks"));
}

/// The checks themselves are right if files from `!Draw` pass them.
#[test]
fn stage5_files_from_draw_pass_the_same_checks() {
    let mut count = 0;
    for entry in fs::read_dir("tests/data").unwrap() {
        let path = entry.unwrap().path();
        if path.to_string_lossy().contains("draw147_insert") {
            check_file(&fs::read(path).unwrap());
            count += 1;
        }
    }
    assert_eq!(count, 4);
}

/// Takes out the boxes and the numbers of fonts, and returns the boxes.
fn take_boxes(objects: &mut [DrawObject], boxes: &mut Vec<(u32, DrawBBox)>) {
    let none = DrawBBox {
        x0: 0,
        y0: 0,
        x1: 0,
        y1: 0,
    };
    for object in objects {
        match object {
            DrawObject::Path(path) => boxes.push((2, std::mem::replace(&mut path.bbox, none))),
            DrawObject::Text(text) => {
                boxes.push((1, std::mem::replace(&mut text.bbox, none)));
                text.font_id = text.font_id.min(1);
            }
            DrawObject::Group(group) => {
                boxes.push((6, std::mem::replace(&mut group.bbox, none)));
                take_boxes(&mut group.children, boxes);
            }
            DrawObject::FontTable(fonts) => fonts.iter_mut().for_each(|font| font.id = 1),
            DrawObject::Raw {
                object_type: kind @ (5 | 7 | 9 | 12 | 13 | 16),
                bbox,
                payload,
            } => {
                boxes.push((*kind, bbox.replace(none).unwrap()));
                payload[..16].fill(0);
                if *kind == 12 {
                    // After the box, colours, matrix and flags.
                    payload[52] = payload[52].min(1);
                }
            }
            _ => {}
        }
    }
}

/// `!Draw` loaded `port_saved.aff` with no errors, and saved it as `draw147_port_saved.aff`. It
/// numbers the font again and measures every object, and the rest is the same.
#[test]
fn stage5_draw_keeps_everything_in_a_file_from_the_port() {
    let ours = include_bytes!("data/port_saved.aff");
    let draw = include_bytes!("data/draw147_port_saved.aff");
    check_file(ours);
    let [(ours, our_boxes), (draw, draw_boxes)] = [&ours[..], &draw[..]].map(|file| {
        let mut objects = DrawDocument::parse(file).unwrap().objects;
        let mut boxes = Vec::new();
        take_boxes(&mut objects, &mut boxes);
        (objects, boxes)
    });
    assert_eq!(ours.len(), 30);
    assert_eq!(ours, draw);
    for ((kind, ours), (_, draw)) in our_boxes.into_iter().zip(draw_boxes) {
        // The fonts on Linux are slightly different, and flattening a curve turns its caps.
        let tolerance = match kind {
            1 | 12 => 256,
            2 => 32,
            6 => 8,
            _ => 1,
        };
        let sides = |b: DrawBBox| [b.x0, b.y0, b.x1, b.y1];
        for (a, b) in sides(ours).into_iter().zip(sides(draw)) {
            assert!(
                (a - b).abs() <= tolerance,
                "type {kind}: {ours:?}, {draw:?}"
            );
        }
    }
}

/// If this fails, what the port saves has changed, so check it in the live program again.
#[test]
fn stage5_the_port_still_saves_the_file_that_was_checked() {
    let files = [
        &saved_now("same")[..],
        include_bytes!("data/port_saved.aff"),
    ];
    let [now, checked] = files.map(|file| {
        let mut objects = DrawDocument::parse(file).unwrap().objects;
        // Text has other boxes if this computer has other fonts.
        take_boxes(&mut objects, &mut Vec::new());
        objects
    });
    assert_eq!(now, checked);
}

/// Writes the file to check in the live program. Not run by default, as it changes the
/// reference file.
#[test]
#[ignore = "writes tests/data/port_saved.aff"]
fn stage5_write_the_file_to_check() {
    fs::write("tests/data/port_saved.aff", saved_now("write")).unwrap();
}
