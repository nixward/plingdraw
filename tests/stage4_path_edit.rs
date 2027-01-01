//! Stage 4: editing the points of a path in the app, without a window.
//!
//! What happens to the points is tested against `!Draw` in `stage3_path_edit.rs` and
//! `stage3_path_menu.rs`. These tests are about the mouse, the keys, the menus and undo.

use egui::{Color32, Event, Key, Modifiers, PointerButton, Pos2, Shape, pos2, vec2};
use kurbo::{BezPath, PathEl, Shape as _};
use plingdraw::app::PlingDrawApp;
use plingdraw::drawfile::{
    DrawBBox, DrawColor, DrawDocument, DrawObject, OptionsObject, PathObject, PathStyle,
};
use plingdraw::history::Tool;
use plingdraw::path_entry::PathTool;
use std::sync::Arc;

const NONE: Modifiers = Modifiers::NONE;
const CTRL: Modifiers = Modifiers::CTRL;
const SHIFT: Modifiers = Modifiers::SHIFT;
const SELECT: PointerButton = PointerButton::Primary;
const MENU: PointerButton = PointerButton::Secondary;
const LINE: Tool = Tool::Path(PathTool {
    curved: false,
    closed: false,
});
const RED: Color32 = Color32::from_rgb(0xdd, 0, 0);

const A: Pos2 = pos2(200.0, 200.0);
const B: Pos2 = pos2(300.0, 200.0);
const C: Pos2 = pos2(300.0, 300.0);
const D: Pos2 = pos2(400.0, 330.0);
/// Where there is nothing.
const OUTSIDE: Pos2 = pos2(600.0, 480.0);

struct Driver {
    app: PlingDrawApp,
    ctx: egui::Context,
    time: f64,
    labels: Vec<(String, egui::Rect)>,
    shapes: Vec<Shape>,
    /// The drawing without what is shown over it, when it was last drawn.
    picture: Option<Arc<egui::ColorImage>>,
    cursor: egui::CursorIcon,
}

impl Driver {
    fn new() -> Self {
        let mut driver = Self {
            app: PlingDrawApp::default(),
            ctx: egui::Context::default(),
            time: 0.0,
            labels: Vec::new(),
            shapes: Vec::new(),
            picture: None,
            cursor: egui::CursorIcon::Default,
        };
        driver.frames();
        driver
    }

    /// A drawing with a line from A through B to C, drawn with the line tool.
    fn with_line() -> Self {
        let mut driver = Self::new();
        driver.key(CTRL, Key::F9);
        for at in [A, B, C] {
            driver.click(at, SELECT);
        }
        driver.key(NONE, Key::Enter);
        assert_eq!(driver.kinds(0), "MLL");
        driver
    }

    /// The same, with the path selected.
    fn with_selected_line() -> Self {
        let mut driver = Self::with_line();
        driver.key(NONE, Key::F6);
        driver.click(A + vec2(50.0, 50.0), SELECT);
        assert_eq!(driver.selected(), [0]);
        driver.wait();
        driver
    }

    fn open(paths: &[BezPath], slack: i32) -> Self {
        let mut objects = vec![DrawObject::Options(OptionsObject::default())];
        objects.extend(paths.iter().map(|path| {
            let mut bbox = DrawBBox::from_kurbo_rect(path.bounding_box());
            bbox.x0 -= slack;
            DrawObject::Path(PathObject {
                bbox,
                fill: DrawColor::TRANSPARENT,
                outline: DrawColor::BLACK,
                outline_width: 0,
                style: PathStyle::default(),
                path: path.clone(),
            })
        }));
        let doc = DrawDocument {
            major_version: 201,
            minor_version: 0,
            creator: *b"Draw        ",
            bbox: DrawBBox {
                x0: 0,
                y0: 0,
                x1: 200_000,
                y1: 400_000,
            },
            objects,
        };
        let id = std::thread::current().id();
        let name = format!("plingdraw-points-{}-{id:?}.aff", std::process::id());
        let file = std::env::temp_dir().join(name);
        std::fs::write(&file, doc.to_bytes()).unwrap();
        let mut driver = Self::new();
        driver.app.load_file(&file);
        std::fs::remove_file(&file).unwrap();
        driver.frames();
        driver
    }

