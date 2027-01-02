//! Stage 4: the Select menu, its keys and the clipboard, without a window.

use egui::{Event, Key, Modifiers, OutputCommand, PointerButton, Pos2, pos2};
use kurbo::Shape;
use plingdraw::app::PlingDrawApp;
use plingdraw::desktop_clipboard::{Copied, DRAWFILE, DesktopClipboard};
use plingdraw::drawfile::{
    DrawBBox, DrawColor, DrawDocument, DrawObject, FontEntry, OptionsObject, PathObject, PathStyle,
    TextObject,
};
use plingdraw::history::Tool;
use plingdraw::transform::TransformEntry;
use std::cell::RefCell;
use std::rc::Rc;

const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;
const CTRL: Modifiers = Modifiers::CTRL;
const BOXES: [(i32, i32); 3] = [(100_000, 300_000), (160_000, 300_000), (220_000, 310_000)];
const SIZE: i32 = 30_000;

struct Driver {
    app: PlingDrawApp,
    ctx: egui::Context,
    time: f64,
    labels: Vec<(String, egui::Rect)>,
    /// The text on the desktop's clipboard.
    clipboard: String,
}

impl Driver {
    fn new() -> Self {
        let mut driver = Self {
            app: PlingDrawApp::default(),
            ctx: egui::Context::default(),
            time: 0.0,
            labels: Vec::new(),
            clipboard: String::new(),
        };
        driver.frames();
        driver
    }

