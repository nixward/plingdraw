//! Stage 4: several windows on one drawing, without a real window.

use egui::{Context, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect};
use egui::{ViewportCommand, ViewportEvent, ViewportId};
use kurbo::Shape;
use plingdraw::app::PlingDrawApp;
use plingdraw::drawfile::{
    DrawBBox, DrawColor, DrawDocument, DrawObject, OptionsObject, PathObject, PathStyle,
};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;
const CTRL: Modifiers = Modifiers::CTRL;
const PROMPT: &str = "This drawing has been modified";
const SQUARE: DrawBBox = DrawBBox {
    x0: 100_000,
    y0: 400_000,
    x1: 130_000,
    y1: 430_000,
};

/// What a window showed in the last frame.
#[derive(Default)]
struct Shown {
    labels: Vec<(String, Rect)>,
    /// How many dashed boxes and other lines there are.
    lines: usize,
    /// Where the highest of them is.
    top: f32,
    title: String,
}

/// Windows in the order they were opened. The first is always 0.
#[derive(Default)]
struct Desktop {
    ids: Vec<ViewportId>,
    /// Input for the next frame.
    input: BTreeMap<usize, Vec<Event>>,
    close: Option<usize>,
    modifiers: Modifiers,
    time: f64,
    /// Those drawn in the last frame.
    shown: BTreeMap<usize, Shown>,
    /// How many pictures of the drawing were made in the last frame. `egui` gives them all to
    /// whichever window is finished first.
    pictures: usize,
    commands: Vec<(ViewportId, ViewportCommand)>,
}

impl Desktop {
    fn input(&mut self, window: usize) -> RawInput {
        let size = egui::vec2(860.0, 500.0);
        let mut input = RawInput {
            viewport_id: self.ids[window],
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(self.time),
            modifiers: self.modifiers,
            events: self.input.remove(&window).unwrap_or_default(),
            ..Default::default()
        };
        for &id in &self.ids {
            input.viewports.entry(id).or_default();
        }
        if self.close == Some(window) {
            let info = input.viewports.get_mut(&self.ids[window]).unwrap();
            info.events.push(ViewportEvent::Close);
            self.close = None;
        }
        input
    }

    fn output(&mut self, window: usize, output: egui::FullOutput) {
        let mut shown = self.shown.remove(&window).unwrap_or_default();
        shown.labels.clear();
        shown.lines = 0;
        shown.top = f32::INFINITY;
        for clipped in &output.shapes {
            match &clipped.shape {
                egui::Shape::Text(text) => {
                    let rect = text.galley.rect.translate(text.pos.to_vec2());
                    shown.labels.push((text.galley.text().to_owned(), rect));
                }
                egui::Shape::LineSegment { points, .. } => {
                    shown.lines += 1;
                    shown.top = shown.top.min(points[0].y);
                }
                _ => {}
            }
        }
        let images = output.textures_delta.set.iter();
        self.pictures += images
            .filter(|(_, delta)| matches!(delta.image, egui::ImageData::Color(_)))
            .count();
        self.shown.insert(window, shown);
        for (id, viewport) in output.viewport_output {
            for command in viewport.commands {
                if let ViewportCommand::Title(title) = &command {
                    let window = self.ids.iter().position(|known| *known == id).unwrap();
                    self.shown.entry(window).or_default().title = title.clone();
                }
                self.commands.push((id, command));
            }
        }
    }
}

struct Driver {
    app: PlingDrawApp,
    ctx: Context,
    desktop: Rc<RefCell<Desktop>>,
}

impl Driver {
    fn new() -> Self {
        let desktop = Rc::new(RefCell::new(Desktop {
            ids: vec![ViewportId::ROOT],
            ..Default::default()
        }));
        // As `eframe` does, without drawing anything.
        let windows = Rc::clone(&desktop);
        Context::set_immediate_viewport_renderer(move |ctx, mut viewport| {
            let (window, input) = {
                let mut desktop = windows.borrow_mut();
                let id = viewport.ids.this;
                let known = desktop.ids.iter().position(|known| *known == id);
                let window = known.unwrap_or_else(|| {
                    desktop.ids.push(id);
                    desktop.ids.len() - 1
                });
                (window, desktop.input(window))
            };
            let output = ctx.run_ui(input, |ui| (viewport.viewport_ui_cb)(ui));
            windows.borrow_mut().output(window, output);
        });
        let ctx = Context::default();
        ctx.set_embed_viewports(false);
        let mut driver = Self {
            app: PlingDrawApp::default(),
            ctx,
            desktop,
        };
        driver.frames();
        driver
    }

