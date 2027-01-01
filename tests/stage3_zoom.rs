//! Stage 3 Verification Tests:
//! - Zoom steps, the zoom lock, zooming to a box and scrolling
//!
//! The expected results were worked out from the code of `!Draw` 1.47, not from a session.

use plingdraw::drawfile::{DrawBBox, OptionsObject};
use plingdraw::zoom::{Viewport, Zoom, ZoomFactor};

const WINDOW: Viewport = Viewport {
    width: 1000,
    height: 800,
    scroll_x: 0,
    scroll_y: 0,
};

fn zoom(multiplier: i32, divider: i32, locked: bool) -> Zoom {
    let mut zoom = Zoom::default();
    zoom.set(ZoomFactor::new(multiplier, divider));
    zoom.locked = locked;
    zoom
}

fn numbers(zoom: &Zoom) -> (i32, i32) {
    (zoom.factor().multiplier(), zoom.factor().divider())
}

fn os_box(x0: i32, y0: i32, x1: i32, y1: i32) -> DrawBBox {
    DrawBBox {
        x0: x0 * 256,
        y0: y0 * 256,
        x1: x1 * 256,
        y1: y1 * 256,
    }
}

#[test]
fn stage3_zoom_steps_through_every_factor() {
    let mut view = zoom(1, 8, false);
    let mut seen = vec![numbers(&view)];
    for _ in 0..20 {
        view.zoom_in();
        seen.push(numbers(&view));
    }
    seen.dedup();
    let out = (1..=8).rev().map(|d| (1, d));
    let expected: Vec<_> = out.chain((2..=8).map(|m| (m, 1))).collect();
    assert_eq!(seen, expected);

    for _ in 0..20 {
        view.zoom_out();
    }
    assert_eq!(numbers(&view), (1, 8));
}

/// In `!Draw`, 2:3 zooms in to 3:3 and out to 1:3, and 8:3 and 8:8 do not zoom in at all.
#[test]
fn stage3_zoom_steps_from_a_fraction_go_to_the_next_whole_step() {
    let steps = |multiplier, divider| {
        let (mut closer, mut further) = (
            zoom(multiplier, divider, false),
            zoom(multiplier, divider, false),
        );
        closer.zoom_in();
        further.zoom_out();
        (numbers(&closer), numbers(&further))
    };
    assert_eq!(steps(2, 3), ((1, 1), (1, 2)));
    assert_eq!(steps(3, 8), ((1, 2), (1, 3)));
    assert_eq!(steps(8, 3), ((3, 1), (2, 1)));
    assert_eq!(steps(8, 8), ((2, 1), (1, 2)));

    // Every step makes a difference, except at the limits.
    for multiplier in 1..=8 {
        for divider in 1..=8 {
            let value = |(m, d): (i32, i32)| f64::from(m) / f64::from(d);
            let (closer, further) = steps(multiplier, divider);
            let now = value((multiplier, divider));
            assert!(value(closer) > now || now == 8.0, "{multiplier}:{divider}");
            assert!(
                value(further) < now || now == 0.125,
                "{multiplier}:{divider}"
            );
        }
    }
}

#[test]
fn stage3_zoom_lock_uses_powers_of_two() {
    let step = |start: (i32, i32), inwards: bool| {
        let mut view = zoom(start.0, start.1, true);
        if inwards {
            view.zoom_in();
        } else {
            view.zoom_out();
        }
        numbers(&view)
    };
    // The factor is first moved towards 1:1, then doubled or halved.
    assert_eq!(step((1, 1), true), (2, 1));
    assert_eq!(step((1, 1), false), (1, 2));
    assert_eq!(step((7, 1), true), (8, 1));
    assert_eq!(step((7, 1), false), (2, 1));
    assert_eq!(step((1, 7), true), (1, 2));
    assert_eq!(step((1, 7), false), (1, 8));
    assert_eq!(step((2, 3), true), (2, 1));
    assert_eq!(step((8, 1), true), (8, 1));
    assert_eq!(step((1, 8), false), (1, 8));
}

