//! Stage 4: the line, curve, rectangle and ellipse tools in the app, without a window.
//!
//! What the tools draw is tested against `!Draw` in `stage3_path_entry.rs` and
//! `stage3_shape_entry.rs`. These tests are about the mouse, the keys, undo and styles.

use egui::{Color32, Event, Key, Modifiers, PointerButton, Pos2, pos2};
use kurbo::PathEl;
use plingdraw::app::PlingDrawApp;
use plingdraw::drawfile::{DrawColor, DrawDocument, DrawObject, OptionsObject, PathObject};
use plingdraw::history::Tool;
use plingdraw::path_entry::PathTool;
use plingdraw::shape_entry::ShapeTool;
use plingdraw::style::StyleChange;

const NONE: Modifiers = Modifiers::NONE;
const CTRL: Modifiers = Modifiers::CTRL;
const SELECT: PointerButton = PointerButton::Primary;
const RIGHT_BUTTON: PointerButton = PointerButton::Secondary;
const LINE: Tool = path_tool(false, false);
const RED: DrawColor = DrawColor::from_rgb(0xdd, 0, 0);

const fn path_tool(curved: bool, closed: bool) -> Tool {
    Tool::Path(PathTool { curved, closed })
}

struct Driver {
    app: PlingDrawApp,
    ctx: egui::Context,
    time: f64,
    labels: Vec<(String, egui::Rect)>,
    shapes: Vec<egui::Shape>,
}

impl Driver {
    fn new() -> Self {
        let mut driver = Self {
            app: PlingDrawApp::default(),
            ctx: egui::Context::default(),
            time: 0.0,
            labels: Vec::new(),
            shapes: Vec::new(),
        };
        driver.frames();
        driver
    }

    fn with_tool(modifiers: Modifiers, key: Key) -> Self {
        let mut driver = Self::new();
        driver.key(modifiers, key);
        driver
    }

    fn frame(&mut self, modifiers: Modifiers, events: Vec<Event>) {
        self.time += 0.05;
        let size = egui::vec2(1100.0, 600.0);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(self.time),
            modifiers,
            events,
            ..Default::default()
        };
        let output = self.ctx.run_ui(input, |ui| self.app.show(ui));
        let shapes = output.shapes.iter();
        let labels = shapes.filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => {
                let rect = text.galley.rect.translate(text.pos.to_vec2());
                Some((text.galley.text().to_owned(), rect))
            }
            _ => None,
        });
        self.labels = labels.collect();
        self.shapes = output.shapes.into_iter().map(|s| s.shape).collect();
    }

    fn frames(&mut self) {
        for _ in 0..3 {
            self.frame(NONE, vec![]);
        }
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

    fn press(&mut self, at: Pos2, button: PointerButton) {
        for pressed in [true, false] {
            let event = Event::PointerButton {
                pos: at,
                button,
                pressed,
                modifiers: NONE,
            };
            self.frame(NONE, vec![Event::PointerMoved(at), event]);
        }
    }

    fn click(&mut self, at: Pos2) {
        self.press(at, SELECT);
    }

    fn choose(&mut self, label: &str) {
        let found = self.labels.iter().rev().find(|(text, _)| text == label);
        let at = found.unwrap_or_else(|| panic!("no {label:?}: {:?}", self.labels));
        self.click(at.1.center());
        self.frames();
    }

    fn paths(&self) -> Vec<&PathObject> {
        let objects = self.app.objects().iter();
        objects
            .map(|object| match object {
                DrawObject::Path(path) => path,
                other => panic!("not a path: {other:?}"),
            })
            .collect()
    }

    /// The middles of the marks in the drawing with this colour.
    fn marks(&self, colour: Color32) -> Vec<Pos2> {
        let canvas = self.app.canvas_rect();
        let marks = self.shapes.iter().filter_map(|shape| match shape {
            egui::Shape::Rect(rect) if rect.fill == colour => Some(rect.rect.center()),
            _ => None,
        });
        marks.filter(|&at| canvas.contains(at)).collect()
    }

    /// Where a point of the window is in the drawing.
    fn in_drawing(&self, at: Pos2) -> (f64, f64) {
        let offset = (at - self.app.canvas_rect().min) * 2.0;
        let (x, y) = (f64::from(offset.x), f64::from(offset.y));
        let (x, y) = self.app.view().to_drawing(x, y);
        (x.into(), y.into())
    }
}