    /// Opens a drawing with these objects after its first few.
    fn open(objects: Vec<DrawObject>) -> Self {
        let document = DrawDocument {
            major_version: 201,
            minor_version: 0,
            creator: *b"plingdraw   ",
            bbox: square(0).bbox(),
            objects,
        };
        let file = std::env::temp_dir().join(format!(
            "plingdraw-select-{}-{:?}.aff",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::write(&file, document.to_bytes()).unwrap();
        let mut driver = Self::new();
        driver.app.load_file(&file);
        std::fs::remove_file(&file).unwrap();
        driver.frames();
        driver
    }

    /// Options at index 0, then three squares.
    fn with_squares() -> Self {
        let options = DrawObject::Options(OptionsObject::default());
        Self::open(vec![options, square(0), square(1), square(2)])
    }

    fn frame(&mut self, modifiers: Modifiers, events: Vec<Event>) {
        self.time += 0.05;
        let size = egui::vec2(960.0, 600.0);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(self.time),
            modifiers,
            events,
            ..Default::default()
        };
        let output = self.ctx.run_ui(input, |ui| self.app.show(ui));
        for command in output.platform_output.commands {
            if let OutputCommand::CopyText(text) = command {
                self.clipboard = text;
            }
        }
        let shapes = output.shapes.iter();
        let labels = shapes.filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => {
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

    fn key(&mut self, modifiers: Modifiers, key: Key) {
        // `egui-winit` turns these into other events, and leaves out an empty clipboard.
        let event = match key {
            Key::X if modifiers == CTRL => Event::Cut,
            Key::C if modifiers == CTRL => Event::Copy,
            Key::V if modifiers == CTRL && self.clipboard.is_empty() => return,
            Key::V if modifiers == CTRL => Event::Paste(self.clipboard.clone()),
            _ => Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            },
        };
        self.frame(modifiers, vec![event]);
    }

    fn click(&mut self, at: Pos2) {
        self.click_with(at, PointerButton::Primary);
    }

    fn click_with(&mut self, at: Pos2, button: PointerButton) {
        for pressed in [true, false] {
            let event = Event::PointerButton {
                pos: at,
                button,
                pressed,
                modifiers: NONE,
            };
            self.frame(NONE, vec![Event::PointerMoved(at), event]);
        }
        self.frames();
    }

    fn choose(&mut self, label: &str) {
        let found = self.labels.iter().rev().find(|(text, _)| text == label);
        let at = found.unwrap_or_else(|| panic!("no {label:?}: {:?}", self.labels));
        self.click(at.1.center());
    }

    fn picked(&self) -> Vec<usize> {
        self.app.select_tool().selection().objects().to_vec()
    }

    /// Where the bottom left of each object is, leaving out the options.
    fn corners(&self) -> Vec<(i32, i32)> {
        let objects = self.app.objects().iter();
        let drawn = objects.filter(|o| !matches!(o, DrawObject::Options(_)));
        drawn.map(|o| (o.bbox().x0, o.bbox().y0)).collect()
    }
}

trait Boxed {
    fn bbox(&self) -> DrawBBox;
}

impl Boxed for DrawObject {
    fn bbox(&self) -> DrawBBox {
        match self {
            DrawObject::Path(path) => path.bbox,
            DrawObject::Group(group) => group.bbox,
            other => panic!("not expected: {other:?}"),
        }
    }
}

fn square(index: usize) -> DrawObject {
    let (x0, y0) = BOXES[index];
    let bbox = DrawBBox {
        x0,
        y0,
        x1: x0 + SIZE,
        y1: y0 + SIZE,
    };
    let rect = kurbo::Rect::new(x0.into(), y0.into(), bbox.x1.into(), bbox.y1.into());
    DrawObject::Path(PathObject {
        bbox,
        fill: DrawColor::BLACK,
        outline: DrawColor::TRANSPARENT,
        outline_width: 0,
        style: PathStyle::default(),
        path: rect.to_path(1.0),
    })
}

/// A quick tap on a touchpad can be pressed and released between two frames.
#[test]
fn stage4_a_click_within_one_frame_selects() {
    let mut driver = Driver::with_squares();
    for index in [0, 2] {
        let at = on_screen(&driver, index);
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: NONE,
        };
        driver.frame(NONE, vec![Event::PointerMoved(at)]);
        driver.frame(NONE, vec![button(true), button(false)]);
        driver.frames();
        assert_eq!(driver.picked(), [index + 1]);
    }
}

#[test]
fn stage4_select_menu_keys_work_and_each_is_one_undo_step() {
    let keys = [
        (CTRL, Key::D),
        (CTRL, Key::X),
        (NONE, Key::Delete),
        (NONE, Key::Backspace),
        (CTRL, Key::K),
        (SHIFT, Key::F8),
        (CTRL, Key::G),
        (NONE, Key::F4),
    ];
    for (modifiers, key) in keys {
        let mut driver = Driver::with_squares();
        driver.key(CTRL, Key::A);
        assert_eq!(driver.picked(), [1, 2, 3]);
        let all = driver.picked();
        let before = driver.app.objects().to_vec();
        driver.key(modifiers, key);
        let after = driver.app.objects().to_vec();
        assert_ne!(after, before, "{key:?}");
        let picked = driver.picked();
        driver.key(NONE, Key::F8);
        assert_eq!(driver.app.objects(), before, "{key:?}");
        assert_eq!(driver.picked(), all, "{key:?}");
        driver.key(NONE, Key::F9);
        assert_eq!(driver.app.objects(), after, "{key:?}");
        assert_eq!(driver.picked(), picked, "{key:?}");
    }
}

/// The middle of a square on the screen, given by its place in [`BOXES`].
fn on_screen(driver: &Driver, index: usize) -> Pos2 {
    let (x, y) = BOXES[index];
    let middle = (f64::from(x + SIZE / 2), f64::from(y + SIZE / 2));
    let at = driver.app.view().transform(0.5).map_point(middle.into());
    driver.app.canvas_rect().min + egui::vec2(at.x as f32, at.y as f32)
}

fn pick(driver: &mut Driver, index: usize) {
    driver.click(on_screen(driver, index));
}

#[test]
fn stage4_front_and_back_change_the_order() {
    let mut driver = Driver::with_squares();
    pick(&mut driver, 0);
    assert_eq!(driver.picked(), [1]);
    driver.key(CTRL, Key::F);
    assert_eq!(driver.corners(), [BOXES[1], BOXES[2], BOXES[0]]);
    assert_eq!(driver.picked(), [3]);
    driver.key(CTRL, Key::B);
    assert_eq!(driver.corners(), BOXES);
    // Nothing changes, so there is no step.
    driver.key(CTRL | SHIFT, Key::F4);
    driver.key(NONE, Key::F8);
    assert_eq!(driver.corners(), [BOXES[1], BOXES[2], BOXES[0]]);
    driver.key(NONE, Key::F8);
    assert_eq!(driver.corners(), BOXES);
    assert_eq!(driver.picked(), [1]);
}

#[test]
fn stage4_duplicate_moves_the_copy_and_is_a_zoom_key_without_a_selection() {
    let mut driver = Driver::with_squares();
    pick(&mut driver, 0);
    driver.key(CTRL, Key::D);
    let (x, y) = BOXES[0];
    assert_eq!(driver.corners()[3], (x + 9072, y - 9072));
    assert_eq!(driver.picked(), [4]);

    driver.key(SHIFT, Key::F6);
    assert!(driver.picked().is_empty());
    driver.app.undo();
    assert_eq!(driver.picked(), [4]);
    driver.app.redo();
    let count = driver.app.objects().len();
    driver.choose("View");
    driver.choose("Zoom 1:1");
    driver.choose("Zoom in");
    assert_ne!(driver.app.view().zoom().factor().value(), 1.0);
    driver.key(NONE, Key::Escape);
    driver.frames();
    driver.key(CTRL, Key::D);
    assert_eq!(driver.app.view().zoom().factor().value(), 1.0);
    assert_eq!(driver.app.objects().len(), count);
}

#[test]
fn stage4_cut_and_paste_go_through_the_desktop_clipboard() {
    let mut driver = Driver::with_squares();
    driver.key(CTRL, Key::C);
    assert!(driver.clipboard.is_empty(), "nothing is selected");
    pick(&mut driver, 1);
    driver.key(CTRL, Key::X);
    assert!(!driver.clipboard.is_empty());
    assert_eq!(driver.corners(), [BOXES[0], BOXES[2]]);

    // At the pointer, which is still in the middle of where the square was.
    driver.key(CTRL, Key::V);
    let (x, y) = driver.corners()[2];
    assert!((x - BOXES[1].0 - SIZE / 2).abs() <= 512, "{x}");
    assert!((y - BOXES[1].1 - SIZE / 2).abs() <= 512, "{y}");
    assert_eq!(driver.picked(), [3]);
    driver.key(NONE, Key::F8);
    assert_eq!(driver.corners(), [BOXES[0], BOXES[2]]);

    // Something else was copied since.
    driver.clipboard = "shopping list".to_owned();
    driver.key(CTRL, Key::V);
    assert_eq!(driver.corners(), [BOXES[0], BOXES[2]]);
}

/// A clipboard for several windows.
#[derive(Clone, Default)]
struct SharedClipboard(Rc<RefCell<Copied>>);

impl DesktopClipboard for SharedClipboard {
    fn set(&mut self, copied: Copied) -> bool {
        *self.0.borrow_mut() = copied;
        true
    }