#[test]
fn stage3_zoom_dialog_limits_numbers_and_ignores_the_lock_like_draw() {
    assert_eq!(ZoomFactor::new(0, 999), ZoomFactor::new(1, 8));
    assert_eq!(numbers(&zoom(1, 1, true)), (1, 1));
    let mut view = zoom(1, 1, true);
    view.set(ZoomFactor::new(3, 5));
    assert_eq!(numbers(&view), (3, 5));
}

#[test]
fn stage3_previous_zoom_swaps_back_and_forth() {
    let mut view = zoom(3, 1, false);
    view.set(ZoomFactor::new(1, 2));
    // Choosing the same factor again does not forget the previous one.
    view.set(ZoomFactor::new(1, 2));
    view.toggle_previous();
    assert_eq!(numbers(&view), (3, 1));
    view.toggle_previous();
    assert_eq!(numbers(&view), (1, 2));
    view.reset();
    view.toggle_previous();
    assert_eq!(numbers(&view), (1, 2));
}

#[test]
fn stage3_zooming_keeps_the_middle_of_the_window() {
    let window = Viewport {
        scroll_x: 100,
        scroll_y: 1200,
        ..WINDOW
    };
    let closer = window.rezoomed(ZoomFactor::ONE, ZoomFactor::new(2, 1));
    // The middle was at (600, 800), and is now at twice that.
    assert_eq!((closer.scroll_x, closer.scroll_y), (700, 2000));
    assert_eq!(
        closer.rezoomed(ZoomFactor::new(2, 1), ZoomFactor::ONE),
        window
    );
}

#[test]
fn stage3_zoom_to_box_fills_the_window() {
    let mut view = Zoom::default();
    // Width allows 2.5 and height 2.67.
    let window = view.zoom_to_box(os_box(500, 600, 100, 300), WINDOW);
    assert_eq!(numbers(&view), (7, 3));
    // The middle, (300, 450), is at (700, 1050) after zooming.
    assert_eq!((window.scroll_x, window.scroll_y), (200, 1450));
}

#[test]
fn stage3_zoom_to_box_never_fits_exactly_like_draw() {
    let mut view = Zoom::default();
    view.zoom_to_box(os_box(0, 0, 500, 400), WINDOW);
    assert_eq!(numbers(&view), (7, 4));
}

#[test]
fn stage3_zoom_to_box_with_the_lock_still_shows_the_whole_box() {
    // The widths fit at 1:3, 3:4, 1:7, 1:4 and 3:1.
    for (width, expected) in [
        (2900, (1, 4)),
        (1300, (1, 2)),
        (6900, (1, 8)),
        (3900, (1, 4)),
        (330, (2, 1)),
    ] {
        let mut view = zoom(1, 1, true);
        view.zoom_to_box(os_box(0, 0, width, 100), WINDOW);
        assert_eq!(numbers(&view), expected, "{width}");
    }
}

#[test]
fn stage3_zoom_to_box_keeps_the_zoom_if_the_box_is_flat_or_huge() {
    let mut view = zoom(2, 1, false);
    assert_eq!(view.zoom_to_box(os_box(5, 0, 5, 100), WINDOW), WINDOW);
    assert_eq!(numbers(&view), (2, 1));
    let window = view.zoom_to_box(os_box(0, 0, 9000, 100), WINDOW);
    assert_eq!(numbers(&view), (2, 1));
    // It still moves to the middle of the box.
    assert_eq!((window.scroll_x, window.scroll_y), (8500, 500));
}

#[test]
fn stage3_zoom_is_loaded_and_saved() {
    let mut options = OptionsObject {
        zoom_multiplier: 3,
        zoom_divider: 2,
        zoom_locked: 1,
        ..Default::default()
    };
    let mut view = Zoom::default();
    view.load(&options);
    assert_eq!((numbers(&view), view.locked), ((3, 2), true));
    let saved = options.clone();
    options = OptionsObject::default();
    view.store(&mut options);
    assert_eq!(options, saved);
}

#[test]
fn stage3_zoom_in_a_damaged_file_is_brought_into_range() {
    let mut view = Zoom::default();
    view.load(&OptionsObject {
        zoom_multiplier: u32::MAX,
        zoom_divider: 0,
        ..Default::default()
    });
    assert_eq!(numbers(&view), (8, 1));
}