    fn with_square(options: OptionsObject) -> Self {
        let mut driver = Self::new();
        let file = temp_file("square");
        let rect = kurbo::Rect::new(
            SQUARE.x0.into(),
            SQUARE.y0.into(),
            SQUARE.x1.into(),
            SQUARE.y1.into(),
        );
        let square = DrawObject::Path(PathObject {
            bbox: SQUARE,
            fill: DrawColor::BLACK,
            outline: DrawColor::TRANSPARENT,
            outline_width: 0,
            style: PathStyle::default(),
            path: rect.to_path(1.0),
        });
        let document = DrawDocument {
            major_version: 201,
            minor_version: 0,
            creator: *b"plingdraw   ",
            bbox: SQUARE,
            objects: vec![DrawObject::Options(options), square],
        };
        std::fs::write(&file, document.to_bytes()).unwrap();
        driver.app.load_file(&file);
        std::fs::remove_file(&file).unwrap();
        driver.frames();
        driver
    }

    fn frame(&mut self) {
        let input = {
            let mut desktop = self.desktop.borrow_mut();
            desktop.time += 0.05;
            desktop.pictures = 0;
            let shown = std::mem::take(&mut desktop.shown);
            // Titles are only sent when they change.
            let titles = shown.into_iter().map(|(window, shown)| {
                let title = shown.title;
                (
                    window,
                    Shown {
                        title,
                        ..Default::default()
                    },
                )
            });
            let titles: BTreeMap<_, _> = titles.collect();
            let input = desktop.input(0);
            desktop.shown = titles;
            input
        };
        let output = self.ctx.run_ui(input, |ui| self.app.show(ui));
        self.desktop.borrow_mut().output(0, output);
    }

    fn frames(&mut self) {
        for _ in 0..3 {
            self.frame();
        }
    }

    fn send(&mut self, window: usize, modifiers: Modifiers, events: Vec<Event>) {
        self.desktop.borrow_mut().modifiers = modifiers;
        self.desktop.borrow_mut().input.insert(window, events);
        self.frame();
        self.desktop.borrow_mut().modifiers = NONE;
    }

    fn key(&mut self, window: usize, modifiers: Modifiers, key: Key) {
        let event = Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        self.send(window, modifiers, vec![event]);
        self.frames();
    }

    fn button(&mut self, window: usize, at: Pos2, pressed: bool) {
        let event = Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: NONE,
        };
        self.send(window, NONE, vec![Event::PointerMoved(at), event]);
    }

    fn click(&mut self, window: usize, at: Pos2) {
        self.button(window, at, true);
        self.button(window, at, false);
        self.send(window, NONE, vec![Event::PointerGone]);
        self.frames();
    }

    fn close(&mut self, window: usize) {
        self.desktop.borrow_mut().close = Some(window);
        self.frame();
        self.frames();
    }

    fn label(&self, window: usize, label: &str) -> Option<Rect> {
        let desktop = self.desktop.borrow();
        let mut labels = desktop.shown.get(&window)?.labels.iter().rev();
        labels.find(|(text, _)| text == label).map(|(_, at)| *at)
    }

    fn shows(&self, window: usize, label: &str) -> bool {
        self.label(window, label).is_some()
    }

    fn choose(&mut self, window: usize, label: &str) {
        let at = self.label(window, label);
        let at = at.unwrap_or_else(|| panic!("no {label:?} in window {window}"));
        self.click(window, at.center());
    }

    fn new_view(&mut self, from: usize) {
        self.choose(from, "View");
        self.choose(from, "New view");
    }

    /// Chooses a file with Save as in one window.
    fn save_as(&mut self, window: usize, file: &Path) {
        let answer = file.to_owned();
        self.app
            .set_ask_where_to_save(move |_| Ok(Some(answer.clone())));
        self.key(window, NONE, Key::F3);
        self.wait_for(file);
    }

    fn wait_for(&mut self, file: &Path) {
        let start = std::time::Instant::now();
        while !file.exists() {
            assert!(start.elapsed().as_secs() < 10, "not saved");
            std::thread::sleep(std::time::Duration::from_millis(1));
            self.frame();
        }
    }

    /// Which windows have anything in them.
    fn open_windows(&self) -> Vec<usize> {
        let desktop = self.desktop.borrow();
        let open = desktop.shown.iter().filter(|(_, s)| !s.labels.is_empty());
        open.map(|(window, _)| *window).collect()
    }

    fn title(&self, window: usize) -> String {
        self.desktop.borrow().shown[&window].title.clone()
    }

    fn lines(&self, window: usize) -> usize {
        self.desktop.borrow().shown[&window].lines
    }

    fn sent(&self, command: &ViewportCommand) -> bool {
        let desktop = self.desktop.borrow();
        desktop
            .commands
            .contains(&(ViewportId::ROOT, command.clone()))
    }

    /// The middle of the square at 1:1, in a window at the top of the sheet.
    fn square(&self) -> Pos2 {
        let at = self.app.view().transform(0.5);
        let (x, y) = (SQUARE.x0 + SQUARE.x1, SQUARE.y0 + SQUARE.y1);
        let at = at.map_point((f64::from(x) / 2.0, f64::from(y) / 2.0).into());
        self.app.canvas_rect().min + egui::vec2(at.x as f32, at.y as f32)
    }

    fn left(&self) -> i32 {
        let Some(DrawObject::Path(path)) = self.app.objects().last() else {
            panic!("{:?}", self.app.objects());
        };
        path.bbox.x0
    }
}

