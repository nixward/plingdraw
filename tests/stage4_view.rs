//! Stage 4 Verification Tests:
//! - Zoom, paper and scrolling of a drawing, and what new drawings take from the last one
//! - Drawing the paper limits
//! - The grid, and the Select tool
//! - Undo and redo
//! - The Text tool
//! - The Style menu
//! - Scroll bars, and scrolling during a drag
//! - Menu keys and mouse gestures of the app
//!
//! The expected results were worked out from the code of `!Draw` 1.47, not from a session.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2};
use plingdraw::app::PlingDrawApp;
use plingdraw::drawfile::{
    CapStyle, DrawBBox, DrawColor, DrawDocument, DrawObject, FontEntry, OptionsObject, PathObject,
    PathStyle, TextObject,
};
use plingdraw::fonts::DrawingFonts;
use plingdraw::grid::{Grid, GridAxes, GridAxis, GridKind, GridUnit, ResolvedAxis};
use plingdraw::history::{History, Step, Tool};
use plingdraw::paper::{PaperSize, Printer};
use plingdraw::render::{ViewTransform, render_grid, render_paper_limits};
use plingdraw::selection::Selection;
use plingdraw::style::StyleChange;
use plingdraw::text_entry::{TextEntry, TextStyle};
use plingdraw::transform::{FontMetrics, NoFonts, TransformEntry, transform};
use plingdraw::view::{NewDrawing, View, ViewCommand};
use plingdraw::zoom::ZoomFactor;
use tiny_skia::{Color, Pixmap};

const fn area(x0: i32, y0: i32, x1: i32, y1: i32) -> DrawBBox {
    DrawBBox { x0, y0, x1, y1 }
}

fn document(bbox: DrawBBox, options: Option<OptionsObject>) -> DrawDocument {
    DrawDocument {
        major_version: 201,
        minor_version: 0,
        creator: *b"test        ",
        bbox,
        objects: options.into_iter().map(DrawObject::Options).collect(),
    }
}

fn numbers(view: &View) -> (i32, i32) {
    let factor = view.zoom().factor();
    (factor.multiplier(), factor.divider())
}

fn scroll(view: &View) -> (i32, i32) {
    (view.window().scroll_x, view.window().scroll_y)
}

#[test]
fn stage4_new_drawings_use_the_last_settings() {
    let (mut defaults, printer) = (NewDrawing::default(), Printer::default());
    let mut view = View::new(&defaults, &printer);
    for command in [
        ViewCommand::SetPaperSize(PaperSize::A3),
        ViewCommand::SetLandscape(true),
        ViewCommand::ToggleLimitsShown,
        ViewCommand::ToggleZoomLock,
        ViewCommand::SetZoom(ZoomFactor::new(3, 2)),
        ViewCommand::SetOuterLimits(area(0, 0, 1000, 1000)),
    ] {
        view.apply(command, &mut defaults, &printer);
    }

    let mut next = View::new(&defaults, &printer);
    assert_eq!(next.paper().size(), Some(PaperSize::A3));
    assert!(next.paper().is_landscape() && next.paper().is_shown());
    assert!(next.zoom().locked);
    assert_eq!(numbers(&next), (3, 2));
    // Limits that were moved are not kept.
    assert!(next.paper().has_printer_limits());
    assert_ne!(next.paper().outer_limits(), view.paper().outer_limits());
    // The zoom before is 1:1, not that of the last drawing.
    next.apply(ViewCommand::ZoomPrevious, &mut defaults, &printer);
    assert_eq!(numbers(&next), (1, 1));
}

#[test]
fn stage4_opening_a_drawing_does_not_change_the_settings_of_new_ones() {
    let (defaults, printer) = (NewDrawing::default(), Printer::default());
    let options = OptionsObject {
        paper_size: 0x400,
        paper_options: 0x111,
        zoom_multiplier: 1,
        zoom_divider: 2,
        zoom_locked: 1,
        ..OptionsObject::default()
    };
    let view = View::open(
        &document(area(0, 0, 1, 1), Some(options)),
        &defaults,
        &printer,
    );
    assert_eq!(numbers(&view), (1, 2));
    assert!(view.zoom().locked && view.paper().is_shown());
    assert_eq!(view.paper().size(), Some(PaperSize::A3));

    // In `!Draw` they would start at 1:2.
    assert_eq!(numbers(&View::new(&defaults, &printer)), (1, 1));
}

#[test]
fn stage4_paper_is_fitted_only_without_saved_settings() {
    let (defaults, printer) = (NewDrawing::default(), Printer::default());
    let bbox = area(0, 0, 700_000, 500_000);
    let view = View::open(&document(bbox, None), &defaults, &printer);
    assert_eq!(view.paper().size(), Some(PaperSize::A3));
    assert!(view.paper().is_landscape());
    assert_eq!(defaults, NewDrawing::default());

    let saved = document(bbox, Some(OptionsObject::default()));
    let view = View::open(&saved, &defaults, &printer);
    assert_eq!(view.paper().size(), Some(PaperSize::A4));
}

#[test]
fn stage4_drawings_open_at_the_top_of_the_sheet() {
    let printer = Printer::default();
    let options = |paper_options, zoom_multiplier| OptionsObject {
        paper_size: 0x500,
        paper_options,
        zoom_multiplier,
        ..OptionsObject::default()
    };
    for options in [
        None,
        Some(options(0, 1)),
        Some(options(0, 3)),
        Some(options(1 << 4, 1)),
    ] {
        let saved = document(area(0, 0, 300_000, 500_000), options);
        let view = View::open(&saved, &NewDrawing::default(), &printer);
        assert_eq!(scroll(&view), (0, view.sheet_size().1));
    }
}

#[test]
fn stage4_the_window_stays_on_the_sheet() {
    let (mut defaults, printer) = (NewDrawing::default(), Printer::default());
    let mut view = View::new(&defaults, &printer);
    assert_eq!(view.sheet_size(), (1488, 2104));
    assert_eq!(scroll(&view), (0, 2104));

    view.scroll_by(-10_000, 10_000);
    assert_eq!(scroll(&view), (0, 2104));
    view.scroll_by(10_000, -10_000);
    assert_eq!(scroll(&view), (988, 400));

    // A window larger than the sheet shows it at the top left.
    view.resize(5000, 5000);
    assert_eq!(scroll(&view), (0, 2104));
    view.apply(
        ViewCommand::SetZoom(ZoomFactor::new(1, 2)),
        &mut defaults,
        &printer,
    );
    assert_eq!(view.sheet_size(), (744, 1052));
    assert_eq!(scroll(&view), (0, 1052));
}

#[test]
fn stage4_drawing_positions_agree_with_the_transform() {
    let (mut defaults, printer) = (NewDrawing::default(), Printer::default());
    let mut view = View::new(&defaults, &printer);
    let zoom = ViewCommand::SetZoom(ZoomFactor::new(3, 2));
    view.apply(zoom, &mut defaults, &printer);
    view.scroll_by(40, 20);
    let (x, y) = view.to_drawing(100.0, 60.0);
    let point = view
        .transform(0.5)
        .map_point((f64::from(x), f64::from(y)).into());
    assert!((point.x - 50.0).abs() < 0.51 && (point.y - 30.0).abs() < 0.51);
}

/// Which pixels are grey, from the top down.
fn limits(outer: DrawBBox, inner: DrawBBox) -> Vec<String> {
    let mut pixmap = Pixmap::new(8, 8).unwrap();
    pixmap.fill(Color::WHITE);
    let view = ViewTransform {
        affine: kurbo::Affine::new([1.0 / 512.0, 0.0, 0.0, -1.0 / 512.0, 0.0, 8.0]),
        scale: 1.0 / 512.0,
    };
    let pixels = |b: DrawBBox| area(b.x0 * 512, b.y0 * 512, b.x1 * 512, b.y1 * 512);
    let sheet = area(0, 0, 1 << 20, 1 << 20);
    render_paper_limits(
        &mut pixmap.as_mut(),
        pixels(outer),
        pixels(inner),
        sheet,
        view,
    );
    let row = |row: &[tiny_skia::PremultipliedColorU8]| {
        row.iter()
            .map(|p| match (p.red(), p.green(), p.blue()) {
                (0xdd, 0xdd, 0xdd) => '#',
                (0xff, 0xff, 0xff) => '.',
                other => panic!("unexpected colour {other:?}"),
            })
            .collect()
    };
    pixmap.pixels().chunks(8).map(row).collect()
}

#[test]
fn stage4_limits_are_strips_that_include_both_edges() {
    assert_eq!(
        limits(area(0, 0, 7, 7), area(1, 2, 7, 6)),
        [
            "########", "########", "##.....#", "##.....#", "##.....#", "########", "########",
            "########",
        ]
    );
}

#[test]
fn stage4_limits_without_margins_are_one_pixel_wide() {
    let page = area(1, 1, 6, 5);
    assert_eq!(
        limits(page, page),
        [
            "........", "........", ".######.", ".#....#.", ".#....#.", ".#....#.", ".######.",
            "........",
        ]
    );
    // Edges outside the window are not drawn at the side of it.
    let page = area(-3, -3, 20, 4);
    let rows = limits(page, page);
    assert_eq!(rows[3], "########");
    assert!(rows.iter().filter(|row| *row == "........").count() == 7);
}

#[test]
fn stage4_limits_at_the_edges_of_the_sheet_can_be_seen() {
    let (mut defaults, printer) = (NewDrawing::default(), Printer::default());
    let mut view = View::new(&defaults, &printer);
    for landscape in [false, true] {
        for (multiplier, divider) in [(1, 8), (1, 3), (3, 8), (2, 7), (1, 1)] {
            for command in [
                ViewCommand::SetLandscape(landscape),
                ViewCommand::SetZoom(ZoomFactor::new(multiplier, divider)),
            ] {
                view.apply(command, &mut defaults, &printer);
            }
            let (width, height) = view.sheet_size();
            view.resize(width, height);
            let (width, height) = (width as u32 / 2, height as u32 / 2);
            let mut pixmap = Pixmap::new(width, height).unwrap();
            pixmap.fill(Color::WHITE);
            let paper = view.paper();
            render_paper_limits(
                &mut pixmap.as_mut(),
                paper.outer_limits(),
                paper.inner_limits(&printer),
                paper.sheet(),
                view.transform(0.5),
            );
            let grey = |x, y| pixmap.pixel(x, y).unwrap().red() == 0xdd;
            let (x, y) = (width / 2, height / 2);
            // Within the two pixels at each edge, as the sheet is rounded to whole pixels.
            assert!(grey(0, y) || grey(1, y));
            assert!(grey(width - 1, y) || grey(width - 2, y));
            assert!(grey(x, 0) || grey(x, 1));
            assert!(grey(x, height - 1) || grey(x, height - 2));
            assert!(!grey(x, y));
        }
    }
}

/// Runs the app without a window.
struct Driver {
    app: PlingDrawApp,
    ctx: egui::Context,
    time: f64,
    /// The top left of the canvas.
    origin: Pos2,
    /// The last picture of the canvas.
    picture: Option<std::sync::Arc<egui::ColorImage>>,
    /// How many red lines were drawn in the last frame. The caret has three.
    red_lines: usize,
    /// Everything written in the last frame, and where it is.
    labels: Vec<(String, egui::Rect)>,
    /// The shape of the pointer in the last frame.
    cursor: egui::CursorIcon,
    /// Everything drawn in the last frame.
    shapes: Vec<egui::Shape>,
}