/// M, L, C or Z for each element.
fn kinds(path: &PathObject) -> String {
    let elements = path.path.elements().iter();
    elements
        .map(|element| match element {
            PathEl::MoveTo(_) => 'M',
            PathEl::LineTo(_) => 'L',
            PathEl::QuadTo(..) | PathEl::CurveTo(..) => 'C',
            PathEl::ClosePath => 'Z',
        })
        .collect()
}

const A: Pos2 = pos2(200.0, 200.0);
const B: Pos2 = pos2(300.0, 200.0);
const C: Pos2 = pos2(300.0, 300.0);

#[test]
fn stage4_lines_go_where_the_clicks_are_and_end_with_a_double_click() {
    let mut driver = Driver::with_tool(CTRL, Key::F9);
    assert_eq!(driver.app.tool(), LINE);
    for at in [A, B, C, C] {
        assert!(driver.app.objects().is_empty());
        driver.click(at);
    }
    let [path] = driver.paths()[..] else {
        panic!("{:?}", driver.app.objects());
    };
    assert_eq!(kinds(path), "MLL");
    let points = [A, B, C].map(|at| driver.in_drawing(at));
    let ends = path.path.elements().iter().filter_map(PathEl::end_point);
    assert!(ends.map(|p| (p.x, p.y)).eq(points));
    // The tool stays, and the whole path is one step.
    assert!(driver.app.draw_tool().is_empty());
    assert_eq!(driver.app.tool(), LINE);
    driver.key(NONE, Key::F8);
    assert!(driver.app.objects().is_empty());
    driver.key(NONE, Key::F8);
    assert_eq!(driver.app.tool(), Tool::Select);
    driver.key(NONE, Key::F9);
    driver.key(NONE, Key::F9);
    assert_eq!((driver.paths().len(), driver.app.tool()), (1, LINE));
    // The tool that came back with redo works.
    driver.click(A);
    assert!(!driver.app.draw_tool().is_empty());
}

#[test]
fn stage4_return_and_the_right_button_complete_a_path_and_escape_abandons_it() {
    let mut driver = Driver::with_tool(CTRL, Key::F8);
    driver.click(A);
    driver.click(B);
    assert!(driver.app.is_modified());
    driver.key(NONE, Key::Enter);
    assert_eq!(kinds(driver.paths()[0]), "MC");
    driver.click(A);
    driver.click(B);
    driver.press(C, RIGHT_BUTTON);
    assert_eq!(driver.paths().len(), 2);
    driver.click(A);
    driver.click(B);
    driver.key(NONE, Key::Escape);
    assert!(driver.app.draw_tool().is_empty());
    // One point is not a path.
    driver.click(A);
    driver.key(NONE, Key::Enter);
    assert_eq!(driver.paths().len(), 2);
}

#[test]
fn stage4_delete_and_undo_keys_remove_the_last_point() {
    let mut driver = Driver::with_tool(CTRL, Key::F9);
    for at in [A, B, C, A, B] {
        driver.click(at);
    }
    driver.key(NONE, Key::Delete);
    driver.key(NONE, Key::F8);
    driver.key(CTRL, Key::Z);
    driver.key(NONE, Key::Enter);
    assert_eq!(kinds(driver.paths()[0]), "ML");
}

#[test]
fn stage4_the_tools_menu_moves_closes_and_completes() {
    let mut driver = Driver::with_tool(CTRL, Key::F9);
    driver.click(A);
    driver.click(B);
    driver.choose("Tools");
    driver.choose("Move");
    for at in [A, B, C] {
        driver.click(at + egui::vec2(0.0, 150.0));
    }
    driver.choose("Tools");
    driver.choose("Auto-close");
    assert_eq!(driver.app.tool(), path_tool(false, true));
    driver.choose("Tools");
    driver.choose("Complete");
    assert_eq!(kinds(driver.paths()[0]), "MLMLLLZ");
}

