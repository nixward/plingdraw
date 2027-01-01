//! Stage 3 Verification Tests:
//! - The rectangle and ellipse tools, replaying a session in `!Draw` 1.47
//!
//! `data/draw147_shape_entry.aff` was saved by `!Draw` running in RPCEmu after the
//! actions replayed below. One screen pixel is 512 Draw units.

use plingdraw::drawfile::{DrawDocument, DrawObject, PathObject};
use plingdraw::path_entry::Coord;
use plingdraw::shape_entry::{ShapeEntry, ShapeTool};

/// The ellipse is measured a unit larger than its points, or smaller when flattened.
const BOX_SLACK: i32 = 16;

/// Converts a pointer position in the reference session to Draw units.
fn px(x: i32, y: i32) -> Coord {
    ((x - 49) * 512, (908 - y) * 512)
}

fn reference() -> Vec<PathObject> {
    let bytes = include_bytes!("data/draw147_shape_entry.aff");
    let objects = DrawDocument::parse(bytes).unwrap().objects;
    let paths = objects.into_iter().filter_map(|o| match o {
        DrawObject::Path(path) => Some(path),
        _ => None,
    });
    paths.collect()
}

#[test]
fn stage3_shape_session_matches_draw() {
    let mut drawn = Vec::new();
    let mut tool = ShapeEntry::new(ShapeTool::Rectangle);

    assert!(tool.click(px(80, 740)).is_none());
    tool.pointer_moved(px(120, 700));
    drawn.extend(tool.click(px(170, 850)));
    // The tool stays active for the next one.
    assert!(tool.click(px(250, 850)).is_none());
    drawn.extend(tool.click(px(200, 700)));
    // Double-click. `!Draw` leaves a shape that cannot be seen: see `docs/fixes.md`.
    assert!(tool.click(px(300, 700)).is_none());
    assert!(tool.finish().is_none() && tool.is_empty());
    // Return.
    tool.click(px(300, 740));
    tool.pointer_moved(px(360, 800));
    drawn.extend(tool.finish());
    // Delete, then Escape.
    for (from, to) in [((100, 650), (130, 680)), ((150, 650), (180, 680))] {
        tool.click(px(from.0, from.1));
        tool.pointer_moved(px(to.0, to.1));
        tool.cancel();
    }
    // Changing to the line tool.
    tool.click(px(380, 640));
    tool.pointer_moved(px(440, 690));
    drawn.extend(tool.finish());
    // ADJUST click.
    tool.click(px(250, 640));
    tool.pointer_moved(px(290, 670));
    drawn.extend(tool.finish());

    let mut tool = ShapeEntry::new(ShapeTool::Ellipse);
    tool.click(px(400, 830));
    tool.pointer_moved(px(410, 800));
    drawn.extend(tool.click(px(440, 810)));

    let mut expected = reference();
    let (x, y) = px(300, 700);
    let invisible = expected.remove(2);
    let corners = kurbo::Shape::bounding_box(&invisible.path);
    let (x, y) = (f64::from(x), f64::from(y));
    assert_eq!(corners, kurbo::Rect::new(x, y, x, y));
    assert_eq!(drawn.len(), expected.len());
    for (index, (ours, theirs)) in drawn.iter().zip(&expected).enumerate() {
        assert_eq!(ours.path, theirs.path, "shape {index}");
        assert_eq!(ours.fill, theirs.fill);
        assert_eq!(ours.outline, theirs.outline);
        assert_eq!(ours.outline_width, theirs.outline_width);
        assert_eq!(ours.style, theirs.style);
        let slack = if index == 5 { BOX_SLACK } else { 0 };
        let (a, b) = (ours.bbox, theirs.bbox);
        for (a, b) in [(a.x0, b.x0), (a.y0, b.y0), (a.x1, b.x1), (a.y1, b.y1)] {
            assert!((a - b).abs() <= slack, "shape {index}: {a} and {b}");
        }
    }
}

#[test]
fn stage3_shapes_only_exist_between_two_clicks() {
    let mut tool = ShapeEntry::new(ShapeTool::Rectangle);
    tool.pointer_moved((500, 500));
    assert!(tool.is_empty() && tool.preview().is_none() && tool.finish().is_none());

    tool.click((0, 0));
    tool.pointer_moved((500, 700));
    let preview = tool.preview().unwrap();
    assert_eq!(tool.click((500, 700)).unwrap().path, preview);
    assert!(tool.is_empty());

    tool.click((0, 0));
    tool.cancel();
    assert!(tool.is_empty() && tool.finish().is_none());

    // One without a height can be seen.
    tool.click((0, 0));
    assert!(tool.click((500, 0)).is_some());
}