impl Driver {
    fn new() -> Self {
        let mut driver = Self {
            app: PlingDrawApp::default(),
            ctx: egui::Context::default(),
            time: 0.0,
            origin: Pos2::ZERO,
            picture: None,
            red_lines: 0,
            labels: Vec::new(),
            cursor: egui::CursorIcon::Default,
            shapes: Vec::new(),
        };
        for _ in 0..2 {
            driver.frame(Modifiers::NONE, vec![]);
        }
        driver.origin = driver.app.canvas_rect().min;
        driver
    }

    fn frame(&mut self, modifiers: Modifiers, events: Vec<Event>) {
        self.time += 0.05;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(860.0, 500.0),
            )),
            time: Some(self.time),
            modifiers,
            events,
            ..Default::default()
        };
        let output = self.ctx.run_ui(input, |ui| self.app.show(ui));
        self.cursor = output.platform_output.cursor_icon;
        for (id, delta) in output.textures_delta.set {
            // The other textures are of letters and the toolbox.
            let manager = self.ctx.tex_manager();
            let meta = manager.read().meta(id).cloned();
            if meta.is_some_and(|meta| meta.name.contains("draw_canvas")) {
                let egui::ImageData::Color(image) = delta.image;
                self.picture = Some(image);
            }
        }
        self.shapes = output.shapes.iter().map(|s| s.shape.clone()).collect();
        let red = egui::Color32::from_rgb(0xdd, 0, 0);
        let is_red = |shape: &egui::Shape| matches!(shape, egui::Shape::LineSegment { stroke, .. } if stroke.color == red);
        let shapes = output.shapes.iter();
        self.red_lines = shapes.filter(|clipped| is_red(&clipped.shape)).count();
        let shapes = output.shapes.iter();
        self.labels = shapes
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => {
                    let rect = text.galley.rect.translate(text.pos.to_vec2());
                    Some((text.galley.text().to_owned(), rect))
                }
                _ => None,
            })
            .collect();
    }

    /// Clicks on a label, and waits for a menu to open. The last one is used, as menus are
    /// drawn on top.
    fn choose(&mut self, label: &str) {
        let found = self.labels.iter().rev().find(|(text, _)| text == label);
        let Some((_, rect)) = found else {
            panic!("no {label:?} in {:?}", self.labels);
        };
        self.click(rect.center(), PointerButton::Primary, Modifiers::NONE);
        for _ in 0..3 {
            self.frame(Modifiers::NONE, vec![]);
        }
    }

    fn key(&mut self, key: Key) {
        self.press_key(key, Modifiers::CTRL);
    }

    fn press_key(&mut self, key: Key, modifiers: Modifiers) {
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

    fn click(&mut self, at: Pos2, button: PointerButton, modifiers: Modifiers) {
        self.button(at, button, true, modifiers);
        self.button(at, button, false, modifiers);
    }

    fn drag(&mut self, from: Pos2, to: Pos2, button: PointerButton, modifiers: Modifiers) {
        self.button(from, button, true, modifiers);
        self.frame(modifiers, vec![Event::PointerMoved(from.lerp(to, 0.5))]);
        self.frame(modifiers, vec![Event::PointerMoved(to)]);
        self.button(to, button, false, modifiers);
    }
}

#[test]
fn stage4_keys_zoom_and_new_keeps_the_zoom_and_its_lock() {
    let mut driver = Driver::new();
    driver.key(Key::Plus);
    driver.key(Key::Plus);
    assert_eq!(numbers(driver.app.view()), (3, 1));
    driver.key(Key::Minus);
    assert_eq!(numbers(driver.app.view()), (2, 1));
    driver.key(Key::D);
    driver.key(Key::R);
    assert_eq!(numbers(driver.app.view()), (2, 1));
    driver.key(Key::L);
    assert!(driver.app.view().zoom().locked);

    driver.app.new_drawing();
    assert_eq!(numbers(driver.app.view()), (2, 1));
    // `!Draw` only keeps the lock if it was chosen in the menu.
    assert!(driver.app.view().zoom().locked);
}

/// Chooses something in the View menu that waits for a box, and pulls that out.
fn drag_box(driver: &mut Driver, entries: &[&str], from: Pos2, to: Pos2) {
    driver.choose("View");
    for entry in entries {
        driver.choose(entry);
    }
    driver.drag(from, to, PointerButton::Primary, Modifiers::NONE);
    driver.frame(Modifiers::NONE, vec![]);
}

const LIMITS: [[&str; 2]; 2] = [
    ["Paper", "Set paper edges"],
    ["Paper", "Set area inside margins"],
];

#[test]
fn stage4_zoom_to_box_waits_for_a_drag() {
    let mut driver = with_squares();
    let start = driver.app.view().zoom().factor().value();
    let (from, to) = (
        middle(&driver, LEFT),
        middle(&driver, LEFT) + egui::vec2(200.0, 100.0),
    );
    let objects = driver.app.objects().to_vec();

    // Escape goes back to the tool.
    driver.choose("View");
    driver.choose("Zoom to box");
    assert!(
        driver
            .labels
            .iter()
            .any(|(text, _)| text.starts_with("Drag a box around"))
    );
    driver.press_key(Key::Escape, Modifiers::NONE);
    driver.click(from, PointerButton::Primary, Modifiers::NONE);
    assert_eq!(picked(&driver), [1]);
    driver.press_key(Key::F6, Modifiers::SHIFT);

    drag_box(&mut driver, &["Zoom to box"], from, to);
    // The canvas is about 600 points wide and the box 200, and an exact fit does not count.
    let (multiplier, divider) = numbers(driver.app.view());
    assert!(
        multiplier > 2 * divider && multiplier <= 3 * divider,
        "{multiplier}:{divider}"
    );
    assert!(driver.app.view().zoom().factor().value() > start);
    // The drag was not for the tool, but the next one is.
    assert!(picked(&driver).is_empty());
    assert_eq!(driver.app.objects(), objects);
    let zoom = numbers(driver.app.view());
    driver.drag(from, to, PointerButton::Primary, Modifiers::NONE);
    assert_eq!(numbers(driver.app.view()), zoom);
}

#[test]
fn stage4_the_paper_menu_sets_the_limits() {
    let mut driver = Driver::new();
    let at = pos2(driver.origin.x + 150.0, 250.0);
    let to = pos2(driver.origin.x + 250.0, 350.0);
    for entries in LIMITS {
        drag_box(&mut driver, &entries, at, to);
        let limits = driver.app.view().paper().outer_limits();
        assert_eq!((limits.x0, limits.x1), (300 * 256, 500 * 256));
        assert_eq!(limits.y1 - limits.y0, 200 * 256);
        assert!(!driver.app.view().paper().has_printer_limits());
    }
}

/// In `!Draw` these set the limits and zoom.
#[test]
fn stage4_ctrl_and_shift_with_the_mouse_leave_the_paper_and_zoom_alone() {
    let mut driver = Driver::new();
    let before = *driver.app.view();
    let (at, to) = (pos2(250.0, 250.0), pos2(350.0, 350.0));
    for button in [PointerButton::Primary, PointerButton::Secondary] {
        for modifiers in [Modifiers::CTRL, Modifiers::SHIFT] {
            driver.click(at, button, modifiers);
            driver.click(at, button, modifiers);
            driver.drag(at, to, button, modifiers);
        }
    }
    assert_eq!(*driver.app.view(), before);
}

/// `0x886c`: a twentieth of the window at each edge, and twice the distance into it.
#[test]
fn stage4_scrolling_at_an_edge_is_faster_nearer_to_it() {
    let (defaults, printer) = (NewDrawing::default(), Printer::default());
    let start = {
        let mut view = View::new(&defaults, &printer);
        view.scroll_to(300, 1200);
        view
    };
    // The window is 500 by 400, so the zones are 25 and 20 wide.
    for (at, by) in [
        ((250, 200), None),
        ((26, 21), None),
        ((474, 379), None),
        ((475, 200), Some((0, 0))),
        ((490, 200), Some((30, 0))),
        ((500, 200), Some((50, 0))),
        ((10, 200), Some((-30, 0))),
        ((250, 5), Some((0, 30))),
        ((250, 395), Some((0, -30))),
        ((0, 400), Some((-50, -40))),
        // The pointer cannot leave the window.
        ((900, -900), Some((50, 40))),
    ] {
        let mut view = start;
        assert_eq!(view.scroll_at_edge(at.0, at.1), by.is_some(), "{at:?}");
        let (x, y) = by.unwrap_or_default();
        assert_eq!(scroll(&view), (300 + x, 1200 + y), "{at:?}");
    }
    let mut view = start;
    view.scroll_to(0, 2104);
    assert!(view.scroll_at_edge(0, 0));
    assert_eq!(scroll(&view), (0, 2104));
}

/// The size of the canvas, in points.
fn canvas_size(driver: &Driver) -> egui::Vec2 {
    let window = driver.app.view().window();
    egui::vec2(window.width as f32, window.height as f32) / 2.0
}

#[test]
fn stage4_scroll_bars_scroll_over_the_whole_sheet() {
    let mut driver = Driver::new();
    let size = canvas_size(&driver);
    let (sheet, window) = (driver.app.view().sheet_size(), driver.app.view().window());
    let origin = driver.origin;
    let none = Modifiers::NONE;
    let select = PointerButton::Primary;
    // Beside the canvas, and below it.
    let vertical = |y: f32| origin + egui::vec2(size.x + 6.0, y);
    let (top, bottom) = (vertical(1.0), vertical(size.y - 1.0));
    let horizontal = |x: f32| origin + egui::vec2(x, size.y + 6.0);
    let (left, right) = (horizontal(1.0), horizontal(size.x - 1.0));

    driver.drag(top, bottom, select, none);
    assert_eq!(scroll(driver.app.view()).1, window.height);
    driver.drag(bottom, top, select, none);
    assert_eq!(scroll(driver.app.view()).1, sheet.1);
    driver.drag(left, right, select, none);
    assert_eq!(scroll(driver.app.view()).0, sheet.0 - window.width);
    driver.drag(right, left, select, none);
    assert_eq!(scroll(driver.app.view()), (0, sheet.1));
    // The bars are not part of the drawing.
    assert!(!driver.app.can_undo());
}

#[test]
fn stage4_the_wheel_scrolls() {
    let mut driver = Driver::new();
    let middle = driver.origin + canvas_size(&driver) / 2.0;
    let before = scroll(driver.app.view());
    let wheel = Event::MouseWheel {
        phase: egui::TouchPhase::Move,
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(-20.0, -30.0),
        modifiers: Modifiers::NONE,
    };
    driver.frame(Modifiers::NONE, vec![Event::PointerMoved(middle), wheel]);
    for _ in 0..40 {
        driver.frame(Modifiers::NONE, vec![]);
    }
    let after = scroll(driver.app.view());
    // Each frame is rounded to whole units.
    assert!((after.0 - before.0 - 40).abs() <= 4, "{before:?} {after:?}");
    assert!((after.1 - before.1 + 60).abs() <= 4, "{before:?} {after:?}");
}