#[test]
fn stage4_shapes_take_two_clicks_and_are_kept_when_the_tool_changes() {
    let mut driver = Driver::new();
    driver.choose("Tools");
    driver.choose("Rectangle");
    assert_eq!(driver.app.tool(), Tool::Shape(ShapeTool::Rectangle));
    driver.click(A);
    driver.frame(NONE, vec![Event::PointerMoved(B)]);
    assert!(driver.app.objects().is_empty());
    driver.click(C);
    let path = driver.paths()[0];
    let ((x0, y1), (x1, y0)) = (driver.in_drawing(A), driver.in_drawing(C));
    assert_eq!(kinds(path), "MLLLLZ");
    assert_eq!(path.path.control_box(), kurbo::Rect::new(x0, y0, x1, y1));

    driver.click(A);
    driver.frame(NONE, vec![Event::PointerMoved(C)]);
    driver.key(NONE, Key::F6);
    assert_eq!(driver.paths().len(), 2);
    // The shape and the change of tool are one step.
    driver.key(NONE, Key::F8);
    assert_eq!(driver.paths().len(), 1);
    assert_eq!(driver.app.tool(), Tool::Shape(ShapeTool::Rectangle));
}

/// The middle of a button of the toolbox, counted from the top.
fn button(driver: &Driver, index: usize) -> Pos2 {
    let panel = egui::containers::panel::PanelState::load(&driver.ctx, "toolbox".into());
    let rect = panel.unwrap().outer_rect;
    pos2(
        rect.center().x,
        rect.top() + 4.0 + 28.0 * index as f32 + 13.0,
    )
}

#[test]
fn stage4_each_button_of_the_toolbox_chooses_its_tool() {
    let mut driver = Driver::new();
    for (index, tool) in [
        (0, path_tool(false, false)),
        (1, path_tool(false, true)),
        (2, path_tool(true, false)),
        (3, path_tool(true, true)),
        (5, Tool::Shape(ShapeTool::Ellipse)),
        (6, Tool::Shape(ShapeTool::Rectangle)),
        (7, Tool::Text),
        (8, Tool::Select),
    ] {
        let at = button(&driver, index);
        driver.click(at);
        assert_eq!(driver.app.tool(), tool);
    }
    // Nothing behind the toolbox was clicked.
    assert!(driver.app.objects().is_empty());
}

#[test]
fn stage4_the_move_button_starts_another_part_of_the_path() {
    let mut driver = Driver::with_tool(CTRL, Key::F9);
    let at = button(&driver, 4);
    driver.click(at);
    for points in [[A, B], [C, A]] {
        for point in points {
            driver.click(point);
        }
        driver.click(at);
    }
    driver.key(NONE, Key::Enter);
    assert_eq!(kinds(driver.paths()[0]), "MLML");
    assert_eq!(driver.app.tool(), LINE);
}

#[test]
fn stage4_the_toolbox_can_be_hidden() {
    let mut driver = Driver::new();
    let shown = driver.app.canvas_rect().left();
    driver.key(CTRL, Key::F1);
    driver.frames();
    // The buttons fit.
    assert!(shown >= 40.0 && driver.app.canvas_rect().left() == 0.0);
}

#[test]
fn stage4_a_path_goes_on_with_the_other_path_tool() {
    let mut driver = Driver::with_tool(CTRL, Key::F9);
    driver.click(A);
    driver.click(B);
    driver.key(CTRL, Key::F8);
    driver.click(C);
    driver.key(NONE, Key::Enter);
    assert_eq!(kinds(driver.paths()[0]), "MLC");
}