fn temp_file(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "plingdraw-views-{name}-{}-{:?}.aff",
        std::process::id(),
        std::thread::current().id()
    ))
}

fn saved_options(path: &Path) -> OptionsObject {
    let document = DrawDocument::parse(&std::fs::read(path).unwrap()).unwrap();
    let options = document
        .objects
        .into_iter()
        .find_map(|object| match object {
            DrawObject::Options(options) => Some(options),
            _ => None,
        });
    options.unwrap()
}

#[test]
fn stage4_a_new_view_has_its_own_zoom_and_the_same_paper() {
    let landscape_a3 = OptionsObject {
        paper_size: 0x400,
        paper_options: 0x110,
        ..OptionsObject::default()
    };
    let mut driver = Driver::with_square(landscape_a3);
    assert_eq!(driver.open_windows(), [0]);
    driver.new_view(0);
    assert_eq!(driver.open_windows(), [0, 1]);
    assert_eq!(driver.app.view_count(), 2);
    assert!(driver.title(0).ends_with("(2 views) - plingdraw"));
    assert_eq!(driver.title(0), driver.title(1));

    // Zooming in one does not change the other.
    driver.key(1, CTRL, Key::Minus);
    assert!(driver.shows(0, "Zoom 1:1") && driver.shows(1, "Zoom 1:2"));
    driver.key(0, CTRL, Key::Plus);
    assert!(driver.shows(0, "Zoom 2:1") && driver.shows(1, "Zoom 1:2"));

    // The paper belongs to the drawing.
    let sheet = *driver.app.view().paper();
    assert!(sheet.is_landscape());
    driver.choose(1, "View");
    driver.choose(1, "Paper");
    driver.choose(1, "Portrait");
    assert!(!driver.app.view().paper().is_landscape());
    assert_eq!(driver.app.view().paper().size(), sheet.size());
}

#[test]
fn stage4_a_new_view_starts_as_a_copy_of_its_window() {
    let mut driver = Driver::with_square(OptionsObject::default());
    driver.key(0, NONE, Key::F1);
    driver.key(0, SHIFT, Key::F1);
    driver.key(0, CTRL, Key::L);
    driver.new_view(0);
    // A change of zoom here is also kept for new drawings, but the first window stays at 1:1.
    driver.key(1, CTRL, Key::Minus);
    driver.new_view(0);
    assert!(driver.shows(1, "Zoom 1:2") && driver.shows(2, "Zoom 1:1"));
    driver.new_view(1);
    assert!(driver.shows(3, "Zoom 1:2"));

    // With only the last window left, what is saved are its settings.
    for window in [0, 1, 2] {
        driver.close(window);
    }
    let file = temp_file("copy");
    driver.save_as(3, &file);
    let options = saved_options(&file);
    std::fs::remove_file(&file).unwrap();
    assert_eq!((options.grid_shown, options.grid_locked), (1, 1));
    assert_eq!((options.zoom_divider, options.zoom_locked), (2, 1));
}