/// Turns the wheel by a number of notches, and waits until `egui` has used all of it.
fn turn_wheel(driver: &mut Driver, at: Pos2, notches: f32, modifiers: Modifiers) {
    let wheel = Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        phase: egui::TouchPhase::Move,
        delta: egui::vec2(0.0, notches),
        modifiers,
    };
    driver.frame(modifiers, vec![Event::PointerMoved(at), wheel]);
    for _ in 0..40 {
        driver.frame(modifiers, vec![]);
    }
}

#[test]
fn stage4_ctrl_and_the_wheel_zoom_around_the_pointer() {
    let mut driver = with_squares();
    let at = middle(&driver, LEFT);
    let there = |driver: &Driver| {
        let offset = (at - driver.origin) * 2.0;
        driver
            .app
            .view()
            .to_drawing(offset.x.into(), offset.y.into())
    };
    let before = there(&driver);
    for zoom in [(2, 1), (3, 1), (4, 1)] {
        turn_wheel(&mut driver, at, 1.0, Modifiers::CTRL);
        assert_eq!(numbers(driver.app.view()), zoom);
        let now = there(&driver);
        assert!((now.0 - before.0).abs() <= 1024, "{before:?} {now:?}");
        assert!((now.1 - before.1).abs() <= 1024, "{before:?} {now:?}");
    }
    turn_wheel(&mut driver, at, -3.0, Modifiers::CTRL);
    assert_eq!(numbers(driver.app.view()), (1, 1));
    // Zoom lock works as with the keys.
    driver.key(Key::L);
    turn_wheel(&mut driver, at, 2.0, Modifiers::CTRL);
    assert_eq!(numbers(driver.app.view()), (4, 1));
    // Without Ctrl, or over something else, it does not zoom.
    turn_wheel(&mut driver, at, 1.0, Modifiers::NONE);
    turn_wheel(&mut driver, pos2(5.0, 200.0), 1.0, Modifiers::CTRL);
    assert_eq!(numbers(driver.app.view()), (4, 1));
}

#[test]
fn stage4_a_drag_with_the_middle_button_moves_the_view() {
    let mut driver = with_squares();
    let (none, pan) = (Modifiers::NONE, PointerButton::Middle);
    let objects = driver.app.objects().to_vec();
    let at = middle(&driver, LEFT);
    driver.click(at, PointerButton::Primary, none);
    let before = scroll(driver.app.view());
    let by = egui::vec2(-40.0, -30.0);
    driver.button(at, pan, true, none);
    driver.frame(none, vec![Event::PointerMoved(at + by / 2.0)]);
    driver.frame(none, vec![Event::PointerMoved(at + by)]);
    assert_eq!(driver.cursor, egui::CursorIcon::Grabbing);
    // The drawing follows the pointer, and is not changed.
    assert_eq!(scroll(driver.app.view()), (before.0 + 80, before.1 - 60));
    driver.button(at + by, pan, false, none);
    driver.frame(none, vec![Event::PointerMoved(at)]);
    assert_eq!(scroll(driver.app.view()), (before.0 + 80, before.1 - 60));
    assert_eq!(picked(&driver), [1]);
    assert_eq!(driver.app.objects(), objects);
}

#[test]
fn stage4_the_wheel_does_nothing_while_it_is_pressed() {
    let mut driver = with_squares();
    let (none, pan) = (Modifiers::NONE, PointerButton::Middle);
    let at = middle(&driver, LEFT);
    let before = *driver.app.view();
    for modifiers in [none, Modifiers::CTRL] {
        let wheel = Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            phase: egui::TouchPhase::Move,
            delta: egui::vec2(0.0, -2.0),
            modifiers,
        };
        driver.button(at, pan, true, modifiers);
        driver.frame(modifiers, vec![wheel]);
        // What is left of the turn does not count either.
        driver.button(at, pan, false, modifiers);
        for _ in 0..40 {
            driver.frame(modifiers, vec![]);
        }
        assert_eq!(*driver.app.view(), before);
    }
    // It works again after that.
    turn_wheel(&mut driver, at, -2.0, none);
    assert_ne!(scroll(driver.app.view()), scroll(&before));
}

/// The pointer position for a point in the drawing.
fn on_screen(driver: &Driver, x: i32, y: i32) -> Pos2 {
    let point = driver.app.view().transform(0.5);
    let point = point.map_point((f64::from(x), f64::from(y)).into());
    driver.origin + egui::vec2(point.x as f32, point.y as f32)
}

#[test]
fn stage4_moved_limits_snap_to_a_locked_grid() {
    let mut driver = Driver::new();
    driver.press_key(Key::F1, Modifiers::SHIFT);
    assert!(driver.app.view().grid().locked && !driver.app.view().grid().shown);
    // Half a centimetre.
    let step = 9072;
    let on_grid = |b: DrawBBox| [b.x0, b.y0, b.x1, b.y1].map(|v| v % step) == [0; 4];

    let (from, to) = (pos2(151.0, 253.0), pos2(247.0, 359.0));
    for entries in LIMITS {
        drag_box(&mut driver, &entries, from, to);
        let limits = driver.app.view().paper().outer_limits();
        assert!(on_grid(limits), "{limits:?}");
        assert!(limits.x0 < limits.x1 && limits.y0 < limits.y1);
    }

    driver.press_key(Key::F1, Modifiers::SHIFT);
    drag_box(&mut driver, &LIMITS[0], from, to);
    assert!(!on_grid(driver.app.view().paper().outer_limits()));
}

#[test]
fn stage4_f1_shows_the_grid() {
    let mut driver = Driver::new();
    driver.press_key(Key::F1, Modifiers::NONE);
    assert!(driver.app.view().grid().shown && !driver.app.view().grid().locked);
    driver.app.new_drawing();
    assert!(driver.app.view().grid().shown);
}

const fn axis(unit: GridUnit, spacing: f64, divisions: i32) -> GridAxis {
    GridAxis {
        unit,
        spacing,
        divisions,
    }
}

#[test]
fn stage4_each_grid_axis_remembers_a_size_for_each_unit() {
    let (mut defaults, printer) = (NewDrawing::default(), Printer::default());
    let mut view = View::new(&defaults, &printer);
    let both = axis(GridUnit::Centimetre, 2.0, 5);
    let y_only = axis(GridUnit::Inch, 1.0, 10);
    view.apply(
        ViewCommand::SetGridSize(both, GridAxes::Both),
        &mut defaults,
        &printer,
    );
    view.apply(
        ViewCommand::SetGridSize(y_only, GridAxes::YOnly),
        &mut defaults,
        &printer,
    );
    let settings = view.grid().settings();
    assert_eq!((settings.x, settings.y), (both, y_only));
    // Only changes to both axes are kept for new drawings.
    let next = View::new(&defaults, &printer).grid().settings();
    assert_eq!((next.x, next.y), (both, both));

    let inches = ViewCommand::SetGridUnit(GridUnit::Inch, GridAxes::Both);
    view.apply(inches, &mut defaults, &printer);
    let settings = view.grid().settings();
    assert_eq!(settings.x, axis(GridUnit::Inch, 1.0, 4));
    assert_eq!(settings.y, y_only);
    let centimetres = ViewCommand::SetGridUnit(GridUnit::Centimetre, GridAxes::Both);
    view.apply(centimetres, &mut defaults, &printer);
    assert_eq!(view.grid().settings().x, both);
}

#[test]
fn stage4_the_grid_is_loaded_and_stored() {
    let (defaults, printer) = (NewDrawing::default(), Printer::default());
    let options = OptionsObject {
        grid_spacing: 0.5,
        grid_divisions: 8,
        grid_isometric: 1,
        grid_auto_adjust: 1,
        grid_shown: 1,
        grid_locked: 1,
        grid_centimetres: 0,
        ..OptionsObject::default()
    };
    let saved = document(area(0, 0, 1, 1), Some(options.clone()));
    let view = View::open(&saved, &defaults, &printer);
    assert_eq!(view.grid().settings().y, axis(GridUnit::Inch, 0.5, 8));
    let mut stored = OptionsObject::default();
    view.grid().store(&mut stored);
    assert_eq!(stored, options);
    // Like the paper, it is not kept for new drawings.
    assert_eq!(defaults, NewDrawing::default());
}

#[test]
fn stage4_grid_in_a_damaged_file_is_brought_into_range() {
    let printer = Printer::default();
    for (spacing, divisions) in [
        (0.0, 0),
        (-1.0, u32::MAX),
        (f64::NAN, 1),
        (f64::INFINITY, 2),
        (1e-300, 2),
    ] {
        for grid_isometric in [0, 1] {
            let options = OptionsObject {
                grid_spacing: spacing,
                grid_divisions: divisions,
                grid_isometric,
                grid_auto_adjust: 1,
                grid_locked: 1,
                ..OptionsObject::default()
            };
            let saved = document(area(0, 0, 1, 1), Some(options));
            let view = View::open(&saved, &NewDrawing::default(), &printer);
            let (x, y) = view.snap((100_000, 100_000));
            assert!(x >= 0 && y >= 0);
            grid_rows(&view.resolved_grid(), 24);
        }
    }
}

/// Draws a grid at 512 Draw units to a pixel, from the top down.
fn grid_rows(grid: &Grid, size: u32) -> Vec<String> {
    let mut pixmap = Pixmap::new(size, size).unwrap();
    pixmap.fill(Color::WHITE);
    let view = ViewTransform {
        affine: kurbo::Affine::new([1.0 / 512.0, 0.0, 0.0, -1.0 / 512.0, 0.0, size.into()]),
        scale: 1.0 / 512.0,
    };
    let sheet = area(0, 0, 1 << 20, 1 << 20);
    render_grid(&mut pixmap.as_mut(), grid, [0, 0, 0], sheet, 1, view);
    let row = |row: &[tiny_skia::PremultipliedColorU8]| {
        row.iter()
            .map(|p| if p.red() == 0 { '#' } else { '.' })
            .collect()
    };
    pixmap.pixels().chunks(size as usize).map(row).collect()
}

#[test]
fn stage4_rectangular_grid_has_crosses_and_dots() {
    let resolved = ResolvedAxis {
        spacing: 12.0 * 512.0,
        divisions: 2,
    };
    let grid = Grid {
        kind: GridKind::Rectangular,
        x: resolved,
        y: resolved,
    };
    // The dot in the middle of a cross is plotted twice, which clears it.
    assert_eq!(
        grid_rows(&grid, 16),
        [
            "................",
            "#...........#...",
            "#...........#...",
            ".###..#..###.###",
            "#...........#...",
            "#...........#...",
            "................",
            "................",
            "................",
            "#.....#.....#...",
            "................",
            "................",
            "................",
            "#...........#...",
            "#...........#...",
            ".###..#..###.###",
        ]
    );
}

