//! Stage 3 Verification Tests:
//! - Paper sizes and the paper limits
//!
//! The expected results were worked out from the code of `!Draw` 1.47, not from a session.

use plingdraw::drawfile::{DrawBBox, DrawDocument, DrawObject, OptionsObject};
use plingdraw::paper::{LimitCorner, Paper, PaperSize, Printer};

const fn area(x0: i32, y0: i32, x1: i32, y1: i32) -> DrawBBox {
    DrawBBox { x0, y0, x1, y1 }
}

/// A page with a different margin on each side.
const PRINTER: Printer = Printer {
    page: area(0, 0, 1000, 2000),
    printable: area(10, 20, 970, 1960),
};

fn a4() -> Paper {
    Paper::new(PaperSize::A4, false, false, &PRINTER)
}

#[test]
fn stage3_sheet_follows_the_size_and_orientation() {
    let mut paper = a4();
    assert_eq!(paper.sheet(), area(0, 0, 380_976, 538_809));
    paper.set_landscape(true, &PRINTER);
    assert_eq!(paper.sheet(), area(0, 0, 538_809, 380_976));
    paper.set_size(PaperSize::A0, &PRINTER);
    assert_eq!(paper.sheet(), area(0, 0, 2_155_236, 1_523_904));
    assert_eq!(paper.size(), Some(PaperSize::A0));
}

#[test]
fn stage3_paper_size_only_changes_the_limits_without_a_printer() {
    let mut paper = a4();
    paper.set_size(PaperSize::A3, &PRINTER);
    assert_eq!(paper.outer_limits(), PRINTER.page);
    // Without one, `!Draw` always has those of A4: see `docs/fixes.md`.
    let printer = Printer::default();
    for landscape in [false, true] {
        let mut paper = Paper::new(PaperSize::A3, landscape, true, &printer);
        assert_eq!(paper.outer_limits(), paper.sheet());
        assert_eq!(paper.inner_limits(&printer), paper.sheet());
        paper.set_size(PaperSize::A5, &printer);
        assert_eq!(paper.outer_limits(), paper.sheet());
    }
}

#[test]
fn stage3_landscape_paper_turns_the_margins() {
    let mut paper = a4();
    assert_eq!(paper.inner_limits(&PRINTER), PRINTER.printable);
    paper.set_landscape(true, &PRINTER);
    assert_eq!(paper.outer_limits(), area(0, 0, 2000, 1000));
    // The margins were left 10, bottom 20, right 30 and top 40.
    assert_eq!(paper.inner_limits(&PRINTER), area(40, 10, 1980, 970));
}

#[test]
fn stage3_margins_scale_with_the_outer_limits() {
    let mut paper = a4();
    paper.set_outer_limits(area(2100, 1000, 100, 0));
    assert_eq!(paper.outer_limits(), area(100, 0, 2100, 1000));
    assert_eq!(paper.inner_limits(&PRINTER), area(120, 10, 2040, 980));
}

#[test]
fn stage3_dragging_the_inner_limits_keeps_the_margins() {
    let mut paper = a4();
    paper.set_inner_limits(area(110, 220, 570, 1160), &PRINTER);
    assert_eq!(paper.outer_limits(), area(100, 200, 600, 1200));
}

#[test]
fn stage3_clicks_move_a_corner_of_the_limits() {
    let mut paper = a4();
    paper.move_limits(LimitCorner::BottomLeft, (-50, 70));
    assert_eq!(paper.outer_limits(), area(-50, 70, 950, 2070));
    paper.move_limits(LimitCorner::TopRight, (1000, 2000));
    assert_eq!(paper.outer_limits(), PRINTER.page);
    assert!(!paper.has_printer_limits());
}

#[test]
fn stage3_moved_limits_stay_until_reset() {
    let moved = area(5, 5, 105, 205);
    let mut paper = a4();
    paper.set_outer_limits(moved);
    paper.set_landscape(true, &PRINTER);
    paper.set_size(PaperSize::A5, &PRINTER);
    paper.printer_changed(&Printer::default());
    assert_eq!(paper.outer_limits(), moved);

    paper.toggle_printer_limits(&PRINTER);
    assert!(paper.has_printer_limits());
    assert_eq!(paper.outer_limits(), area(0, 0, 2000, 1000));
}

#[test]
fn stage3_choosing_reset_twice_stops_following_the_printer_like_draw() {
    let mut paper = a4();
    paper.toggle_printer_limits(&PRINTER);
    assert!(!paper.has_printer_limits());
    paper.printer_changed(&Printer::default());
    assert_eq!(paper.outer_limits(), PRINTER.page);
}

#[test]
fn stage3_limits_follow_the_printer() {
    let mut paper = a4();
    let other = Printer::default();
    paper.printer_changed(&other);
    assert_eq!(paper.outer_limits(), other.page);
}

#[test]
fn stage3_paper_is_chosen_to_fit_a_drawing() {
    let fit = |x1, y1| {
        let mut paper = Paper::new(PaperSize::A4, false, true, &PRINTER);
        paper.fit(x1, y1, &PRINTER);
        assert!(paper.is_shown() && paper.has_printer_limits());
        (paper.size().unwrap(), paper.is_landscape())
    };
    assert_eq!(fit(200_000, 300_000), (PaperSize::A5, false));
    assert_eq!(fit(300_000, 200_000), (PaperSize::A5, true));
    assert_eq!(fit(380_976, 538_809), (PaperSize::A4, false));
    assert_eq!(fit(380_977, 538_809), (PaperSize::A3, false));
    // A square is as close to either, and gets landscape.
    assert_eq!(fit(200_000, 200_000), (PaperSize::A5, true));
    // Nothing is large enough.
    assert_eq!(fit(2_000_000, 3_000_000), (PaperSize::A0, false));
}

#[test]
fn stage3_paper_settings_are_saved_as_they_were() {
    let bytes = include_bytes!("data/draw147_style_before.aff");
    let doc = DrawDocument::parse(bytes).unwrap();
    let real = doc.objects.iter().find_map(|object| match object {
        DrawObject::Options(options) => Some(options.clone()),
        _ => None,
    });
    let odd = OptionsObject {
        paper_size: 0x1234,
        paper_options: 0xffff_0011,
        ..Default::default()
    };
    for options in [real.unwrap(), odd] {
        let mut paper = a4();
        paper.load(&options, &PRINTER);
        let mut saved = options.clone();
        (saved.paper_size, saved.paper_options) = (0, 0);
        paper.store(&mut saved);
        assert_eq!(saved, options);
    }
}

#[test]
fn stage3_unknown_paper_size_is_a4_like_draw() {
    let mut paper = a4();
    let options = OptionsObject {
        paper_size: 0x700,
        ..Default::default()
    };
    paper.load(&options, &PRINTER);
    assert_eq!(paper.size(), None);
    assert_eq!(paper.sheet(), a4().sheet());
}