    fn text(&mut self) -> Option<String> {
        Some(self.0.borrow().text.clone())
    }

    fn drawing(&mut self) -> Option<Vec<u8>> {
        let copied = self.0.borrow();
        let file = copied.files.iter().find(|(kind, _)| *kind == DRAWFILE)?;
        Some(file.1.clone())
    }
}

#[test]
fn stage4_objects_can_be_copied_to_another_window_or_program() {
    let clipboard = SharedClipboard::default();
    let (mut from, mut to) = (Driver::with_squares(), Driver::with_squares());
    from.app.set_desktop_clipboard(clipboard.clone());
    to.app.set_desktop_clipboard(clipboard.clone());
    let count = to.app.objects().len();
    let paste = |driver: &mut Driver| {
        driver.clipboard = clipboard.0.borrow().text.clone();
        driver.key(CTRL, Key::V);
    };

    pick(&mut from, 1);
    from.key(CTRL, Key::C);
    assert!(
        from.clipboard.is_empty(),
        "`egui` would replace the objects"
    );
    let kinds: Vec<_> = clipboard.0.borrow().files.iter().map(|f| f.0).collect();
    assert_eq!(kinds, [DRAWFILE, "image/svg+xml", "image/png"]);
    paste(&mut to);
    assert_eq!(to.app.objects().len(), count + 1);
    to.app.undo();

    // A line being typed is completed, and does not get the text that is there as well.
    to.key(CTRL, Key::F7);
    to.click(Pos2::new(300.0, 300.0));
    to.frame(NONE, vec![Event::Text("typed".into())]);
    paste(&mut to);
    assert_eq!(to.app.objects().len(), count + 2);
    let typed = |object: &DrawObject| matches!(object, DrawObject::Text(t) if t.text == "typed");
    assert!(to.app.objects().iter().any(typed));

    // What the other window copied before is out of date.
    *clipboard.0.borrow_mut() = Copied {
        text: "shopping list".into(),
        files: Vec::new(),
    };
    for driver in [&mut from, &mut to] {
        let count = driver.app.objects().len();
        paste(driver);
        driver.frames();
        assert_eq!(driver.app.objects().len(), count);
        let message = "There are no objects on the clipboard";
        assert!(driver.labels.iter().any(|(text, _)| text == message));
    }

    // Damaged files from other programs are refused.
    let count = to.app.objects().len();
    clipboard.0.borrow_mut().files = vec![(DRAWFILE, b"Draw and not much more".to_vec())];
    paste(&mut to);
    assert_eq!(to.app.objects().len(), count);
}

/// The clipboard outlives the drawing. The only objects in one go where they came from.
#[test]
fn stage4_objects_can_be_pasted_in_a_new_drawing_with_their_font() {
    let text = DrawObject::Text(TextObject {
        bbox: square(0).bbox(),
        fill: DrawColor::BLACK,
        background_hint: DrawColor::WHITE,
        font_id: 7,
        font_size_x: 8192,
        font_size_y: 8192,
        baseline_x: BOXES[0].0,
        baseline_y: BOXES[0].1,
        text: "abc".to_owned(),
    });
    let fonts = DrawObject::FontTable(vec![FontEntry {
        id: 7,
        name: "Trinity.Medium".to_owned(),
    }]);
    let mut driver = Driver::open(vec![fonts, text.clone()]);
    driver.key(CTRL, Key::A);
    driver.key(NONE, Key::F7);
    driver.app.new_drawing();
    assert!(!driver.app.is_modified());
    // Nothing to do, and nothing that would need saving.
    driver.key(NONE, Key::Delete);
    driver.key(CTRL, Key::A);
    assert!(!driver.app.is_modified() && !driver.app.can_undo());

    driver.key(CTRL, Key::V);
    let pasted: Vec<_> = driver
        .app
        .objects()
        .iter()
        .filter_map(|object| match object {
            DrawObject::Text(text) => Some(text.clone()),
            _ => None,
        })
        .collect();
    let [pasted] = pasted.as_slice() else {
        panic!("{pasted:?}");
    };
    assert_eq!((pasted.baseline_x, pasted.baseline_y), BOXES[0]);

    let file = std::env::temp_dir().join(format!("plingdraw-paste-{}.aff", std::process::id()));
    assert!(driver.app.save_file(&file));
    let saved = DrawDocument::parse(&std::fs::read(&file).unwrap()).unwrap();
    std::fs::remove_file(&file).unwrap();
    let font = FontEntry {
        id: pasted.font_id,
        name: "Trinity.Medium".to_owned(),
    };
    assert_eq!(saved.objects[0], DrawObject::FontTable(vec![font]));
}

#[test]
fn stage4_nothing_is_arranged_during_a_drag() {
    let mut driver = Driver::with_squares();
    pick(&mut driver, 0);
    let from = on_screen(&driver, 0);
    let press = Event::PointerButton {
        pos: from,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: NONE,
    };
    driver.frame(NONE, vec![Event::PointerMoved(from), press]);
    driver.frame(
        NONE,
        vec![Event::PointerMoved(from + egui::vec2(30.0, 0.0))],
    );
    assert!(driver.app.select_tool().is_dragging());
    let before = driver.app.objects().to_vec();
    for (modifiers, key) in [
        (NONE, Key::Delete),
        (CTRL, Key::A),
        (CTRL, Key::X),
        (CTRL, Key::D),
    ] {
        driver.key(modifiers, key);
        assert_eq!(driver.app.objects(), before);
        assert_eq!(driver.picked(), [1]);
    }
}

#[test]
fn stage4_delete_removes_letters_while_typing_and_objects_otherwise() {
    let mut driver = Driver::with_squares();
    driver.key(NONE, Key::Tab);
    driver.click(pos2(300.0, 300.0));
    driver.frame(NONE, vec![Event::Text("ab".into())]);
    driver.key(NONE, Key::Backspace);
    driver.key(NONE, Key::Delete);
    assert_eq!(driver.corners(), BOXES);
    assert!(!driver.app.text_entry().is_empty());

    // Everything can be selected from here, which changes the tool.
    driver.key(NONE, Key::Escape);
    driver.key(CTRL, Key::A);
    assert_eq!(driver.app.tool(), Tool::Select);
    driver.key(NONE, Key::Delete);
    assert!(driver.corners().is_empty());
}

#[test]
fn stage4_the_object_menu_groups_justifies_and_blends() {
    let mut driver = Driver::with_squares();
    driver.key(CTRL, Key::A);
    driver.choose("Object");
    driver.choose("Group");
    assert_eq!(driver.corners(), [BOXES[0]]);
    driver.choose("Object");
    let ctrl = if cfg!(target_os = "macos") {
        "Cmd"
    } else {
        "Ctrl"
    };
    driver.choose(&format!("Justify  {ctrl}+J"));
    driver.choose("Bottom");
    driver.key(CTRL, Key::U);
    let bottom = BOXES[0].1;
    assert!(driver.corners().iter().all(|corner| corner.1 == bottom));
    driver.key(NONE, Key::F8);
    driver.key(NONE, Key::F8);
    driver.key(CTRL, Key::U);
    assert_eq!(driver.corners(), BOXES);

    // The key repeats the last choice.
    driver.key(CTRL, Key::G);
    driver.key(CTRL, Key::J);
    driver.key(SHIFT, Key::F4);
    assert!(driver.corners().iter().all(|corner| corner.1 == bottom));

    let mut driver = Driver::open(vec![square(0), square(1)]);
    driver.key(CTRL, Key::A);
    driver.key(CTRL, Key::G);
    driver.choose("Object");
    driver.choose("Interpolate");
    driver.choose("OK");
    let objects = driver.app.objects();
    let Some(DrawObject::Group(group)) = objects.last() else {
        panic!("{objects:?}");
    };
    assert_eq!(group.children.len(), 8);
}

#[test]
fn stage4_snap_to_grid_needs_a_grid() {
    let mut driver = Driver::with_squares();
    driver.key(CTRL, Key::A);
    driver.key(SHIFT, Key::F5);
    assert_eq!(driver.corners(), BOXES);
    driver.key(NONE, Key::F1);
    driver.key(SHIFT, Key::F5);
    assert_ne!(driver.corners(), BOXES);
    for (x, y) in driver.corners() {
        assert_eq!(driver.app.view().resolved_grid().snap(x, y), (x, y));
    }
}

#[test]
fn stage4_keys_in_a_box_do_not_change_the_drawing() {
    let mut driver = Driver::with_squares();
    pick(&mut driver, 0);
    driver.choose("View");
    driver.choose("Zoom 1:1");
    // Clicking on a number lets one be typed.
    driver.choose("1");
    assert!(driver.ctx.egui_wants_keyboard_input());
    driver.key(NONE, Key::Backspace);
    driver.key(NONE, Key::Delete);
    driver.key(CTRL, Key::A);
    driver.key(CTRL, Key::X);
    assert_eq!(driver.corners(), BOXES);
    assert_eq!(driver.picked(), [1]);
}

#[test]
fn stage4_pasting_keeps_the_original_and_moves_each_copy() {
    for locked in [false, true] {
        let mut driver = Driver::with_squares();
        if locked {
            driver.key(SHIFT, Key::F1);
        }
        let by = driver.app.view().resolved_grid().nudge(locked);
        let moved = |times: i32| (BOXES[0].0 + by.0 * times, BOXES[0].1 + by.1 * times);
        pick(&mut driver, 0);
        driver.key(CTRL, Key::C);
        driver.key(CTRL, Key::V);
        assert_eq!(driver.corners()[..3], BOXES);
        assert_eq!(driver.corners()[3..], [moved(1)]);
        assert_eq!(driver.picked(), [4]);
        driver.key(CTRL, Key::V);
        assert_eq!(driver.corners()[3..], [moved(1), moved(2)]);
        assert_eq!(driver.picked(), [5]);

        driver.key(CTRL, Key::Z);
        driver.key(CTRL, Key::Z);
        assert_eq!(driver.corners(), BOXES);
        assert_eq!(driver.picked(), [1]);
    }
}

#[test]
fn stage4_pasting_objects_completes_the_line_being_typed() {
    let mut driver = Driver::with_squares();
    pick(&mut driver, 0);
    driver.key(CTRL, Key::C);
    driver.key(NONE, Key::Tab);
    driver.click(pos2(300.0, 300.0));
    driver.frame(NONE, vec![Event::Text("kept".into())]);
    driver.key(CTRL, Key::V);
    assert!(driver.app.text_entry().is_empty());
    let is_line = |object: &DrawObject| matches!(object, DrawObject::Text(t) if t.text == "kept");
    // The options, three squares, the line and the copy.
    assert_eq!(driver.app.objects().len(), 6);
    assert!(driver.app.objects().iter().any(is_line));
    assert_eq!(driver.app.tool(), Tool::Text);
    // They are two steps.
    driver.key(CTRL, Key::Z);
    assert_eq!(driver.app.objects().len(), 5);
    assert!(driver.app.objects().iter().any(is_line));
}

fn typed(driver: &Driver) -> Option<String> {
    let line = driver.app.text_entry();
    line.preview(&plingdraw::transform::NoFonts)
        .map(|line| line.text)
}

#[test]
fn stage4_ctrl_z_and_ctrl_y_undo_and_redo() {
    let mut driver = Driver::with_squares();
    for (modifiers, key) in [(CTRL, Key::Y), (CTRL | SHIFT, Key::Z)] {
        driver.key(CTRL, Key::A);
        driver.key(NONE, Key::Delete);
        assert!(driver.corners().is_empty());
        driver.key(CTRL, Key::Z);
        assert_eq!(driver.corners(), BOXES);
        driver.key(modifiers, key);
        assert!(driver.corners().is_empty());
        driver.key(CTRL, Key::Z);
    }
}

/// `!Draw` undoes nothing while there is a caret.
#[test]
fn stage4_undo_keys_remove_letters_while_typing() {
    let mut driver = Driver::with_squares();
    driver.key(NONE, Key::Tab);
    driver.click(pos2(300.0, 300.0));
    driver.frame(NONE, vec![Event::Text("abc".into())]);
    driver.key(NONE, Key::F8);
    assert_eq!(typed(&driver).as_deref(), Some("ab"));
    driver.key(CTRL, Key::Z);
    assert_eq!(typed(&driver).as_deref(), Some("a"));
    driver.choose("Edit");
    driver.choose("Undo");
    assert_eq!(typed(&driver).as_deref(), Some(""));
    // Then the caret, and then what was done before.
    driver.key(CTRL, Key::Z);
    assert_eq!((typed(&driver), driver.app.tool()), (None, Tool::Text));
    driver.key(CTRL, Key::Z);
    assert_eq!(driver.app.tool(), Tool::Select);
    assert_eq!(driver.corners(), BOXES);
}

#[test]
fn stage4_text_from_other_programs_is_pasted_into_the_line_being_typed() {
    let mut driver = Driver::new();
    driver.clipboard = "one\ntwo".to_owned();
    driver.key(CTRL, Key::V);
    assert!(driver.app.objects().is_empty());
    driver.key(NONE, Key::Tab);
    driver.click(pos2(300.0, 300.0));
    driver.frame(NONE, vec![Event::Text("a ".into())]);
    driver.key(CTRL, Key::V);
    let [DrawObject::Text(line)] = driver.app.objects() else {
        panic!("{:?}", driver.app.objects());
    };
    assert_eq!(line.text, "a one");
    assert_eq!(typed(&driver).as_deref(), Some("two"));
}

#[test]
fn stage4_zoom_keys_zoom_the_drawing_and_not_the_menus() {
    let mut driver = Driver::new();
    let zoom = |driver: &Driver| driver.app.view().zoom().factor().value();
    for (modifiers, key) in [
        (CTRL, Key::Equals),
        (CTRL | SHIFT, Key::Plus),
        (CTRL, Key::Plus),
    ] {
        driver.key(modifiers, key);
        assert_eq!(zoom(&driver), 2.0, "{key:?}");
        driver.key(CTRL, Key::Minus);
        assert_eq!(zoom(&driver), 1.0);
    }
    driver.key(CTRL, Key::Minus);
    assert_eq!(zoom(&driver), 0.5);
    driver.key(CTRL, Key::Num0);
    assert_eq!(zoom(&driver), 1.0);
    driver.frames();
    assert_eq!(driver.ctx.zoom_factor(), 1.0);
}

#[test]
fn stage4_every_menu_opens_and_has_its_commands() {
    for (menu, command) in [
        ("File", "Insert file"),
        ("File", "Export PNG"),
        ("File", "Quit"),
        ("Edit", "Redo"),
        ("Edit", "Duplicate"),
        ("Edit", "Clear selection"),
        ("View", "Grid"),
        ("View", "Paper"),
        ("View", "Toolbox"),
        ("Tools", "Rectangle"),
        ("Object", "Bring to front"),
        ("Object", "Convert to path"),
        ("Object", "Transform"),
        ("Style", "Winding rule"),
    ] {
        let mut driver = Driver::new();
        driver.choose(menu);
        let found = |(text, _): &(String, _)| text.starts_with(command);
        assert!(driver.labels.iter().any(found), "{menu}: {command}");
    }
}

#[test]
fn stage4_the_right_button_opens_a_menu_about_the_object_there() {
    let mut driver = Driver::with_squares();
    let menu = PointerButton::Secondary;
    let is_open = |driver: &Driver| driver.labels.iter().any(|(text, _)| text == "Duplicate");
    let at = on_screen(&driver, 1);
    driver.click_with(at, menu);
    assert!(is_open(&driver));
    assert_eq!(driver.picked(), [2]);
    driver.choose("Bring to front");
    assert_eq!(driver.corners(), [BOXES[0], BOXES[2], BOXES[1]]);
    assert!(!is_open(&driver));

    // It selects another object instead, and Escape closes it.
    let at = on_screen(&driver, 0);
    driver.click_with(at, menu);
    assert_eq!(driver.picked(), [1]);
    assert!(is_open(&driver));
    driver.key(NONE, Key::Escape);
    driver.frames();
    assert!(!is_open(&driver));
    assert_eq!(driver.picked(), [1]);

    // So does a click outside it.
    driver.click_with(at, menu);
    assert!(is_open(&driver));
    let outside = at - egui::vec2(20.0, 20.0);
    driver.click(outside);
    assert!(!is_open(&driver));

    // Several objects stay selected if it is one of them.
    driver.key(CTRL, Key::A);
    driver.click_with(at, menu);
    assert_eq!(driver.picked(), [1, 2, 3]);
    assert!(is_open(&driver));
    driver.key(NONE, Key::Escape);
    driver.frames();

    // The middle button does not open it.
    driver.click_with(at, PointerButton::Middle);
    assert!(!is_open(&driver));

    // Nothing is selected or recorded where there is nothing.
    let mut driver = Driver::new();
    driver.click_with(pos2(300.0, 300.0), menu);
    assert!(is_open(&driver) && !driver.app.can_undo());
}

#[test]
fn stage4_escape_closes_a_menu_of_the_menu_bar() {
    let mut driver = Driver::with_squares();
    driver.choose("Edit");
    driver.key(NONE, Key::Escape);
    driver.frames();
    assert!(driver.labels.iter().all(|(text, _)| text != "Duplicate"));
}

fn line(text: &str, x: i32) -> DrawObject {
    DrawObject::Text(TextObject {
        bbox: DrawBBox {
            x0: x,
            y0: 299_000,
            x1: x + 4096 * text.len() as i32,
            y1: 307_192,
        },
        fill: DrawColor::BLACK,
        background_hint: DrawColor::WHITE,
        font_id: 0,
        font_size_x: 4096,
        font_size_y: 8192,
        baseline_x: x,
        baseline_y: 300_000,
        text: text.to_owned(),
    })
}

fn lines(driver: &Driver) -> Vec<String> {
    let texts = driver.app.objects().iter().filter_map(|o| match o {
        DrawObject::Text(text) => Some(text.text.clone()),
        _ => None,
    });
    texts.collect()
}

#[test]
fn stage4_selected_text_is_edited_in_a_window() {
    let mut driver = Driver::open(vec![line("Hello", 100_000), line("other", 200_000)]);
    let window_is_open = |driver: &Driver| driver.labels.iter().any(|(text, _)| text == "OK");
    let rect = driver.app.canvas_rect();
    let at = driver.app.view().transform(0.5);
    let at = at.map_point((110_000.0, 302_000.0).into());
    let at = rect.min + egui::vec2(at.x as f32, at.y as f32);
    driver.click(at);
    assert_eq!(driver.picked(), [0]);

    // The keys go to the window, after the text that is there. A DrawFile has no Greek letters.
    driver.key(CTRL, Key::E);
    driver.frames();
    assert!(window_is_open(&driver));
    driver.frame(NONE, vec![Event::Text(" caf\u{e9}\u{3b1}".into())]);
    driver.key(NONE, Key::Enter);
    driver.frames();
    assert!(!window_is_open(&driver));
    assert_eq!(lines(&driver), ["Hello caf\u{e9}", "other"]);
    let DrawObject::Text(text) = &driver.app.objects()[0] else {
        panic!("not text")
    };
    assert_eq!(text.bbox.x1 - text.bbox.x0, 4096 * 10);

    // It is one step, and the keys go to the drawing again.
    driver.key(CTRL, Key::Z);
    assert_eq!(lines(&driver), ["Hello", "other"]);
    assert_eq!(driver.picked(), [0]);

    // Escape and Cancel leave it as it was.
    for cancel in [true, false] {
        driver.choose("Object");
        driver.choose("Edit text");
        driver.frames();
        driver.frame(NONE, vec![Event::Text("!".into())]);
        if cancel {
            driver.choose("Cancel");
        } else {
            driver.key(NONE, Key::Escape);
        }
        driver.frames();
        assert!(!window_is_open(&driver));
        assert_eq!(lines(&driver), ["Hello", "other"]);
    }

    // Without any text there is nothing to keep.
    driver.key(CTRL, Key::E);
    driver.frames();
    for _ in 0..5 {
        driver.key(NONE, Key::Backspace);
    }
    driver.choose("OK");
    assert_eq!(lines(&driver), ["other"]);
    driver.key(CTRL, Key::Z);
    assert_eq!(lines(&driver), ["Hello", "other"]);
}

#[test]
fn stage4_only_one_text_can_be_edited() {
    let mut driver = Driver::open(vec![line("one", 100_000), line("two", 200_000), square(2)]);
    driver.key(CTRL, Key::E);
    driver.key(CTRL, Key::A);
    driver.key(CTRL, Key::E);
    driver.frames();
    assert!(driver.labels.iter().all(|(text, _)| text != "OK"));
    assert!(driver.app.point_tool().is_none());
}

fn boxes(driver: &Driver) -> Vec<DrawBBox> {
    driver.app.objects().iter().map(Boxed::bbox).collect()
}

/// Types into the box next to an entry of the Transform menu, in place of what is there.
fn type_scale(driver: &mut Driver, entry: &str, number: &str) {
    driver.choose("Object");
    driver.choose("Transform");
    let (_, name) = driver.labels.iter().rfind(|(t, _)| t == entry).unwrap();
    let middle = name.center().y;
    let in_row = |(text, rect): &&(String, egui::Rect)| {
        (rect.center().y - middle).abs() < 5.0 && text.contains('.')
    };
    let (_, number_box) = driver.labels.iter().rfind(in_row).unwrap();
    driver.click(number_box.center());
    for _ in 0..5 {
        driver.key(NONE, Key::End);
        driver.key(NONE, Key::Backspace);
    }
    driver.frame(NONE, vec![Event::Text(number.into())]);
    driver.key(NONE, Key::Enter);
    driver.frames();
}

#[test]
fn stage4_the_transform_menu_uses_typed_numbers() {
    let mut driver = Driver::open(vec![square(0), square(1)]);
    let before = boxes(&driver);
    driver.key(CTRL, Key::A);
    type_scale(&mut driver, "X scale", "2.5");
    let after = boxes(&driver);
    for (before, after) in before.iter().zip(&after) {
        // Each object is stretched from its own top left.
        assert_eq!((after.x0, after.y1), (before.x0, before.y1));
        assert_eq!(after.x1 - after.x0, SIZE * 5 / 2);
        assert_eq!(after.y1 - after.y0, SIZE);
    }
    assert!(driver.labels.iter().all(|(text, _)| text != "Magnify"));

    // It is one step, and the box keeps its number for a click on the name.
    driver.key(CTRL, Key::Z);
    assert_eq!(boxes(&driver), before);
    driver.choose("Object");
    driver.choose("Transform");
    driver.choose("X scale");
    assert_eq!(boxes(&driver), after);
    driver.key(CTRL, Key::Z);

    type_scale(&mut driver, "Rotate", "90");
    for (before, after) in before.iter().zip(boxes(&driver)) {
        // A square looks the same after a quarter turn, which moves it by a unit as in `!Draw`.
        assert!((before.x0 - after.x0).abs() <= 2 && (before.y1 - after.y1).abs() <= 2);
    }
    assert!(driver.app.can_undo());
    assert_ne!(boxes(&driver), before);
}

#[test]
fn stage4_bad_numbers_in_the_transform_menu_change_nothing() {
    let mut driver = Driver::open(vec![square(0)]);
    let before = driver.app.objects().to_vec();
    driver.key(CTRL, Key::A);
    let says = |driver: &Driver, words: &str| driver.labels.iter().any(|(t, _)| t.contains(words));
    // Letters cannot be typed, so the box stays empty.
    type_scale(&mut driver, "Magnify", "abc");
    assert!(says(&driver, "Type a number"));
    type_scale(&mut driver, "Y scale", "99999");
    assert!(says(&driver, "Scale factor too big"));
    assert_eq!(driver.app.objects(), before);
    // The only step is the selection.
    driver.key(CTRL, Key::Z);
    assert!(!driver.app.can_undo());
}

#[test]
fn stage4_transform_entries_need_something_that_they_can_change() {
    let system_font = |object: DrawObject| match object {
        DrawObject::Text(text) => DrawObject::Text(TextObject { font_id: 0, ..text }),
        other => other,
    };
    let objects = vec![system_font(line("text", 100_000)), square(1)];
    let mut driver = Driver::open(objects.clone());
    let available = |driver: &Driver| {
        let selection = driver.app.select_tool().selection();
        [
            TransformEntry::Rotate(1.0),
            TransformEntry::ScaleX(1.0),
            TransformEntry::ScaleLines(1.0),
        ]
        .map(|entry| entry.is_available(driver.app.objects(), selection))
    };
    assert_eq!(available(&driver), [false; 3]);
    driver.key(CTRL, Key::A);
    assert_eq!(available(&driver), [true; 3]);
    // System font text cannot turn, and has no lines.
    let mut driver = Driver::open(objects[..1].to_vec());
    driver.key(CTRL, Key::A);
    assert_eq!(available(&driver), [false, true, false]);
}