#[test]
fn stage4_a_dense_grid_does_not_hide_the_drawing() {
    for kind in [GridKind::Rectangular, GridKind::Isometric] {
        let marked = |pixels: f64, divisions| {
            let axis = ResolvedAxis {
                spacing: pixels * 512.0,
                divisions,
            };
            let grid = Grid {
                kind,
                x: axis,
                y: axis,
            };
            let rows = grid_rows(&grid, 64).concat();
            rows.matches('#').count() as f64 / rows.len() as f64
        };
        for pixels in [0.1, 0.9, 1.0, 2.0, 2.9, 3.0, 4.5, 7.9, 8.0, 12.0, 30.0] {
            for divisions in [1, 2, 10, 50] {
                let part = marked(pixels, divisions);
                assert!(part < 0.3, "{kind:?} {pixels} {divisions}: {part}");
                // It is still there, as long as its crosses have room for a dot.
                assert_eq!(part > 0.0, pixels >= 3.0, "{kind:?} {pixels} {divisions}");
            }
        }
    }
}

#[test]
fn stage4_isometric_grid_is_drawn_where_points_snap_to() {
    let resolved = |pixels: f64| ResolvedAxis {
        spacing: pixels * 512.0,
        divisions: 1,
    };
    let grid = |x, y| Grid {
        kind: GridKind::Isometric,
        x: resolved(x),
        y: resolved(y),
    };
    // Only the settings for Y count, for both.
    let at = (30_000, 30_000);
    for (other, same) in [((20.0, 9.0), false), ((9.0, 20.0), true)] {
        let (all, other) = (grid(20.0, 20.0), grid(other.0, other.1));
        assert_eq!(grid_rows(&all, 48) == grid_rows(&other, 48), same);
        assert_eq!(all.snap(at.0, at.1) == other.snap(at.0, at.1), same);
    }
}

#[test]
fn stage4_isometric_crosses_are_where_points_snap_to() {
    let resolved = ResolvedAxis {
        spacing: 20.0 * 512.0,
        divisions: 1,
    };
    let grid = Grid {
        kind: GridKind::Isometric,
        x: resolved,
        y: resolved,
    };
    let rows = grid_rows(&grid, 64);
    for at in [(6000, 9000), (15_000, 15_000), (22_000, 12_000)] {
        let (x, y) = grid.snap(at.0, at.1);
        let (column, row) = (x / 512, 63 - y / 512);
        let row = &rows[row as usize][(column.max(3) - 3) as usize..=(column + 3) as usize];
        assert!(!row.contains('.'), "{at:?} -> {x}, {y}: {row}");
    }
}

/// Two squares a third of the way up the window, with a gap between them.
const LEFT: DrawBBox = area(100_000, 300_000, 130_000, 330_000);
const RIGHT: DrawBBox = area(160_000, 300_000, 190_000, 330_000);

fn with_squares() -> Driver {
    let square = |b: DrawBBox| {
        let rect = kurbo::Rect::new(b.x0.into(), b.y0.into(), b.x1.into(), b.y1.into());
        path(b, kurbo::Shape::to_path(&rect, 1.0))
    };
    with_objects([square(LEFT), square(RIGHT)])
}

fn path(bbox: DrawBBox, path: kurbo::BezPath) -> DrawObject {
    DrawObject::Path(PathObject {
        bbox,
        fill: DrawColor::BLACK,
        outline: DrawColor::TRANSPARENT,
        outline_width: 0,
        style: PathStyle::default(),
        path,
    })
}