    fn frame(&mut self, modifiers: Modifiers, events: Vec<Event>) {
        self.time += 0.05;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(1100.0, 600.0))),
            time: Some(self.time),
            modifiers,
            events,
            ..Default::default()
        };
        let output = self.ctx.run_ui(input, |ui| self.app.show(ui));
        self.cursor = output.platform_output.cursor_icon;
        for (id, delta) in &output.textures_delta.set {
            let manager = self.ctx.tex_manager();
            let manager = manager.read();
            if manager
                .meta(*id)
                .is_some_and(|meta| meta.name.contains("draw_canvas"))
            {
                let egui::ImageData::Color(image) = &delta.image;
                self.picture = Some(image.clone());
            }
        }
        self.shapes = output.shapes.into_iter().map(|s| s.shape).collect();
        let labels = self.shapes.iter().filter_map(|shape| match shape {
            Shape::Text(text) => {
                let rect = text.galley.rect.translate(text.pos.to_vec2());
                Some((text.galley.text().to_owned(), rect))
            }
            _ => None,
        });
        self.labels = labels.collect();
    }

    fn frames(&mut self) {
        for _ in 0..3 {
            self.frame(NONE, vec![]);
        }
    }

    /// So that the next click is not the second half of a double-click.
    fn wait(&mut self) {
        self.time += 1.0;
        self.frame(NONE, vec![]);
    }

    fn key(&mut self, modifiers: Modifiers, key: Key) {
        let event = Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        self.frame(modifiers, vec![event]);
    }

    fn button(&mut self, at: Pos2, button: PointerButton, pressed: bool, modifiers: Modifiers) {
        let event = Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers,
        };
        self.frame(modifiers, vec![Event::PointerMoved(at), event]);
    }

    fn click(&mut self, at: Pos2, button: PointerButton) {
        self.button(at, button, true, NONE);
        self.button(at, button, false, NONE);
    }

    fn drag(&mut self, from: Pos2, to: Pos2, modifiers: Modifiers) {
        self.button(from, SELECT, true, modifiers);
        self.frame(modifiers, vec![Event::PointerMoved(from.lerp(to, 0.5))]);
        self.frame(modifiers, vec![Event::PointerMoved(to)]);
        self.button(to, SELECT, false, modifiers);
        self.wait();
    }

    /// Edits the path at a point, which is picked.
    fn edit_at(&mut self, at: Pos2) {
        self.click(at, MENU);
        self.frames();
        self.choose("Edit points");
        assert!(self.editing());
        self.wait();
    }

    fn choose(&mut self, label: &str) {
        let found = self.labels.iter().rev().find(|(text, _)| text == label);
        let at = found.unwrap_or_else(|| panic!("no {label:?}: {:?}", self.labels));
        self.click(at.1.center(), SELECT);
        self.frames();
    }

    fn has_label(&self, label: &str) -> bool {
        self.labels.iter().any(|(text, _)| text == label)
    }

    fn editing(&self) -> bool {
        self.app.point_tool().is_some()
    }

    fn selected(&self) -> Vec<usize> {
        self.app.select_tool().selection().objects().to_vec()
    }

    fn path(&self, index: usize) -> &PathObject {
        match &self.app.objects()[index] {
            DrawObject::Path(path) => path,
            other => panic!("not a path: {other:?}"),
        }
    }

    /// M, L, C or Z for each element.
    fn kinds(&self, index: usize) -> String {
        let elements = self.path(index).path.elements().iter();
        elements
            .map(|element| match element {
                PathEl::MoveTo(_) => 'M',
                PathEl::LineTo(_) => 'L',
                PathEl::QuadTo(..) | PathEl::CurveTo(..) => 'C',
                PathEl::ClosePath => 'Z',
            })
            .collect()
    }

    fn end(&self, index: usize, element: usize) -> (f64, f64) {
        let end = self.path(index).path.elements()[element].end_point();
        end.map(|p| (p.x, p.y)).unwrap()
    }

    /// Whether the picture of the drawing has something dark at a point of the window.
    fn is_drawn(&self, at: Pos2) -> bool {
        let at = at - self.app.canvas_rect().min;
        let picture = self.picture.as_ref().unwrap();
        let (x, y) = (at.x.round() as usize, at.y.round() as usize);
        let near = (x - 2..=x + 2).flat_map(|x| (y - 2..=y + 2).map(move |y| (x, y)));
        near.into_iter().any(|at| picture[at].r() < 0x80)
    }

    fn in_drawing(&self, at: Pos2) -> (f64, f64) {
        let offset = (at - self.app.canvas_rect().min) * 2.0;
        let (x, y) = (f64::from(offset.x), f64::from(offset.y));
        let (x, y) = self.app.view().to_drawing(x, y);
        (x.into(), y.into())
    }

    fn on_screen(&self, x: i32, y: i32) -> Pos2 {
        let at = self.app.view().transform(0.5);
        let at = at.map_point((f64::from(x), f64::from(y)).into());
        self.app.canvas_rect().min + vec2(at.x as f32, at.y as f32)
    }
}