#[test]
fn stage4_the_settings_of_the_view_used_to_save_are_saved() {
    let mut driver = Driver::with_square(OptionsObject::default());
    driver.new_view(0);
    driver.key(1, CTRL, Key::Minus);
    driver.key(1, NONE, Key::F1);
    let file = temp_file("used");
    // With the window that asks for a name, and then to the same file.
    driver.save_as(0, &file);
    for (window, expected) in [(0, (1, 0)), (1, (2, 1)), (0, (1, 0))] {
        driver.key(window, CTRL, Key::S);
        let options = saved_options(&file);
        assert_eq!((options.zoom_divider, options.grid_shown), expected);
    }
    std::fs::remove_file(&file).unwrap();
    driver.save_as(1, &file);
    assert_eq!(saved_options(&file).zoom_divider, 2);
    std::fs::remove_file(&file).unwrap();
}

#[test]
fn stage4_changes_show_in_every_view() {
    let mut driver = Driver::with_square(OptionsObject::default());
    driver.new_view(0);
    let at = driver.square();
    let before = (driver.lines(0), driver.lines(1));

    // Selected in one, moved in the other.
    driver.click(0, at);
    assert!(driver.lines(0) > before.0 && driver.lines(1) > before.1);
    driver.button(1, at, true);
    for step in [20.0, 40.0] {
        let to = at + egui::vec2(step, 0.0);
        driver.send(1, NONE, vec![Event::PointerMoved(to)]);
    }
    driver.button(1, at + egui::vec2(40.0, 0.0), false);
    // The first window had already been drawn in that frame.
    assert_eq!(driver.desktop.borrow().pictures, 1);
    driver.frame();
    assert_eq!(driver.desktop.borrow().pictures, 1);
    assert_eq!(driver.left(), SQUARE.x0 + 40 * 512);
    assert!(driver.title(0).starts_with('*') && driver.title(1).starts_with('*'));

    // Nothing is drawn again without a reason.
    driver.frame();
    assert_eq!(driver.desktop.borrow().pictures, 0);

    // There is one history.
    driver.key(0, CTRL, Key::Z);
    assert_eq!(driver.left(), SQUARE.x0);
}

#[test]
fn stage4_clicks_in_two_views_are_not_a_double_click() {
    let mut driver = Driver::with_square(OptionsObject::default());
    driver.new_view(0);
    driver.key(0, CTRL | Modifiers::SHIFT, Key::N);
    let at = driver.app.canvas_rect().center();
    driver.key(0, CTRL, Key::F9);
    // A double-click would finish the line.
    for window in [0, 1] {
        driver.button(window, at, true);
        driver.button(window, at, false);
    }
    assert!(!driver.app.draw_tool().is_empty());
}

#[test]
fn stage4_menus_and_scrolling_are_separate() {
    let mut driver = Driver::with_square(OptionsObject::default());
    driver.new_view(0);
    driver.choose(1, "Edit");
    assert!(driver.shows(1, "Select all"));
    assert!(!driver.shows(0, "Select all"));
    driver.key(1, NONE, Key::Escape);

    // The scroll bar at the right of the second window is dragged down.
    let area = driver.app.canvas_rect();
    let from = egui::pos2(area.right() + 6.0, area.top() + 20.0);
    let top = driver.app.view().window().scroll_y;
    let tops = |driver: &Driver| {
        let desktop = driver.desktop.borrow();
        (desktop.shown[&0].top, desktop.shown[&1].top)
    };
    driver.click(0, driver.square());
    let before = tops(&driver);
    driver.button(1, from, true);
    for step in 1..=6 {
        let to = from + egui::vec2(0.0, 40.0 * step as f32);
        driver.send(1, NONE, vec![Event::PointerMoved(to)]);
    }
    driver.button(1, from + egui::vec2(0.0, 240.0), false);
    driver.frames();
    // The box of the square has moved up there.
    let after = tops(&driver);
    assert_eq!(after.0, before.0);
    assert!(after.1 < before.1, "{before:?} {after:?}");
    assert_eq!(driver.app.view().window().scroll_y, top);
}