/// Opens a drawing with options at index 0 and these objects after them, and scrolls down from
/// the top of the sheet to where the tests put things.
fn with_objects(objects: impl IntoIterator<Item = DrawObject>) -> Driver {
    let mut doc = document(area(0, 0, 200_000, 400_000), Some(OptionsObject::default()));
    doc.objects.extend(objects);
    let file = std::env::temp_dir().join(format!(
        "plingdraw-{}-{:?}.aff",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::write(&file, doc.to_bytes()).unwrap();
    let mut driver = Driver::new();
    driver.app.load_file(&file);
    std::fs::remove_file(&file).unwrap();
    driver.frame(Modifiers::NONE, vec![]);
    let wheel = Event::MouseWheel {
        phase: egui::TouchPhase::Move,
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -308.0),
        modifiers: Modifiers::NONE,
    };
    let over = driver.origin + canvas_size(&driver) / 2.0;
    driver.frame(Modifiers::NONE, vec![Event::PointerMoved(over), wheel]);
    for _ in 0..40 {
        driver.frame(Modifiers::NONE, vec![]);
    }
    driver.frame(Modifiers::NONE, vec![Event::PointerGone]);
    driver
}

fn middle(driver: &Driver, b: DrawBBox) -> Pos2 {
    on_screen(driver, (b.x0 + b.x1) / 2, (b.y0 + b.y1) / 2)
}

fn box_of(driver: &Driver, index: usize) -> DrawBBox {
    match &driver.app.objects()[index] {
        DrawObject::Path(path) => path.bbox,
        other => panic!("not a path: {other:?}"),
    }
}

fn picked(driver: &Driver) -> Vec<usize> {
    driver.app.select_tool().selection().objects().to_vec()
}

#[test]
fn stage4_clicks_select_when_the_button_is_pressed() {
    let mut driver = with_squares();
    let (left, right) = (middle(&driver, LEFT), middle(&driver, RIGHT));
    let none = Modifiers::NONE;
    driver.button(left, PointerButton::Primary, true, none);
    assert_eq!(picked(&driver), [1]);
    driver.button(left, PointerButton::Primary, false, none);
    driver.click(right, PointerButton::Primary, Modifiers::SHIFT);
    assert_eq!(picked(&driver), [1, 2]);
    // The second click of a double-click with Shift does nothing.
    driver.click(right, PointerButton::Primary, Modifiers::SHIFT);
    assert_eq!(picked(&driver), [1, 2]);
    for _ in 0..30 {
        driver.frame(none, vec![]);
    }
    driver.click(right, PointerButton::Primary, Modifiers::SHIFT);
    assert_eq!(picked(&driver), [1]);
    // Nothing is lost by a click with Shift that misses.
    let nothing = left + egui::vec2(0.0, 100.0);
    driver.click(nothing, PointerButton::Primary, Modifiers::SHIFT);
    assert_eq!(picked(&driver), [1]);
    for _ in 0..30 {
        driver.frame(none, vec![]);
    }
    driver.click(left + egui::vec2(0.0, 100.0), PointerButton::Primary, none);
    assert!(picked(&driver).is_empty());
}

#[test]
fn stage4_a_plain_drag_moves_objects_and_does_not_scroll() {
    let mut driver = with_squares();
    let before = scroll(driver.app.view());
    let from = middle(&driver, LEFT);
    driver.drag(
        from,
        from + egui::vec2(50.0, -30.0),
        PointerButton::Primary,
        Modifiers::NONE,
    );
    assert_eq!(scroll(driver.app.view()), before);
    // One point is 512 Draw units.
    let moved = box_of(&driver, 1);
    assert_eq!((moved.x0, moved.y0), (LEFT.x0 + 25_600, LEFT.y0 + 15_360));
    assert_eq!(box_of(&driver, 2), RIGHT);
}

#[test]
fn stage4_a_drag_that_starts_at_the_edge_does_not_scroll_at_once() {
    let (none, select) = (Modifiers::NONE, PointerButton::Primary);
    let mut driver = Driver::new();
    let before = scroll(driver.app.view());
    let size = canvas_size(&driver);
    let at = |x: f32| driver.origin + egui::vec2(x, size.y / 2.0);
    let (edge, near, away) = (at(size.x - 2.0), at(size.x - 10.0), at(size.x / 2.0));
    let outside = at(size.x + 30.0);

    for arms in [away, outside] {
        driver.button(edge, select, true, none);
        for _ in 0..3 {
            driver.frame(none, vec![Event::PointerMoved(near)]);
        }
        assert!(driver.app.select_tool().is_dragging());
        assert_eq!(scroll(driver.app.view()), before);
        driver.frame(none, vec![Event::PointerMoved(arms)]);
        driver.frame(none, vec![Event::PointerMoved(edge)]);
        assert!(scroll(driver.app.view()).0 > before.0);
        driver.button(edge, select, false, none);
        driver.app.new_drawing();
        driver.frame(none, vec![]);
        driver.time += 1.0;
    }
}

#[test]
fn stage4_a_move_scrolls_at_the_edge() {
    let mut driver = with_squares();
    let before = scroll(driver.app.view());
    let from = middle(&driver, LEFT);
    let to = pos2(driver.origin.x + canvas_size(&driver).x - 1.0, from.y);
    driver.button(from, PointerButton::Primary, true, Modifiers::NONE);
    for _ in 0..5 {
        driver.frame(Modifiers::NONE, vec![Event::PointerMoved(to)]);
    }
    assert!(driver.app.select_tool().is_dragging());
    assert!(scroll(driver.app.view()).0 > before.0);
    driver.button(to, PointerButton::Primary, false, Modifiers::NONE);

    // The object is where it was released, further than it could go without scrolling.
    let moved = middle(&driver, box_of(&driver, 1));
    assert!((moved - to).length() <= 1.5, "{moved} {to}");
}

#[test]
fn stage4_a_box_scrolls_at_the_edge_while_the_pointer_is_still() {
    let mut driver = with_squares();
    let none = Modifiers::NONE;
    let select = PointerButton::Primary;
    let from = on_screen(&driver, LEFT.x0 - 10_000, LEFT.y0 - 10_000);
    let corner = driver.app.view().to_drawing(
        f64::from((from - driver.origin).x * 2.0),
        f64::from((from - driver.origin).y * 2.0),
    );
    let size = canvas_size(&driver);
    let before = scroll(driver.app.view());
    // Outside the window counts as its edge, which is the fastest.
    let to = pos2(driver.origin.x + size.x + 500.0, from.y - 25.0);
    let step = driver.app.view().window().width / 20 * 2;

    driver.button(from, select, true, none);
    driver.frame(none, vec![Event::PointerMoved(to)]);
    assert_eq!(scroll(driver.app.view()), (before.0 + step, before.1));
    driver.frame(none, vec![]);
    assert_eq!(scroll(driver.app.view()), (before.0 + 2 * step, before.1));
    // Frames that come faster do not make it scroll faster.
    driver.time -= 0.05;
    driver.frame(none, vec![]);
    assert_eq!(scroll(driver.app.view()), (before.0 + 2 * step, before.1));

    // The corner where the drag started stays at the same place in the drawing, and the
    // other one is where the edge of the window is now.
    let edge = driver.app.view().to_drawing(f64::from(size.x * 2.0), 0.0).0;
    let [outline] = driver.app.select_tool().outlines(driver.app.objects())[..] else {
        panic!("no box");
    };
    assert!((outline[0].x - f64::from(corner.0)).abs() <= 256.0);
    assert_eq!(outline[2].x, f64::from(edge));

    let scrolled = scroll(driver.app.view());
    driver.button(to, select, false, none);
    driver.frame(none, vec![]);
    assert_eq!(scroll(driver.app.view()), scrolled);
    assert_eq!(picked(&driver), [1, 2]);
}

#[test]
fn stage4_drags_of_the_limits_and_of_handles_scroll_at_the_edge() {
    let none = Modifiers::NONE;
    let select = PointerButton::Primary;
    let drag_right = |driver: &mut Driver, from: Pos2| {
        let before = scroll(driver.app.view());
        let to = pos2(driver.origin.x + canvas_size(driver).x - 1.0, from.y);
        driver.button(from, select, true, none);
        driver.frame(none, vec![Event::PointerMoved(to)]);
        driver.frame(none, vec![]);
        assert!(scroll(driver.app.view()).0 > before.0);
        driver.button(to, select, false, none);
        // The right edge, where the button was released.
        let offset = (to - driver.origin) * 2.0;
        let (x, y) = (f64::from(offset.x), f64::from(offset.y));
        driver.app.view().to_drawing(x, y).0
    };
    let mut driver = with_squares();
    let from = middle(&driver, LEFT);
    driver.choose("View");
    for entry in LIMITS[0] {
        driver.choose(entry);
    }
    let released = drag_right(&mut driver, from);
    assert_eq!(driver.app.view().paper().outer_limits().x1, released);

    let mut driver = with_squares();
    driver.click(middle(&driver, LEFT), select, none);
    let grip = egui::vec2(4.0, 4.0);
    let handle = on_screen(&driver, LEFT.x1, LEFT.y0) + grip;
    let released = drag_right(&mut driver, handle);
    // The pointer is as far from the corner as it was on the handle, 4 points.
    let corner = box_of(&driver, 1).x1;
    assert!(
        (released - corner - 4 * 512).abs() <= 512,
        "{released} {corner}"
    );
}

#[test]
fn stage4_a_move_with_the_grid_locked_is_in_whole_steps() {
    let mut driver = with_squares();
    driver.press_key(Key::F1, Modifiers::SHIFT);
    let from = middle(&driver, LEFT);
    driver.drag(
        from,
        from + egui::vec2(50.0, -30.0),
        PointerButton::Primary,
        Modifiers::NONE,
    );
    let moved = box_of(&driver, 1);
    let by = (moved.x0 - LEFT.x0, moved.y0 - LEFT.y0);
    assert_eq!((by.0 % 9072, by.1 % 9072), (0, 0));
    assert_ne!(by, (0, 0));
}

#[test]
fn stage4_escape_cancels_a_move() {
    let mut driver = with_squares();
    let from = middle(&driver, LEFT);
    let (to, none) = (from + egui::vec2(50.0, 0.0), Modifiers::NONE);
    driver.button(from, PointerButton::Primary, true, none);
    driver.frame(none, vec![Event::PointerMoved(to)]);
    assert!(driver.app.select_tool().is_dragging());
    driver.press_key(Key::Escape, none);
    assert!(!driver.app.select_tool().is_dragging());
    driver.button(to, PointerButton::Primary, false, none);
    assert_eq!(box_of(&driver, 1), LEFT);
}

#[test]
fn stage4_a_box_selects_what_it_touches_or_with_shift_what_is_inside() {
    let mut driver = with_squares();
    // Around the left square, and across part of the right one.
    let from = on_screen(&driver, LEFT.x0 - 10_000, LEFT.y0 - 10_000);
    let to = on_screen(&driver, RIGHT.x0 + 10_000, RIGHT.y1 + 10_000);
    driver.drag(from, to, PointerButton::Primary, Modifiers::NONE);
    assert_eq!(picked(&driver), [1, 2]);
    // With Shift it would add to these.
    driver.press_key(Key::F6, Modifiers::SHIFT);
    driver.drag(from, to, PointerButton::Primary, Modifiers::SHIFT);
    assert_eq!(picked(&driver), [1]);
    driver.app.new_drawing();
    assert!(picked(&driver).is_empty());
}

#[test]
fn stage4_handles_stretch_and_rotate() {
    let mut driver = with_squares();
    driver.click(
        middle(&driver, LEFT),
        PointerButton::Primary,
        Modifiers::NONE,
    );
    let handle = on_screen(&driver, LEFT.x1, LEFT.y0) + egui::vec2(4.0, 4.0);
    driver.drag(
        handle,
        handle + egui::vec2(20.0, 0.0),
        PointerButton::Primary,
        Modifiers::NONE,
    );
    let stretched = box_of(&driver, 1);
    // Coordinates are truncated, so the corner that stays can be a unit out.
    assert!((stretched.x0 - LEFT.x0).abs() <= 1 && (stretched.y1 - LEFT.y1).abs() <= 1);
    assert!(
        (stretched.x1 - LEFT.x1 - 10_240).abs() <= 1,
        "{stretched:?}"
    );

    let handle = on_screen(&driver, stretched.x1, stretched.y1) + egui::vec2(4.0, -4.0);
    driver.drag(
        handle,
        handle + egui::vec2(0.0, 40.0),
        PointerButton::Primary,
        Modifiers::NONE,
    );
    let turned = box_of(&driver, 1);
    assert!(turned.y1 > stretched.y1 && turned.y0 < stretched.y0);
}

/// The box of rotated text comes from real fonts, not from one font size per character.
#[test]
fn stage4_rotated_text_is_measured_with_its_font() {
    let text = TextObject {
        bbox: LEFT,
        fill: DrawColor::BLACK,
        background_hint: DrawColor::WHITE,
        font_id: 1,
        font_size_x: 12_800,
        font_size_y: 12_800,
        baseline_x: LEFT.x0,
        baseline_y: LEFT.y0,
        text: "illicit".into(),
    };
    let table = DrawObject::FontTable(vec![FontEntry {
        id: 1,
        name: "Homerton.Medium".into(),
    }]);
    let mut driver = with_objects([table, DrawObject::Text(text)]);
    let index = driver.app.objects().len() - 1;
    let select = PointerButton::Primary;
    driver.click(middle(&driver, LEFT), select, Modifiers::NONE);
    assert_eq!(picked(&driver), [index]);

    // Straight up from the middle of the box: a quarter turn, or close to it.
    let handle = on_screen(&driver, LEFT.x1, LEFT.y1) + egui::vec2(4.0, -4.0);
    let centre = middle(&driver, LEFT);
    let arm = handle - centre;
    let to = centre + egui::vec2(arm.y, -arm.x);
    driver.drag(handle, to, select, Modifiers::NONE);
    let DrawObject::Raw {
        object_type: 12,
        bbox: Some(turned),
        ..
    } = &driver.app.objects()[index]
    else {
        panic!("expected transformed text");
    };
    let (across, along) = (turned.x1 - turned.x0, turned.y1 - turned.y0);
    // The letters are 1.888 em wide with the space around them, which is 24166 units. The
    // estimate for a missing font would be 7 em.
    assert!((22_500..24_166).contains(&along), "{turned:?}");
    assert!((8000..13_000).contains(&across), "{turned:?}");
}

/// `0x17210` leaves the pointer alone during a rotation, even if the grid is locked.
#[test]
fn stage4_rotation_ignores_a_locked_grid_like_draw() {
    let turned = |locked: bool| {
        let mut driver = with_squares();
        if locked {
            driver.press_key(Key::F1, Modifiers::SHIFT);
        }
        let at = middle(&driver, LEFT);
        driver.click(at, PointerButton::Primary, Modifiers::NONE);
        let handle = on_screen(&driver, LEFT.x1, LEFT.y1) + egui::vec2(4.0, -4.0);
        let to = handle + egui::vec2(3.0, 23.0);
        driver.drag(handle, to, PointerButton::Primary, Modifiers::NONE);
        box_of(&driver, 1)
    };
    assert_ne!(turned(false), LEFT);
    assert_eq!(turned(false), turned(true));
}

fn undo(driver: &mut Driver) {
    driver.press_key(Key::F8, Modifiers::NONE);
}

fn redo(driver: &mut Driver) {
    driver.press_key(Key::F9, Modifiers::NONE);
}

#[test]
fn stage4_undo_and_redo_go_through_clicks_and_moves_like_draw() {
    let mut driver = with_squares();
    let (none, select) = (Modifiers::NONE, PointerButton::Primary);
    let original = driver.app.objects().to_vec();
    assert!(!driver.app.can_undo() && !driver.app.can_redo());

    // Selecting and moving are separate steps, although this is one drag.
    let from = middle(&driver, LEFT);
    driver.drag(from, from + egui::vec2(50.0, -30.0), select, none);
    let moved = driver.app.objects().to_vec();
    assert_ne!(moved, original);

    undo(&mut driver);
    assert_eq!(driver.app.objects(), original);
    assert_eq!(picked(&driver), [1]);
    undo(&mut driver);
    assert!(picked(&driver).is_empty() && !driver.app.can_undo());
    undo(&mut driver);
    assert_eq!(driver.app.objects(), original);

    redo(&mut driver);
    assert_eq!(picked(&driver), [1]);
    assert_eq!(driver.app.objects(), original);
    redo(&mut driver);
    assert_eq!(driver.app.objects(), moved);
    assert!(!driver.app.can_redo());
    undo(&mut driver);
    assert_eq!(driver.app.objects(), original);
}

/// `!Draw` turns objects back about the middle of their new box, which is somewhere else
/// for a triangle.
#[test]
fn stage4_undoing_a_rotation_or_stretch_is_exact() {
    let mut triangle = kurbo::BezPath::new();
    triangle.move_to((f64::from(LEFT.x0), f64::from(LEFT.y0)));
    triangle.line_to((f64::from(LEFT.x1), f64::from(LEFT.y0)));
    triangle.line_to((f64::from(LEFT.x0), f64::from(LEFT.y1)));
    triangle.close_path();
    for (corner, out, by) in [
        ((LEFT.x1, LEFT.y1), (4.0, -4.0), (0.0, 40.0)),
        // To the left of the object's left edge, which mirrors it.
        ((LEFT.x1, LEFT.y0), (4.0, 4.0), (-90.0, 10.0)),
    ] {
        let mut driver = with_objects([path(LEFT, triangle.clone())]);
        let original = driver.app.objects().to_vec();
        let select = PointerButton::Primary;
        driver.click(
            on_screen(&driver, LEFT.x0 + 5000, LEFT.y0 + 5000),
            select,
            Modifiers::NONE,
        );
        let handle = on_screen(&driver, corner.0, corner.1) + egui::Vec2::from(out);
        driver.drag(
            handle,
            handle + egui::Vec2::from(by),
            select,
            Modifiers::NONE,
        );
        let changed = driver.app.objects().to_vec();
        assert_ne!(changed, original);
        for _ in 0..3 {
            undo(&mut driver);
            assert_eq!(driver.app.objects(), original);
            redo(&mut driver);
            assert_eq!(driver.app.objects(), changed);
        }
    }
}

#[test]
fn stage4_a_box_is_undone_together_with_the_click_that_started_it() {
    let mut driver = with_squares();
    let none = Modifiers::NONE;
    let (left, right) = (middle(&driver, LEFT), middle(&driver, RIGHT));
    let select = PointerButton::Primary;
    let from = on_screen(&driver, LEFT.x0 - 10_000, LEFT.y0 - 10_000);
    driver.click(right, select, none);
    driver.drag(from, left, select, none);
    assert_eq!(picked(&driver), [1]);
    undo(&mut driver);
    assert_eq!(picked(&driver), [2]);
    redo(&mut driver);
    assert_eq!(picked(&driver), [1]);
    undo(&mut driver);

    // With Shift the click does nothing, so the box is a step by itself.
    driver.drag(from, left, select, Modifiers::SHIFT);
    // The object must be inside the box.
    assert_eq!(picked(&driver), [2]);
    let inside = on_screen(&driver, LEFT.x1 + 5_000, LEFT.y1 + 5_000);
    driver.drag(from, inside, select, Modifiers::SHIFT);
    assert_eq!(picked(&driver), [1, 2]);
    undo(&mut driver);
    assert_eq!(picked(&driver), [2]);
    undo(&mut driver);
    assert!(picked(&driver).is_empty() && !driver.app.can_undo());
}

/// `0x20a3c` starts a step before it looks for an object.
#[test]
fn stage4_clicks_on_nothing_are_not_undo_steps() {
    let mut driver = with_squares();
    let (none, select) = (Modifiers::NONE, PointerButton::Primary);
    let nothing = middle(&driver, LEFT) + egui::vec2(0.0, 100.0);
    driver.click(nothing, select, Modifiers::SHIFT);
    driver.click(nothing, select, none);
    driver.drag(nothing, nothing + egui::vec2(5.0, 20.0), select, none);
    assert!(!driver.app.can_undo());

    // Nor do they lose what can be redone.
    let from = middle(&driver, LEFT);
    driver.drag(from, from + egui::vec2(50.0, -30.0), select, none);
    let moved = driver.app.objects().to_vec();
    undo(&mut driver);
    undo(&mut driver);
    assert!(picked(&driver).is_empty());
    driver.click(nothing, select, none);
    redo(&mut driver);
    redo(&mut driver);
    assert_eq!(driver.app.objects(), moved);
}

/// The press before the box was not a step, so the box must not become part of an earlier one.
#[test]
fn stage4_a_box_after_a_click_on_nothing_is_a_step_of_its_own() {
    let mut driver = with_squares();
    let (none, select) = (Modifiers::NONE, PointerButton::Primary);
    let nothing = middle(&driver, LEFT) + egui::vec2(0.0, 100.0);
    driver.click(middle(&driver, LEFT), select, none);
    driver.click(nothing, select, none);
    assert!(picked(&driver).is_empty());
    driver.drag(nothing, middle(&driver, LEFT), select, none);
    assert_eq!(picked(&driver), [1]);
    undo(&mut driver);
    assert!(picked(&driver).is_empty());
    undo(&mut driver);
    assert_eq!(picked(&driver), [1]);
}

#[test]
fn stage4_a_change_after_undo_ends_redo() {
    let mut driver = with_squares();
    let (none, select) = (Modifiers::NONE, PointerButton::Primary);
    let from = middle(&driver, LEFT);
    driver.drag(from, from + egui::vec2(50.0, 0.0), select, none);
    undo(&mut driver);
    assert!(driver.app.can_redo());
    driver.click(middle(&driver, RIGHT), select, none);
    assert!(!driver.app.can_redo());
    undo(&mut driver);
    assert_eq!(picked(&driver), [1]);
}

#[test]
fn stage4_undo_does_nothing_during_a_drag_or_in_another_drawing() {
    let mut driver = with_squares();
    let (none, select) = (Modifiers::NONE, PointerButton::Primary);
    let from = middle(&driver, LEFT);
    let to = from + egui::vec2(50.0, 0.0);
    driver.button(from, select, true, none);
    driver.frame(none, vec![Event::PointerMoved(to)]);
    undo(&mut driver);
    assert!(driver.app.select_tool().is_dragging());
    assert_eq!(picked(&driver), [1]);
    driver.button(to, select, false, none);
    assert_ne!(box_of(&driver, 1), LEFT);

    driver.app.new_drawing();
    assert!(!driver.app.can_undo());
    undo(&mut driver);
    assert!(driver.app.objects().is_empty());
}

/// `!Draw` has 8192 bytes for undo, so this stretch could not be undone there.
#[test]
fn stage4_large_changes_can_be_undone() {
    let mut zigzag = kurbo::BezPath::new();
    zigzag.move_to((f64::from(LEFT.x0), f64::from(LEFT.y0)));
    for i in 1..=3000 {
        let y = if i % 2 == 0 { LEFT.y0 } else { LEFT.y1 };
        zigzag.line_to((f64::from(LEFT.x0 + i * 10), f64::from(y)));
    }
    let mut driver = with_objects([path(LEFT, zigzag)]);
    let original = driver.app.objects().to_vec();
    let select = PointerButton::Primary;
    driver.click(middle(&driver, LEFT), select, Modifiers::NONE);
    let handle = on_screen(&driver, LEFT.x1, LEFT.y0) + egui::vec2(4.0, 4.0);
    let to = handle + egui::vec2(20.0, 20.0);
    driver.drag(handle, to, select, Modifiers::NONE);
    assert_ne!(driver.app.objects(), original);
    undo(&mut driver);
    assert_eq!(driver.app.objects(), original);
}

/// A triangle and a square that were turned by 45° and then undone with `F8`. `!Draw`
/// leaves the triangle in the wrong place: see `docs/fixes.md`.
#[test]
fn stage4_undoing_a_rotation_does_not_move_objects_like_draw() {
    let paths = |bytes: &[u8]| -> Vec<DrawObject> {
        let objects = DrawDocument::parse(bytes).unwrap().objects;
        let is_path = |object: &DrawObject| matches!(object, DrawObject::Path(_));
        objects.into_iter().filter(is_path).collect()
    };
    let boxes = |objects: &[DrawObject]| -> Vec<[i32; 4]> {
        let bbox = |object: &DrawObject| match object {
            DrawObject::Path(path) => [path.bbox.x0, path.bbox.y0, path.bbox.x1, path.bbox.y1],
            other => panic!("not a path: {other:?}"),
        };
        objects.iter().map(bbox).collect()
    };
    let before = paths(include_bytes!("data/draw147_undo_rotation_before.aff"));
    let after = boxes(&paths(include_bytes!(
        "data/draw147_undo_rotation_after.aff"
    )));
    let mut selection = Selection::default();
    selection.add(0);
    selection.add(1);

    let mut objects = before.clone();
    let step = Step::change(&objects, &selection);
    transform(
        &mut objects,
        &selection,
        TransformEntry::Rotate(45.0),
        &NoFonts,
    )
    .unwrap();

    // Turning back gives what `!Draw` saved, with the triangle a quarter of its width away.
    let mut turned_back = objects.clone();
    let back = TransformEntry::Rotate(-45.0);
    transform(&mut turned_back, &selection, back, &NoFonts).unwrap();
    for (ours, draw) in boxes(&turned_back).iter().zip(&after) {
        for (ours, draw) in ours.iter().zip(draw) {
            assert!((ours - draw).abs() <= 2, "{ours} is not {draw}");
        }
    }
    assert!(after[0][0] - boxes(&before)[0][0] > 23_000);

    let mut history = History::default();
    history.push(step);
    history.undo(&mut objects, &mut selection, &mut Tool::default());
    assert_eq!(objects, before);
}

fn type_keys(driver: &mut Driver, text: &str) {
    for c in text.chars() {
        driver.frame(Modifiers::NONE, vec![Event::Text(c.into())]);
    }
}

/// The text of each text object, and where it is.
fn texts(driver: &Driver) -> Vec<(String, (i32, i32))> {
    let objects = driver.app.objects().iter();
    objects
        .filter_map(|object| match object {
            DrawObject::Text(t) => Some((t.text.clone(), (t.baseline_x, t.baseline_y))),
            _ => None,
        })
        .collect()
}

fn words(driver: &Driver) -> Vec<String> {
    texts(driver).into_iter().map(|(text, _)| text).collect()
}

const NONE: Modifiers = Modifiers::NONE;
const SELECT: PointerButton = PointerButton::Primary;
const RIGHT_BUTTON: PointerButton = PointerButton::Secondary;

#[test]
fn stage4_typed_text_is_added_to_a_new_drawing() {
    let mut driver = Driver::new();
    type_keys(&mut driver, "lost");
    driver.press_key(Key::F7, Modifiers::CTRL);
    assert_eq!(driver.app.tool(), Tool::Text);
    // There is no caret yet.
    type_keys(&mut driver, "lost");
    assert!(driver.app.objects().is_empty());

    let at = driver.origin + egui::vec2(100.0, 100.0);
    driver.click(at, SELECT, NONE);
    type_keys(&mut driver, "One £x");
    driver.press_key(Key::Backspace, NONE);
    assert!(driver.app.objects().is_empty(), "not completed yet");
    driver.press_key(Key::Enter, NONE);
    type_keys(&mut driver, "two");
    driver.press_key(Key::Enter, NONE);
    driver.press_key(Key::Enter, NONE);
    // Keys in one frame are used in order.
    let enter = Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: NONE,
    };
    let keys = vec![Event::Text("a".into()), enter, Event::Text("b".into())];
    driver.frame(NONE, keys);
    driver.press_key(Key::Escape, NONE);

    let found = texts(&driver);
    let (x, y) = found[0].1;
    // Each line is the height of the system font below, and an empty one only moves down.
    let expected = [("One £", 0), ("two", 1), ("a", 3)];
    let expected = expected.map(|(text, line)| (text.to_owned(), (x, y - line * 8192)));
    assert_eq!(found, expected);
    let start = on_screen(&driver, x, y);
    assert!(start.distance(at) <= 1.0, "{start:?}");
    assert_eq!(driver.app.tool(), Tool::Text);
    assert!(driver.app.text_entry().is_empty());
}