fn square(x: i32, y: i32, size: i32) -> BezPath {
    let [x, y, size] = [x, y, size].map(f64::from);
    kurbo::Rect::new(x, y, x + size, y + size).to_path(1.0)
}

#[test]
fn stage4_the_left_button_drags_points_and_finishes_outside_the_path() {
    let mut driver = Driver::with_line();
    driver.edit_at(B);
    // The same press picks the point and can drag it.
    driver.drag(B, D, NONE);
    assert!(driver.editing());
    assert_eq!(driver.end(0, 1), driver.in_drawing(D));
    assert_eq!(driver.end(0, 2), driver.in_drawing(C));
    // A click on a point, or inside the path, goes on.
    driver.click(A, SELECT);
    driver.wait();
    driver.click(B + vec2(-20.0, 20.0), SELECT);
    assert!(driver.editing());
    driver.click(OUTSIDE, SELECT);
    assert!(!driver.editing() && driver.app.draw_tool().is_empty());
    assert_eq!(driver.app.tool(), LINE);
    assert!(driver.selected().is_empty());
    // The box follows once it is finished.
    let bbox = driver.path(0).bbox;
    assert!(f64::from(bbox.x1) >= driver.in_drawing(D).0);
}

#[test]
fn stage4_the_right_button_finishes_what_is_drawn_and_then_opens_the_menu() {
    let mut driver = Driver::new();
    driver.key(CTRL, Key::F9);
    for at in [A, B] {
        driver.click(at, SELECT);
    }
    driver.click(C, MENU);
    driver.frames();
    assert!(!driver.editing() && !driver.has_label("Edit points"));
    assert_eq!(driver.kinds(0), "ML");
    // The next click starts another path, even at once and in the same place.
    driver.click(B, SELECT);
    assert!(!driver.app.draw_tool().is_empty());
    driver.key(NONE, Key::Escape);

    driver.edit_at(B);
    driver.drag(B, D, NONE);
    assert_eq!(driver.end(0, 1), driver.in_drawing(D));
    driver.click(OUTSIDE, SELECT);
    assert_eq!(driver.app.tool(), LINE);
    // What was drawn and what was edited are two steps.
    driver.key(NONE, Key::F8);
    assert_eq!(driver.end(0, 1), driver.in_drawing(B));
    driver.key(NONE, Key::F8);
    assert!(driver.app.objects().is_empty());

    // A rectangle and a line of text too.
    driver.choose("Tools");
    driver.choose("Rectangle");
    driver.click(A, SELECT);
    driver.click(C, MENU);
    assert!(driver.app.draw_tool().is_empty());
    driver.key(CTRL, Key::F7);
    driver.click(D, SELECT);
    driver.frame(NONE, vec![Event::Text("a".into())]);
    driver.click(D, MENU);
    driver.frames();
    assert!(driver.app.text_entry().is_empty() && !driver.has_label("Edit points"));
    assert_eq!(driver.app.objects().len(), 2);
}

#[test]
fn stage4_edit_points_needs_one_path_and_selects_it_again() {
    for by_key in [true, false] {
        let mut driver = Driver::with_selected_line();
        if by_key {
            driver.key(CTRL, Key::E);
        } else {
            driver.choose("Object");
            driver.choose("Edit points");
        }
        assert!(driver.editing());
        assert!(driver.selected().is_empty());
        driver.drag(C, D, NONE);
        driver.click(OUTSIDE, SELECT);
        assert!(!driver.editing());
        assert_eq!(driver.selected(), [0]);
        assert_eq!(driver.app.tool(), Tool::Select);
    }
    let mut driver = Driver::with_line();
    driver.key(NONE, Key::F6);
    driver.key(CTRL, Key::E);
    assert!(!driver.editing());
}

