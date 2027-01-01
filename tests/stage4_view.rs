//! Stage 4 Verification Tests:
//! - Zoom, paper and scrolling of a drawing, and what new drawings take from the last one
//! - Drawing the paper limits
//! - Menu keys and mouse gestures of the app
//!
//! The expected results were worked out from the code of `!Draw` 1.47, not from a session.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2};
use plingdraw::app::PlingDrawApp;
use plingdraw::drawfile::{DrawBBox, DrawDocument, DrawObject, OptionsObject};
use plingdraw::paper::{PaperSize, Printer};
use plingdraw::render::{ViewTransform, render_paper_limits};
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
fn stage4_zoom_lock_by_key_is_not_kept_for_new_drawings_like_draw() {
    let (mut defaults, printer) = (NewDrawing::default(), Printer::default());
    let mut view = View::new(&defaults, &printer);
    view.apply(ViewCommand::ToggleZoomLockByKey, &mut defaults, &printer);
    assert!(view.zoom().locked);
    assert!(!View::new(&defaults, &printer).zoom().locked);
}

#[test]
fn stage4_opening_a_drawing_keeps_only_its_zoom_for_new_ones_like_draw() {
    let (mut defaults, printer) = (NewDrawing::default(), Printer::default());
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
        &mut defaults,
        &printer,
    );
    assert_eq!(numbers(&view), (1, 2));
    assert!(view.zoom().locked && view.paper().is_shown());
    assert_eq!(view.paper().size(), Some(PaperSize::A3));

    let expected = NewDrawing {
        zoom: ZoomFactor::new(1, 2),
        ..NewDrawing::default()
    };
    assert_eq!(defaults, expected);
}

#[test]
fn stage4_paper_is_fitted_only_without_saved_settings() {
    let (mut defaults, printer) = (NewDrawing::default(), Printer::default());
    let bbox = area(0, 0, 700_000, 500_000);
    let view = View::open(&document(bbox, None), &mut defaults, &printer);
    assert_eq!(view.paper().size(), Some(PaperSize::A3));
    assert!(view.paper().is_landscape());
    assert_eq!(defaults, NewDrawing::default());

    let saved = document(bbox, Some(OptionsObject::default()));
    let view = View::open(&saved, &mut defaults, &printer);
    assert_eq!(view.paper().size(), Some(PaperSize::A4));
}

#[test]
fn stage4_the_window_stays_on_the_sheet() {
    let (mut defaults, printer) = (NewDrawing::default(), Printer::default());
    let mut view = View::new(&defaults, &printer);
    assert_eq!(view.sheet_size(), (1488, 2104));
    assert_eq!(scroll(&view), (0, 1488));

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
    render_paper_limits(&mut pixmap.as_mut(), pixels(outer), pixels(inner), view);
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

/// Runs the app without a window.
struct Driver {
    app: PlingDrawApp,
    ctx: egui::Context,
    time: f64,
}

impl Driver {
    fn new() -> Self {
        let mut driver = Self {
            app: PlingDrawApp::default(),
            ctx: egui::Context::default(),
            time: 0.0,
        };
        for _ in 0..2 {
            driver.frame(Modifiers::NONE, vec![]);
        }
        driver
    }

    fn frame(&mut self, modifiers: Modifiers, events: Vec<Event>) {
        self.time += 0.05;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(600.0, 500.0),
            )),
            time: Some(self.time),
            modifiers,
            events,
            ..Default::default()
        };
        let _ = self.ctx.run(input, |ctx| self.app.show(ctx));
    }

    fn key(&mut self, key: Key) {
        let event = Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::CTRL,
        };
        self.frame(Modifiers::CTRL, vec![event]);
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
fn stage4_keys_zoom_and_new_keeps_the_zoom() {
    let mut driver = Driver::new();
    driver.key(Key::W);
    driver.key(Key::W);
    assert_eq!(numbers(driver.app.view()), (3, 1));
    driver.key(Key::Q);
    assert_eq!(numbers(driver.app.view()), (2, 1));
    driver.key(Key::D);
    driver.key(Key::R);
    assert_eq!(numbers(driver.app.view()), (2, 1));
    driver.key(Key::L);
    assert!(driver.app.view().zoom().locked);

    driver.app.new_drawing();
    assert_eq!(numbers(driver.app.view()), (2, 1));
    assert!(!driver.app.view().zoom().locked);
}

#[test]
fn stage4_shift_and_adjust_zoom_to_a_box_and_out() {
    let mut driver = Driver::new();
    let (from, to) = (pos2(100.0, 100.0), pos2(300.0, 200.0));
    driver.drag(from, to, PointerButton::Secondary, Modifiers::SHIFT);
    // The canvas is 600 points wide and the box 200, and an exact fit does not count.
    let (multiplier, divider) = numbers(driver.app.view());
    assert!(
        multiplier > 2 * divider && multiplier <= 3 * divider,
        "{multiplier}:{divider}"
    );

    let before = driver.app.view().zoom().factor().value();
    driver.frame(Modifiers::NONE, vec![]);
    for _ in 0..2 {
        driver.click(to, PointerButton::Secondary, Modifiers::SHIFT);
    }
    assert!(driver.app.view().zoom().factor().value() < before);
}

#[test]
fn stage4_ctrl_moves_the_limits() {
    let mut driver = Driver::new();
    let start = driver.app.view().paper().outer_limits();
    let at = pos2(150.0, 250.0);
    driver.click(at, PointerButton::Primary, Modifiers::CTRL);
    let moved = driver.app.view().paper().outer_limits();
    assert_eq!(moved.x0, 300 * 256);
    assert_eq!(moved.x1 - moved.x0, start.x1 - start.x0);
    assert!(!driver.app.view().paper().has_printer_limits());

    let to = pos2(250.0, 350.0);
    for button in [PointerButton::Primary, PointerButton::Secondary] {
        driver.drag(at, to, button, Modifiers::CTRL);
        let limits = driver.app.view().paper().outer_limits();
        assert_eq!((limits.x0, limits.x1), (300 * 256, 500 * 256));
        assert_eq!(limits.y1 - limits.y0, 200 * 256);
    }
}

#[test]
fn stage4_a_plain_drag_scrolls() {
    let mut driver = Driver::new();
    let before = scroll(driver.app.view());
    let (from, to) = (pos2(300.0, 300.0), pos2(250.0, 340.0));
    driver.drag(from, to, PointerButton::Primary, Modifiers::NONE);
    let after = scroll(driver.app.view());
    assert_eq!((after.0 - before.0, after.1 - before.1), (100, 80));
}