#[test]
fn stage4_buttons_complete_lines_of_text() {
    let mut driver = Driver::new();
    driver.press_key(Key::Tab, NONE);
    let at = |x: f32| driver.origin + egui::vec2(x, 100.0);
    let (a, b, c) = (at(50.0), at(150.0), at(250.0));
    driver.click(a, SELECT, NONE);
    type_keys(&mut driver, "a");
    driver.click(b, SELECT, NONE);
    assert_eq!(words(&driver), ["a"]);
    type_keys(&mut driver, "b");
    driver.click(c, RIGHT_BUTTON, NONE);
    assert_eq!(words(&driver), ["a", "b"]);
    assert!(driver.app.text_entry().is_empty());

    driver.click(c, SELECT, NONE);
    assert!(!driver.app.text_entry().is_empty());
    driver.click(c, SELECT, NONE);
    assert!(driver.app.text_entry().is_empty(), "a double-click");
    assert_eq!(words(&driver), ["a", "b"]);
}

#[test]
fn stage4_text_starts_on_a_locked_grid_but_lines_below_do_not_like_draw() {
    let mut driver = Driver::new();
    driver.press_key(Key::F1, Modifiers::SHIFT);
    driver.press_key(Key::Tab, NONE);
    driver.click(driver.origin + egui::vec2(103.0, 107.0), SELECT, NONE);
    type_keys(&mut driver, "a");
    driver.press_key(Key::Enter, NONE);
    type_keys(&mut driver, "b");
    driver.press_key(Key::F6, NONE);
    let found = texts(&driver);
    let (a, b) = (found[0].1, found[1].1);
    assert_eq!(driver.app.view().snap(a), a);
    assert_eq!(b, (a.0, a.1 - 8192));
    assert_ne!(driver.app.view().snap(b), b);
}