#[test]
fn stage4_a_session_is_one_undo_step_if_it_changes_anything() {
    let mut driver = Driver::with_selected_line();
    let before = driver.app.objects().to_vec();
    driver.key(CTRL, Key::E);
    driver.drag(B, D, NONE);
    driver.drag(A, B, NONE);
    assert!(!driver.app.can_undo());
    assert_eq!(driver.end(0, 0), driver.in_drawing(B));
    driver.click(OUTSIDE, SELECT);
    let after = driver.app.objects().to_vec();
    driver.key(NONE, Key::F8);
    assert_eq!(driver.app.objects(), before);
    assert_eq!(driver.selected(), [0]);
    driver.key(NONE, Key::F9);
    assert_eq!(driver.app.objects(), after);

    // A session that changes nothing is not a step, and what was undone can still be redone.
    driver.key(CTRL, Key::E);
    driver.click(OUTSIDE, SELECT);
    driver.key(NONE, Key::F8);
    assert_eq!(driver.app.objects(), before);
    driver.key(CTRL, Key::E);
    driver.click(OUTSIDE, SELECT);
    driver.key(NONE, Key::F9);
    assert_eq!(driver.app.objects(), after);
}

#[test]
fn stage4_undo_keys_reverse_each_change_to_the_points() {
    let mut driver = Driver::with_selected_line();
    driver.key(CTRL, Key::E);
    driver.drag(B, D, NONE);
    driver.drag(A, B, NONE);
    // `F8` does nothing here in `!Draw`.
    driver.key(NONE, Key::F8);
    assert_eq!(driver.end(0, 0), driver.in_drawing(A));
    assert_eq!(driver.end(0, 1), driver.in_drawing(D));
    driver.key(CTRL, Key::Z);
    driver.key(CTRL, Key::Z);
    // It does not go back further than the start of editing.
    assert!(driver.editing());
    assert_eq!(driver.end(0, 1), driver.in_drawing(B));
    driver.key(CTRL, Key::Y);
    assert_eq!(driver.end(0, 1), driver.in_drawing(D));
    driver.click(OUTSIDE, SELECT);
    let bbox = driver.path(0).bbox;
    assert!(f64::from(bbox.x1) >= driver.in_drawing(D).0);
}

#[test]
fn stage4_changing_tool_while_editing_keeps_the_path_when_undone() {
    let mut driver = Driver::with_selected_line();
    driver.key(CTRL, Key::E);
    driver.drag(B, D, NONE);
    driver.key(CTRL, Key::F7);
    assert!(!driver.editing() && driver.selected().is_empty());
    assert_eq!(driver.app.tool(), Tool::Text);
    driver.key(NONE, Key::F8);
    assert_eq!(driver.app.tool(), Tool::Select);
    assert_eq!(driver.end(0, 1), driver.in_drawing(D));
    driver.key(NONE, Key::F8);
    assert_eq!(driver.end(0, 1), driver.in_drawing(B));
    // Choosing the tool that is already in use finishes as well.
    driver.key(CTRL, Key::E);
    driver.key(NONE, Key::F6);
    assert!(!driver.editing());
}

/// As a click with Select does. In `!Draw` nothing is selected then.
#[test]
fn stage4_choosing_select_while_editing_selects_the_path_again() {
    let mut driver = Driver::with_selected_line();
    driver.key(CTRL, Key::E);
    assert!(driver.selected().is_empty());
    driver.key(NONE, Key::F6);
    assert!(!driver.editing());
    assert_eq!(driver.selected(), [0]);
    // Another tool still clears the selection.
    driver.key(CTRL, Key::E);
    driver.key(CTRL, Key::F7);
    assert!(!driver.editing() && driver.selected().is_empty());
}