#[test]
fn stage4_a_path_keeps_the_style_it_was_started_with_like_draw() {
    let mut driver = Driver::with_tool(CTRL, Key::F9);
    driver.app.change_style(&[StyleChange::LineColour(RED)]);
    driver.click(A);
    driver.app.change_style(&[StyleChange::LineWidth(1280)]);
    driver.click(B);
    driver.key(NONE, Key::Enter);
    driver.click(A);
    driver.click(B);
    driver.key(NONE, Key::Enter);
    let styles = driver.paths().into_iter();
    let styles: Vec<_> = styles.map(|p| (p.outline, p.outline_width)).collect();
    assert_eq!(styles, [(RED, 0), (RED, 1280)]);
}

#[test]
fn stage4_points_snap_to_a_locked_grid() {
    let mut driver = Driver::with_tool(CTRL, Key::F9);
    driver.key(Modifiers::SHIFT, Key::F1);
    driver.click(A + egui::vec2(3.0, 5.0));
    driver.click(C);
    driver.key(NONE, Key::Enter);
    let grid = driver.app.view().resolved_grid();
    for end in driver.paths()[0].path.elements() {
        let p = end.end_point().unwrap();
        let p = (p.x as i32, p.y as i32);
        assert_eq!(grid.snap(p.0, p.1), p);
    }
}

#[test]
fn stage4_saving_completes_the_path_and_keeps_the_tool() {
    let mut driver = Driver::with_tool(CTRL, Key::F8);
    driver.click(A);
    driver.click(B);
    let file = std::env::temp_dir().join(format!("plingdraw-tools-{}.aff", std::process::id()));
    assert!(driver.app.save_file(&file));
    let saved = DrawDocument::parse(&std::fs::read(&file).unwrap()).unwrap();
    std::fs::remove_file(&file).unwrap();
    let paths = |o: &&DrawObject| matches!(o, DrawObject::Path(_));
    assert_eq!(saved.objects.iter().filter(paths).count(), 1);
    let options = saved.objects.iter().find_map(|object| match object {
        DrawObject::Options(options) => Some(options),
        _ => None,
    });
    // Open curves.
    assert_eq!(options.map(|o: &OptionsObject| o.entry_mode), Some(1 << 2));
    assert!(!driver.app.is_modified());
}

#[test]
fn stage4_placed_points_have_marks_while_a_path_is_entered() {
    const END: Color32 = Color32::from_rgb(0, 0xbb, 0xff);
    const CONTROL: Color32 = Color32::from_rgb(0xff, 0xbb, 0);
    let near = |found: &[Pos2], wanted: &[Pos2]| {
        found.len() == wanted.len() && found.iter().zip(wanted).all(|(a, b)| a.distance(*b) < 1.0)
    };

    let mut driver = Driver::with_tool(CTRL, Key::F9);
    driver.click(A);
    driver.click(B);
    driver.frame(NONE, vec![Event::PointerMoved(C)]);
    // Not the end that follows the pointer.
    let ends = driver.marks(END);
    assert!(near(&ends, &[A, B]), "{ends:?}");
    assert!(driver.marks(CONTROL).is_empty());
    driver.key(NONE, Key::Delete);
    assert!(near(&driver.marks(END), &[A]));
    driver.click(B);
    driver.key(NONE, Key::Enter);
    driver.frames();
    assert!(driver.marks(END).is_empty());

    // Of a curve, also the control points that change as the pointer moves.
    let mut driver = Driver::with_tool(CTRL, Key::F8);
    driver.click(A);
    driver.frame(NONE, vec![Event::PointerMoved(B)]);
    assert!(near(&driver.marks(END), &[A]));
    let controls = driver.marks(CONTROL);
    assert!(near(&controls, &[A.lerp(B, 1. / 3.)]), "{controls:?}");
    driver.click(B);
    driver.frame(NONE, vec![Event::PointerMoved(C)]);
    assert!(near(&driver.marks(END), &[A, B]));
    assert_eq!(driver.marks(CONTROL).len(), 2);

    // Shapes have none.
    driver.key(NONE, Key::Escape);
    driver.choose("Tools");
    driver.choose("Rectangle");
    driver.click(A);
    driver.frame(NONE, vec![Event::PointerMoved(C)]);
    assert!(driver.marks(END).is_empty() && driver.marks(CONTROL).is_empty());
}