/// Seen in the live program, with the same keys.
#[test]
fn stage4_changing_tool_is_one_step_with_the_line_and_the_selection_like_draw() {
    let mut driver = with_squares();
    let left = middle(&driver, LEFT);
    driver.click(left, SELECT, NONE);
    driver.press_key(Key::Tab, NONE);
    assert!(picked(&driver).is_empty());
    driver.click(left, SELECT, NONE);
    type_keys(&mut driver, "abc");
    // No step can be undone while there is a caret, only letters.
    assert!(!driver.app.can_undo());
    undo(&mut driver);
    assert_eq!(driver.app.tool(), Tool::Text);
    assert!(!driver.app.text_entry().is_empty());

    driver.press_key(Key::F6, NONE);
    assert_eq!((driver.app.tool(), words(&driver).len()), (Tool::Select, 1));
    let done = driver.app.objects().to_vec();

    undo(&mut driver);
    assert_eq!((driver.app.tool(), words(&driver).len()), (Tool::Text, 0));
    undo(&mut driver);
    assert_eq!(driver.app.tool(), Tool::Select);
    assert_eq!(picked(&driver), [1]);

    redo(&mut driver);
    assert_eq!(driver.app.tool(), Tool::Text);
    assert!(picked(&driver).is_empty());
    redo(&mut driver);
    assert_eq!(driver.app.tool(), Tool::Select);
    assert_eq!(driver.app.objects(), done);
}

#[test]
fn stage4_each_line_of_text_is_a_step() {
    let mut driver = Driver::new();
    driver.press_key(Key::Tab, NONE);
    driver.click(driver.origin + egui::vec2(100.0, 100.0), SELECT, NONE);
    for line in ["a", "b"] {
        type_keys(&mut driver, line);
        driver.press_key(Key::Enter, NONE);
    }
    // The tool in use can be chosen again without completing the line.
    type_keys(&mut driver, "c");
    driver.press_key(Key::Tab, NONE);
    assert_eq!(words(&driver), ["a", "b"]);
    driver.press_key(Key::Escape, NONE);
    undo(&mut driver);
    assert_eq!(words(&driver), ["a"]);
    undo(&mut driver);
    assert!(words(&driver).is_empty());
    redo(&mut driver);
    redo(&mut driver);
    assert_eq!(words(&driver), ["a", "b"]);
}

#[test]
fn stage4_tab_and_view_keys_do_not_disturb_typing() {
    let mut driver = Driver::new();
    driver.press_key(Key::Tab, NONE);
    assert!(!driver.ctx.egui_wants_keyboard_input());
    driver.click(driver.origin + egui::vec2(100.0, 100.0), SELECT, NONE);
    type_keys(&mut driver, "a");
    driver.key(Key::Plus);
    assert_eq!(numbers(driver.app.view()), (2, 1));
    type_keys(&mut driver, "b");
    driver.press_key(Key::F6, NONE);
    assert_eq!(words(&driver), ["ab"]);
    // Only the Select tool moves things.
    let before = driver.app.objects().to_vec();
    driver.press_key(Key::Tab, NONE);
    let (x, y) = texts(&driver)[0].1;
    let from = on_screen(&driver, x + 2000, y + 2000);
    driver.drag(from, from + egui::vec2(40.0, 40.0), SELECT, NONE);
    assert_eq!(driver.app.objects(), before);
}

#[test]
fn stage4_a_new_drawing_has_no_line_of_text() {
    let mut driver = Driver::new();
    driver.press_key(Key::Tab, NONE);
    driver.click(driver.origin + egui::vec2(100.0, 100.0), SELECT, NONE);
    type_keys(&mut driver, "a");
    driver.app.new_drawing();
    assert_eq!(driver.app.tool(), Tool::Select);
    assert!(driver.app.text_entry().is_empty() && !driver.app.can_undo());
}

#[test]
fn stage4_the_caret_follows_the_text() {
    let fonts = DrawingFonts::new(&[DrawObject::FontTable(vec![FontEntry {
        id: 1,
        name: "Trinity.Medium".to_owned(),
    }])]);
    let mut entry = TextEntry::default();
    assert_eq!(entry.caret(&fonts), None);
    entry.click((1000, 9000), &fonts);
    entry.type_char('a');
    entry.type_char(' ');
    let caret = entry.caret(&fonts).unwrap();
    assert_eq!(
        (caret.bottom, caret.height),
        ((1000 + 2 * 4096, 9000 - 1024), 8192)
    );

    entry.set_style(TextStyle {
        font_id: 1,
        font_size: (12800, 12800),
        ..TextStyle::default()
    });
    let caret = entry.caret(&fonts).unwrap();
    let width = fonts.text_width(1, (12800, 12800), "a ").unwrap();
    assert!((f64::from(caret.bottom.0) - 1000.0 - width).abs() <= 1.0);
    // The same height as the distance between lines.
    assert_eq!(caret.height, 60 * 256);
    assert!(caret.bottom.1 < 9000 && caret.bottom.1 + caret.height > 9000 + 6400);
}

#[test]
fn stage4_text_and_the_caret_are_drawn_while_typing() {
    let mut driver = Driver::new();
    let black = |driver: &Driver| {
        let picture = driver.picture.as_ref().unwrap();
        let dark = picture.pixels.iter().filter(|pixel| pixel.r() < 64);
        dark.count()
    };
    driver.press_key(Key::Tab, NONE);
    assert_eq!((black(&driver), driver.red_lines), (0, 0));
    driver.click(driver.origin + egui::vec2(100.0, 100.0), SELECT, NONE);
    assert_eq!((black(&driver), driver.red_lines), (0, 3));
    type_keys(&mut driver, "H");
    let one = black(&driver);
    type_keys(&mut driver, "H");
    assert!(one > 0 && black(&driver) > one);
    driver.press_key(Key::Backspace, NONE);
    assert_eq!((black(&driver), driver.red_lines), (one, 3));
    driver.press_key(Key::F6, NONE);
    assert_eq!((black(&driver), driver.red_lines), (one, 0));
    undo(&mut driver);
    assert_eq!(black(&driver), 0);

    driver.click(driver.origin + egui::vec2(100.0, 100.0), SELECT, NONE);
    type_keys(&mut driver, "H");
    driver.press_key(Key::Escape, NONE);
    assert_eq!((black(&driver), driver.red_lines), (0, 0));
}

fn text_object(driver: &Driver, index: usize) -> &TextObject {
    match &driver.app.objects()[index] {
        DrawObject::Text(text) => text,
        other => panic!("not text: {other:?}"),
    }
}

fn path_object(driver: &Driver, index: usize) -> &PathObject {
    match &driver.app.objects()[index] {
        DrawObject::Path(path) => path,
        other => panic!("not a path: {other:?}"),
    }
}

#[test]
fn stage4_the_style_menu_changes_new_text_and_the_line_being_typed() {
    let mut driver = Driver::new();
    driver.press_key(Key::F7, Modifiers::CTRL);
    let at = driver.origin + egui::vec2(100.0, 100.0);
    driver.click(at, SELECT, NONE);
    type_keys(&mut driver, "one");
    for label in ["Style", "Font name", "Trinity", "Bold"] {
        driver.choose(label);
    }
    for label in ["Style", "Font size", "20"] {
        driver.choose(label);
    }
    driver.app.change_style(&[StyleChange::TextColour(RED)]);
    // The caret is still there after using the menu.
    type_keys(&mut driver, " more");
    driver.press_key(Key::Enter, NONE);
    type_keys(&mut driver, "two");
    driver.press_key(Key::Enter, NONE);

    for (index, text) in ["one more", "two"].into_iter().enumerate() {
        let object = text_object(&driver, index);
        assert_eq!(object.text, text);
        assert_eq!((object.font_id, object.fill), (1, RED));
        assert_eq!((object.font_size_x, object.font_size_y), (12_800, 12_800));
    }
    // A new drawing starts with the standard style.
    driver.app.new_drawing();
    driver.press_key(Key::F7, Modifiers::CTRL);
    driver.click(at, SELECT, NONE);
    type_keys(&mut driver, "three");
    driver.press_key(Key::Enter, NONE);
    let object = text_object(&driver, 0);
    assert_eq!((object.font_id, object.fill), (0, DrawColor::BLACK));
}

const RED: DrawColor = DrawColor::from_rgb(0xdd, 0, 0);

#[test]
fn stage4_the_style_menu_changes_selected_objects_in_one_step() {
    let mut driver = with_squares();
    let left = middle(&driver, LEFT);
    driver.click(left, SELECT, NONE);
    let before = driver.app.objects().to_vec();
    // Choosing a size also chooses the triangle cap.
    for label in ["Style", "Start cap", "Triangle height", "×3"] {
        driver.choose(label);
    }
    let style = &path_object(&driver, 1).style;
    assert_eq!(style.start_cap, CapStyle::Triangle);
    assert_eq!(style.cap_length, 48);
    assert_eq!(driver.app.objects()[2], before[2], "not selected");

    let after = driver.app.objects().to_vec();
    undo(&mut driver);
    assert_eq!(driver.app.objects(), before);
    redo(&mut driver);
    assert_eq!(driver.app.objects(), after);
}

#[test]
fn stage4_a_typed_line_width_is_used_once_and_brought_into_range() {
    let mut driver = with_squares();
    let left = middle(&driver, LEFT);
    driver.click(left, SELECT, NONE);
    // The box shows the width in use, after the same number in the list if it is there.
    // What is not a number is ignored.
    for (now, typed, width) in [
        ("0", "3", 1920),
        ("3", "2.5", 1600),
        ("2.5", "5000", 639_999),
        ("999.998", "x", 639_999),
    ] {
        for label in ["Style", "Line width", now] {
            driver.choose(label);
        }
        let before = path_object(&driver, 1).outline_width;
        driver.press_key(Key::A, Modifiers::COMMAND);
        type_keys(&mut driver, typed);
        assert_eq!(path_object(&driver, 1).outline_width, before, "too early");
        driver.press_key(Key::Enter, NONE);
        assert_eq!(path_object(&driver, 1).outline_width, width, "{typed}");
        driver.frame(NONE, vec![]);
    }
    for width in [1600, 1920] {
        undo(&mut driver);
        assert_eq!(path_object(&driver, 1).outline_width, width);
    }
}

#[test]
fn stage4_the_style_menu_greys_out_what_is_not_selected() {
    let mut driver = with_squares();
    driver.choose("Style");
    driver.choose("Line width");
    assert!(driver.labels.iter().all(|(text, _)| text != "Thin"));
    driver.choose("Style");

    let left = middle(&driver, LEFT);
    driver.click(left, SELECT, NONE);
    driver.choose("Style");
    driver.choose("Font name");
    assert!(driver.labels.iter().all(|(text, _)| text != "System Font"));
    driver.choose("Line width");
    assert!(driver.labels.iter().any(|(text, _)| text == "Thin"));
}