#[test]
fn stage4_path_edit_keys_change_the_picked_segment_like_draw() {
    let mut driver = Driver::with_line();
    driver.edit_at(B);
    driver.key(CTRL, Key::F8);
    assert_eq!(driver.kinds(0), "MCL");
    driver.key(CTRL, Key::F9);
    assert_eq!(driver.kinds(0), "MLL");
    driver.key(NONE, Key::F7);
    assert_eq!(driver.kinds(0), "MLLL");
    driver.frame(CTRL, vec![Event::Copy]);
    assert_eq!(driver.kinds(0), "MLLLL");
    for (modifiers, key) in [
        (NONE, Key::Delete),
        (NONE, Key::Backspace),
        (CTRL, Key::K),
        (SHIFT, Key::F8),
    ] {
        let count = driver.kinds(0).len();
        driver.key(modifiers, key);
        let left = driver
            .app
            .objects()
            .first()
            .map_or(0, |_| driver.kinds(0).len());
        assert!(left == count - 1 || left == 0, "{key:?}");
    }
    // The tools have their own keys again.
    assert!(!driver.editing() && driver.app.objects().is_empty());
    driver.key(CTRL, Key::F8);
    assert!(matches!(driver.app.tool(), Tool::Path(tool) if tool.curved));
    for _ in 0..2 {
        driver.key(NONE, Key::F8);
    }
    assert_eq!(driver.kinds(0), "MLL");
}

#[test]
fn stage4_shift_turns_both_control_points_and_does_not_zoom() {
    let mut curve = BezPath::new();
    curve.move_to((60_000., 300_000.));
    curve.curve_to(
        (70_000., 320_000.),
        (80_000., 320_000.),
        (100_000., 300_000.),
    );
    curve.curve_to(
        (120_000., 280_000.),
        (130_000., 280_000.),
        (140_000., 300_000.),
    );
    for (modifiers, turns) in [(NONE, false), (SHIFT, true)] {
        let mut driver = Driver::open(std::slice::from_ref(&curve), 0);
        driver.key(CTRL, Key::F9);
        let middle = driver.on_screen(100_000, 300_000);
        driver.edit_at(middle);
        let zoom = driver.app.view().zoom().factor().value();
        let from = driver.on_screen(80_000, 320_000);
        driver.drag(from, from + vec2(0.0, 20.0), modifiers);
        let PathEl::CurveTo(c1, ..) = driver.path(1).path.elements()[2] else {
            panic!("not a curve");
        };
        assert_eq!((c1.x, c1.y) != (120_000., 280_000.), turns);
        assert_eq!(driver.app.view().zoom().factor().value(), zoom);
    }
}

#[test]
fn stage4_dragged_points_snap_to_a_locked_grid() {
    let mut driver = Driver::with_line();
    driver.edit_at(B);
    driver.key(SHIFT, Key::F1);
    driver.drag(B, D + vec2(3.0, 5.0), NONE);
    let (x, y) = driver.end(0, 1);
    let at = (x as i32, y as i32);
    assert_eq!(driver.app.view().resolved_grid().snap(at.0, at.1), at);
    assert_ne!(driver.end(0, 1), driver.in_drawing(D + vec2(3.0, 5.0)));
}

#[test]
fn stage4_escape_puts_a_dragged_point_back() {
    let mut driver = Driver::with_line();
    driver.edit_at(B);
    driver.button(B, SELECT, true, NONE);
    driver.frame(NONE, vec![Event::PointerMoved(C)]);
    driver.frame(NONE, vec![Event::PointerMoved(D)]);
    driver.key(NONE, Key::Escape);
    driver.frame(NONE, vec![Event::PointerMoved(A)]);
    driver.button(A, SELECT, false, NONE);
    assert!(driver.editing());
    assert_eq!(driver.end(0, 1), driver.in_drawing(B));

    // It was not a change, so undo reverses the one before it.
    driver.wait();
    driver.drag(B, C, NONE);
    driver.button(C, SELECT, true, NONE);
    driver.frame(NONE, vec![Event::PointerMoved(D)]);
    driver.frame(NONE, vec![Event::PointerMoved(A)]);
    driver.key(NONE, Key::Escape);
    driver.button(A, SELECT, false, NONE);
    driver.key(CTRL, Key::Z);
    assert_eq!(driver.end(0, 1), driver.in_drawing(B));
}