#[test]
fn stage4_closing_a_view_keeps_the_drawing() {
    for by_key in [false, true] {
        for closed in [0, 1] {
            let mut driver = Driver::with_square(OptionsObject::default());
            driver.new_view(0);
            // Without saving, the last window would ask first.
            driver.key(0, CTRL, Key::A);
            driver.key(0, CTRL, Key::D);
            let close = |driver: &mut Driver, window| {
                if by_key {
                    driver.key(window, CTRL, Key::W);
                } else {
                    driver.close(window);
                }
            };
            close(&mut driver, closed);
            let left = 1 - closed;
            assert_eq!(driver.open_windows(), [left]);
            assert_eq!(driver.app.view_count(), 1);
            let title = driver.title(left);
            assert!(!title.contains("views)"), "{title}, {by_key}, {closed}");
            assert!(!driver.sent(&ViewportCommand::Close));
            // The program goes on without its first window, which is only hidden.
            let hidden = driver.sent(&ViewportCommand::Visible(false));
            assert_eq!(hidden, closed == 0);

            close(&mut driver, left);
            let prompt = "has been modified";
            let asks = |driver: &Driver| {
                let desktop = driver.desktop.borrow();
                let mut labels = desktop.shown[&left].labels.iter();
                labels.any(|(text, _)| text.contains(prompt))
            };
            assert!(asks(&driver), "by key: {by_key}, closed first: {closed}");
            driver.choose(left, "Cancel");
            assert!(!asks(&driver) && !driver.sent(&ViewportCommand::Close));
            // And it can have more views again.
            driver.new_view(left);
            assert_eq!(driver.app.view_count(), 2);
            close(&mut driver, 2);
            close(&mut driver, left);
            driver.choose(left, "Discard");
            assert!(driver.sent(&ViewportCommand::Close));
        }
    }
}

#[test]
fn stage4_a_prompt_is_in_one_view_and_the_others_wait() {
    const WAITING: &str = "Another window of this drawing has a question";
    let mut driver = Driver::new();
    driver.new_view(0);
    driver.key(1, CTRL, Key::F7);
    driver.click(1, egui::pos2(150.0, 200.0));
    driver.send(1, NONE, vec![Event::Text("words".into())]);
    driver.key(1, CTRL, Key::N);
    assert!(driver.shows(1, PROMPT) && !driver.shows(1, WAITING));
    assert!(driver.shows(0, WAITING) && !driver.shows(0, PROMPT));

    // Keys and clicks do nothing in the one that waits.
    driver.key(0, CTRL, Key::F9);
    driver.click(0, egui::pos2(300.0, 300.0));
    assert!(driver.app.draw_tool().is_empty());
    assert!(!driver.app.text_entry().is_empty());
    driver.choose(0, "Show it");
    let window = driver.desktop.borrow().ids[1];
    let focus = (window, ViewportCommand::Focus);
    assert!(driver.desktop.borrow().commands.contains(&focus));

    // If its window is closed, the question is asked in another one.
    driver.close(1);
    assert_eq!(driver.open_windows(), [0]);
    assert!(driver.shows(0, PROMPT));
    driver.choose(0, "Discard");
    assert!(!driver.shows(0, PROMPT));
    assert!(driver.app.objects().is_empty() && !driver.app.is_modified());
}

#[test]
fn stage4_another_drawing_is_shown_in_every_view() {
    let mut driver = Driver::with_square(OptionsObject::default());
    driver.new_view(0);
    driver.key(1, CTRL, Key::N);
    assert!(driver.app.objects().is_empty());
    assert_eq!(driver.app.view_count(), 2);
    assert!(driver.title(0).starts_with("Untitled"));
    assert_eq!(driver.title(0), driver.title(1));
}

#[test]
fn stage4_a_file_is_saved_from_the_view_that_asked() {
    let mut driver = Driver::with_square(OptionsObject::default());
    let file = temp_file("asked");
    let answer = file.clone();
    driver
        .app
        .set_ask_where_to_save(move |_| Ok(Some(answer.clone())));
    driver.new_view(0);
    driver.key(1, NONE, Key::F3);
    // The window that asked is gone before there is an answer.
    driver.close(1);
    driver.wait_for(&file);
    std::fs::remove_file(&file).unwrap();
}