#[test]
fn stage4_the_pointer_shows_what_a_drag_would_do() {
    use egui::CursorIcon;
    let mut driver = with_squares();
    let grip = 4.0;
    let inside = middle(&driver, LEFT);
    let stretch = on_screen(&driver, LEFT.x1, LEFT.y0) + egui::vec2(grip, grip);
    let rotate = on_screen(&driver, LEFT.x1, LEFT.y1) + egui::vec2(grip, -grip);
    let over = |driver: &mut Driver, at: Pos2| {
        driver.frame(NONE, vec![Event::PointerMoved(at)]);
        driver.frame(NONE, vec![]);
        driver.cursor
    };
    for at in [inside, stretch, rotate] {
        assert_eq!(over(&mut driver, at), CursorIcon::Default, "not selected");
    }
    driver.click(inside, SELECT, NONE);
    assert_eq!(over(&mut driver, inside), CursorIcon::Move);
    assert_eq!(over(&mut driver, stretch), CursorIcon::ResizeNwSe);
    assert_eq!(over(&mut driver, rotate), CursorIcon::Grab);
    // It stays the same during the drag, wherever the pointer is.
    driver.button(rotate, SELECT, true, NONE);
    driver.frame(NONE, vec![Event::PointerMoved(inside)]);
    assert_eq!(over(&mut driver, inside), CursorIcon::Grabbing);
    driver.button(inside, SELECT, false, NONE);

    driver.press_key(Key::F7, Modifiers::CTRL);
    assert_eq!(over(&mut driver, inside), CursorIcon::Text);
    driver.press_key(Key::F9, Modifiers::CTRL);
    assert_eq!(over(&mut driver, inside), CursorIcon::Crosshair);
    // Not over the toolbox.
    assert_ne!(over(&mut driver, pos2(20.0, 400.0)), CursorIcon::Crosshair);
}

/// The contrast between two greys, as WCAG defines it.
fn contrast(a: egui::Color32, b: egui::Color32) -> f32 {
    let [a, b] = [a, b].map(|c| egui::Rgba::from(c).r() + 0.05);
    a.max(b) / a.min(b)
}

#[test]
fn stage4_the_outline_of_a_drag_can_be_seen_on_white_and_on_black() {
    use egui::{Color32, Shape, epaint::ColorMode};
    let mut driver = with_squares();
    let from = middle(&driver, LEFT);
    driver.click(from, SELECT, NONE);
    driver.button(from, SELECT, true, NONE);
    let to = from + egui::vec2(30.0, 30.0);
    driver.frame(NONE, vec![Event::PointerMoved(to)]);
    driver.frame(NONE, vec![Event::PointerMoved(to)]);
    let lines = driver.shapes.iter().filter_map(|shape| match shape {
        Shape::Path(path) if path.closed && path.points.len() == 4 => match path.stroke.color {
            ColorMode::Solid(colour) if path.stroke.width > 0.0 => Some(colour),
            _ => None,
        },
        _ => None,
    });
    let lines: Vec<_> = lines.collect();
    for background in [Color32::WHITE, Color32::BLACK] {
        let best = lines.iter().map(|&line| contrast(line, background));
        assert!(best.fold(0.0, f32::max) >= 3.0, "{background:?} {lines:?}");
    }
}

#[test]
fn stage4_the_status_bar_says_what_to_do_next() {
    let mut driver = Driver::new();
    assert!(shows(
        &driver,
        "Click an object, or drag a box around several"
    ));
    driver.press_key(Key::F9, Modifiers::CTRL);
    assert!(shows(&driver, "Click where the path starts"));
    let at = driver.origin + egui::vec2(100.0, 100.0);
    driver.click(at, SELECT, NONE);
    driver.frame(NONE, vec![]);
    assert!(shows(
        &driver,
        "Click for each point. Double-click or right-click to finish"
    ));
}

/// Clicks on the button beside a name in the style panel, which has no text if it is a colour.
fn open_in_panel(driver: &mut Driver, name: &str) {
    let found = driver.labels.iter().find(|(text, _)| text == name);
    let (_, rect) = found.unwrap_or_else(|| panic!("no {name:?} in {:?}", driver.labels));
    let panel = egui::containers::panel::PanelState::load(&driver.ctx, "style_panel".into());
    let at = pos2(panel.unwrap().outer_rect.right() - 50.0, rect.center().y);
    driver.click(at, SELECT, NONE);
    driver.frame(NONE, vec![]);
    driver.frame(NONE, vec![]);
}

fn shows(driver: &Driver, text: &str) -> bool {
    driver.labels.iter().any(|(label, _)| label == text)
}

#[test]
fn stage4_the_style_panel_shows_and_changes_the_selection() {
    let mut driver = with_squares();
    driver.frame(NONE, vec![]);
    assert!(shows(&driver, "Nothing selected") && !shows(&driver, "Line width"));
    let left = middle(&driver, LEFT);
    driver.click(left, SELECT, NONE);
    driver.frame(NONE, vec![]);
    assert!(shows(&driver, "1 object selected") && shows(&driver, "Thin"));
    // There is no text in the selection.
    assert!(!shows(&driver, "Font name"));

    let before = driver.app.objects().to_vec();
    open_in_panel(&mut driver, "Line width");
    driver.choose("2");
    assert_eq!(path_object(&driver, 1).outline_width, 1280);
    // The menu has closed, and the panel shows the new width.
    assert!(shows(&driver, "2") && !shows(&driver, "0.25"));
    open_in_panel(&mut driver, "Start cap");
    driver.choose("Triangle height");
    driver.choose("×3");
    let style = &path_object(&driver, 1).style;
    assert_eq!(
        (style.start_cap, style.cap_length),
        (CapStyle::Triangle, 48)
    );
    undo(&mut driver);
    undo(&mut driver);
    assert_eq!(driver.app.objects(), before);
    assert_eq!(picked(&driver), [1]);
}

#[test]
fn stage4_the_style_panel_mixes_colours() {
    let mut driver = with_squares();
    let left = middle(&driver, LEFT);
    driver.click(left, SELECT, NONE);
    driver.frame(NONE, vec![]);
    let before = path_object(&driver, 1).fill;
    open_in_panel(&mut driver, "Fill colour");
    let (_, ok) = driver.labels.iter().find(|(text, _)| text == "OK").unwrap();
    let at = ok.left_top() + egui::vec2(60.0, -60.0);
    driver.drag(at, at + egui::vec2(20.0, -10.0), SELECT, NONE);
    assert_eq!(path_object(&driver, 1).fill, before);
    driver.choose("OK");
    assert_ne!(path_object(&driver, 1).fill, before);
}

#[test]
fn stage4_a_desktop_colour_is_used_when_it_is_clicked() {
    let mut driver = with_squares();
    let left = middle(&driver, LEFT);
    driver.click(left, SELECT, NONE);
    for label in ["Style", "Fill colour"] {
        driver.choose(label);
    }
    let none = driver.labels.iter().rev().find(|(text, _)| text == "None");
    let corner = none.unwrap().1.left_bottom();
    // The second row, 28 below the first. Red is the fourth in it.
    let at = corner + egui::vec2(3.0 * 28.0 + 8.0, 28.0 + 18.0);
    driver.click(at, SELECT, NONE);
    assert_eq!(path_object(&driver, 1).fill, RED);
}

#[test]
fn stage4_the_style_panel_is_about_new_objects_with_other_tools() {
    let mut driver = Driver::new();
    driver.press_key(Key::F9, Modifiers::CTRL);
    driver.frame(NONE, vec![]);
    assert!(shows(&driver, "New objects") && shows(&driver, "Font name"));
    let narrow = canvas_size(&driver).x;
    driver.choose("View");
    driver.choose("Style panel");
    assert!(!shows(&driver, "New objects") && canvas_size(&driver).x > narrow);
}

#[test]
fn stage4_a_mixed_colour_is_used_when_ok_is_chosen() {
    let mut driver = with_squares();
    let left = middle(&driver, LEFT);
    driver.click(left, SELECT, NONE);
    for label in ["Style", "Fill colour"] {
        driver.choose(label);
    }
    let before = path_object(&driver, 1).fill;
    let (_, ok) = driver.labels.iter().find(|(text, _)| text == "OK").unwrap();
    // The square for brightness is just above.
    let at = ok.left_top() + egui::vec2(60.0, -60.0);
    driver.drag(at, at + egui::vec2(20.0, -10.0), SELECT, NONE);
    assert_eq!(path_object(&driver, 1).fill, before);
    driver.choose("OK");
    let mixed = path_object(&driver, 1).fill;
    assert_ne!(mixed, before);
    undo(&mut driver);
    assert_eq!(path_object(&driver, 1).fill, before);

    for label in ["Style", "Fill colour", "None"] {
        driver.choose(label);
    }
    assert_eq!(path_object(&driver, 1).fill, DrawColor::TRANSPARENT);
}

#[test]
fn stage4_fonts_keep_their_numbers_through_undo() {
    let text = text_at((100_000, 300_000));
    let mut driver = with_objects([DrawObject::Text(text)]);
    let bbox = text_object(&driver, 1).bbox;
    let at = middle(&driver, bbox);
    driver.click(at, SELECT, NONE);
    driver.app.change_font(Some("Homerton.Medium"));
    driver.app.change_font(Some("Corpus.Bold"));
    assert_eq!(text_object(&driver, 1).font_id, 2);
    undo(&mut driver);
    assert_eq!(text_object(&driver, 1).font_id, 1);
    undo(&mut driver);
    assert_eq!(text_object(&driver, 1).font_id, 0);
    assert_eq!(text_object(&driver, 1).bbox, bbox);
    driver.app.change_font(Some("corpus.bold"));
    assert_eq!(text_object(&driver, 1).font_id, 2);
}

/// "abc" in the system font.
fn text_at(baseline: (i32, i32)) -> TextObject {
    let mut entry = TextEntry::new(TextStyle::default());
    entry.click(baseline, &NoFonts);
    "abc".chars().for_each(|c| assert!(entry.type_char(c)));
    entry.finish(&NoFonts).unwrap()
}

#[test]
fn stage4_undo_does_not_change_the_style_of_new_text_back_like_draw() {
    let mut driver = with_objects([DrawObject::Text(text_at((100_000, 300_000)))]);
    let at = middle(&driver, text_object(&driver, 1).bbox);
    driver.click(at, SELECT, NONE);
    driver.app.change_style(&[StyleChange::TextColour(RED)]);
    undo(&mut driver);
    assert_eq!(text_object(&driver, 1).fill, DrawColor::BLACK);
    driver.press_key(Key::F7, Modifiers::CTRL);
    assert_eq!(driver.app.text_entry().style().fill, RED);
}

/// Each dash of the outline takes memory, and a damaged file can have a box that is a million times
/// as wide as the window.
#[test]
fn stage4_the_outline_of_a_very_large_box_has_only_the_dashes_that_can_be_seen() {
    let dashes = |bbox: DrawBBox| {
        let rect = kurbo::Rect::new(100_000.0, 300_000.0, 130_000.0, 330_000.0);
        let mut driver = with_objects([path(bbox, kurbo::Shape::to_path(&rect, 1.0))]);
        driver.press_key(Key::A, Modifiers::CTRL);
        assert_eq!(driver.app.select_tool().selection().objects().len(), 1);
        driver.frame(NONE, vec![]);
        let lines = driver.shapes.iter();
        lines
            .filter(|shape| matches!(shape, egui::Shape::LineSegment { .. }))
            .count()
    };
    let usual = dashes(LEFT);
    assert!(usual > 20, "{usual}");
    // The left edge can be seen. All four sides of the window have fewer than 1000 dashes.
    let large = dashes(area(100_000, -1_000_000_000, 1_000_000_000, 1_000_000_000));
    assert!((20..1000).contains(&large), "{large}");
}