#[test]
fn stage4_a_click_moves_on_to_another_path_or_finishes() {
    let paths = [
        square(60_000, 300_000, 30_000),
        square(120_000, 300_000, 30_000),
    ];
    let mut driver = Driver::open(&paths, 0);
    driver.key(CTRL, Key::F9);
    let [left, right] = [75_000, 135_000].map(|x| driver.on_screen(x, 315_000));
    driver.edit_at(left);
    assert_eq!(driver.app.point_tool().unwrap().object(), 1);
    // Each path that was changed gets a new box, whichever is edited at the end.
    let corner = driver.on_screen(90_000, 330_000);
    driver.wait();
    driver.drag(corner, corner - vec2(0.0, 20.0), NONE);
    driver.click(right, SELECT);
    assert_eq!(driver.app.point_tool().unwrap().object(), 2);
    driver.wait();
    driver.click(right - vec2(0.0, 150.0), SELECT);
    assert!(!driver.editing());
    assert!(driver.path(1).bbox.y1 > 335_000);
    driver.key(NONE, Key::F8);
    assert_eq!(driver.path(1).bbox.y1, 330_000);
}

#[test]
fn stage4_editing_without_a_change_does_not_modify_the_drawing() {
    // `!Draw` saves boxes that differ by a few units from those of the port.
    let mut driver = Driver::open(&[square(60_000, 300_000, 30_000)], 5);
    driver.click(driver.on_screen(75_000, 315_000), SELECT);
    driver.key(CTRL, Key::E);
    assert!(driver.editing());
    driver.wait();
    driver.click(OUTSIDE, SELECT);
    assert!(!driver.editing() && !driver.app.is_modified());
}

#[test]
fn stage4_saving_while_editing_updates_the_box_and_goes_on() {
    let mut driver = Driver::with_line();
    driver.edit_at(B);
    driver.drag(B, D, NONE);
    let name = format!("plingdraw-points-save-{}.aff", std::process::id());
    let file = std::env::temp_dir().join(name);
    assert!(driver.app.save_file(&file));
    let saved = DrawDocument::parse(&std::fs::read(&file).unwrap()).unwrap();
    std::fs::remove_file(&file).unwrap();
    let path = saved.objects.iter().find_map(|object| match object {
        DrawObject::Path(path) => Some(path),
        _ => None,
    });
    assert!(f64::from(path.unwrap().bbox.x1) >= driver.in_drawing(D).0);
    assert!(driver.editing() && !driver.app.is_modified());
    driver.click(OUTSIDE, SELECT);
    assert!(!driver.app.is_modified());
}

#[test]
fn stage4_the_menu_at_the_pointer_is_about_the_point_there() {
    let mut driver = Driver::with_selected_line();
    driver.key(CTRL, Key::E);
    driver.click(B, MENU);
    driver.frames();
    assert!(driver.has_label("Flatten join") && !driver.has_label("Duplicate"));
    driver.choose("Add point");
    assert_eq!(driver.kinds(0), "MLLL");
    assert!(driver.editing());
    // It picks another point if there is one, and otherwise keeps it.
    for (at, picked) in [(C, C), (OUTSIDE, C), (A, A)] {
        driver.click(at, MENU);
        let point = driver.app.point_tool().unwrap();
        let (x, y) = point.coordinate(driver.app.objects()).unwrap();
        assert_eq!((x.into(), y.into()), driver.in_drawing(picked));
        driver.key(NONE, Key::Escape);
        driver.frames();
    }
    driver.click(C, SELECT);
    // The Object menu has the same entries.
    driver.choose("Object");
    driver.choose("Close path");
    assert_eq!(driver.kinds(0), "MLLLZ");
    // Without a grid, Snap to grid cannot be chosen.
    let before = driver.app.objects().to_vec();
    driver.key(SHIFT, Key::F5);
    assert_eq!(driver.app.objects(), before);
}

#[test]
fn stage4_a_coordinate_can_be_typed() {
    let mut driver = Driver::with_line();
    driver.edit_at(B);
    driver.key(NONE, Key::F5);
    driver.frames();
    assert!(driver.has_label("Inches") && driver.has_label("OK"));
    // With Ctrl, `egui` itself looks for `COMMAND`. The keys go to the window. X has the focus, and Tab goes to Y.
    for text in ["2", "3.5"] {
        driver.key(CTRL | Modifiers::COMMAND, Key::A);
        driver.frame(NONE, vec![Event::Text(text.into())]);
        driver.key(NONE, Key::Tab);
        driver.frames();
    }
    driver.choose("OK");
    assert!(!driver.has_label("OK"));
    assert_eq!(driver.end(0, 1), (2.0 * 46080.0, 3.5 * 46080.0));
    assert!(driver.editing());

    // What is not a number changes nothing, and Escape closes the window.
    driver.key(NONE, Key::F5);
    driver.frames();
    driver.key(CTRL | Modifiers::COMMAND, Key::A);
    driver.frame(NONE, vec![Event::Text("x".into())]);
    driver.key(NONE, Key::Enter);
    driver.frames();
    assert!(driver.has_label("Type a number in each box"));
    driver.key(NONE, Key::Escape);
    driver.frames();
    assert!(!driver.has_label("OK") && driver.editing());
    assert_eq!(driver.end(0, 1), (2.0 * 46080.0, 3.5 * 46080.0));
    // The keys go to the drawing again.
    driver.key(NONE, Key::F7);
    assert_eq!(driver.kinds(0), "MLLL");
}

#[test]
fn stage4_points_have_marks_and_the_picked_one_is_red() {
    let mut driver = Driver::with_line();
    driver.edit_at(B);
    driver.key(CTRL, Key::F8);
    let marks = |driver: &Driver, colour: Color32| -> Vec<Pos2> {
        let shapes = driver.shapes.iter().filter_map(|shape| match shape {
            Shape::Rect(rect) if rect.fill == colour => Some(rect.rect.center()),
            _ => None,
        });
        shapes.collect()
    };
    let near = |found: &[Pos2], wanted: &[Pos2]| {
        found.len() == wanted.len() && found.iter().zip(wanted).all(|(a, b)| a.distance(*b) < 1.0)
    };
    let ends = marks(&driver, Color32::from_rgb(0, 0xbb, 0xff));
    assert!(near(&ends, &[A, C]), "{ends:?}");
    assert!(near(&marks(&driver, RED), &[B]));
    let controls = marks(&driver, Color32::from_rgb(0xff, 0xbb, 0));
    assert!(near(&controls, &[A.lerp(B, 1. / 3.), A.lerp(B, 2. / 3.)]));
    driver.frame(NONE, vec![Event::PointerMoved(C)]);
    assert_eq!(driver.cursor, egui::CursorIcon::Grab);
    assert!(
        driver
            .labels
            .iter()
            .any(|(text, _)| text.starts_with("Drag points"))
    );
    driver.click(OUTSIDE, SELECT);
    driver.frames();
    assert!(marks(&driver, RED).is_empty());
}

#[test]
fn stage4_the_edited_path_is_only_shown_as_an_outline_like_draw() {
    let mut driver = Driver::with_line();
    // Another path, which stays.
    let (e, f) = (pos2(200.0, 400.0), pos2(300.0, 400.0));
    for at in [e, f] {
        driver.click(at, SELECT);
    }
    driver.key(NONE, Key::Enter);
    driver.wait();
    driver.key(NONE, Key::F6);
    driver.click(A + vec2(50.0, 50.0), SELECT);
    driver.wait();
    assert_eq!(driver.selected(), [0]);
    let (old, other, new) = (A.lerp(B, 0.5), e.lerp(f, 0.5), A.lerp(D, 0.5));
    assert!(driver.is_drawn(old) && driver.is_drawn(other));

    driver.choose("Object");
    driver.choose("Edit points");
    assert!(driver.editing());
    assert!(!driver.is_drawn(old) && driver.is_drawn(other));

    // While the button is down, the segment is not where it was.
    driver.button(B, SELECT, true, NONE);
    driver.frame(NONE, vec![Event::PointerMoved(B.lerp(D, 0.5))]);
    driver.frame(NONE, vec![Event::PointerMoved(D)]);
    assert_eq!(driver.end(0, 1), driver.in_drawing(D));
    assert!(!driver.is_drawn(old) && driver.is_drawn(other));
    driver.button(D, SELECT, false, NONE);
    driver.wait();

    // Where it is now, once editing is finished.
    driver.click(OUTSIDE, SELECT);
    driver.frames();
    assert!(!driver.editing());
    assert!(!driver.is_drawn(old) && driver.is_drawn(other) && driver.is_drawn(new));
}
