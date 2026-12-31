//! Stage 3 Verification Tests:
//! - Constants, grid maths and shape construction recovered from the `!Draw` image

use kurbo::PathEl;
use plingdraw::drawdefs::*;
use plingdraw::drawfile::{DrawDocument, DrawObject};
use plingdraw::grid::{Grid, GridAxis, GridKind, GridScreen, GridSettings, GridUnit, ResolvedAxis};
use plingdraw::shapes::{ellipse, rectangle};
use std::path::Path;

const DRAW_TUTOR_DIR: &str =
    "/home/nick/RPCEmu/machines/New Machine/hostfs/Documents/UserGuide/DrawTutor";
const IMAGE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/artifacts/draw_unsqueezed_8000.bin"
);

fn axis(unit: GridUnit, spacing: f64, divisions: i32) -> GridAxis {
    GridAxis {
        unit,
        spacing,
        divisions,
    }
}

fn grid(kind: GridKind, spacing: f64, divisions: i32) -> Grid {
    let axis = ResolvedAxis { spacing, divisions };
    Grid {
        kind,
        x: axis,
        y: axis,
    }
}

/// Checks the tables against the RAM dump they came from, when it is present.
#[test]
fn stage3_constants_match_the_draw_image() {
    let Ok(image) = std::fs::read(IMAGE) else {
        return;
    };
    let word = |addr: usize| {
        i32::from_le_bytes(image[addr - 0x8000..addr - 0x8000 + 4].try_into().unwrap())
    };
    let words = |addr: usize, n: usize| (0..n).map(|i| word(addr + i * 4)).collect::<Vec<_>>();
    let double = |addr: usize| {
        f64::from_bits((word(addr) as u32 as u64) << 32 | word(addr + 4) as u32 as u64)
    };

    assert_eq!(words(0x3a918, 6), LINE_WIDTHS);
    assert_eq!(words(0x3a900, 5), FONT_SIZES);
    assert_eq!(words(0x3a970, 4), CAP_SIZES.map(i32::from));
    for (i, pattern) in DASH_PATTERNS.iter().enumerate() {
        let entry = 0x3a980 + i * 32;
        assert_eq!(words(entry, 2), [0, pattern.len() as i32]);
        assert_eq!(words(entry + 8, pattern.len()), *pattern);
    }
    for (i, &(width, height)) in PAPER_SIZES.iter().enumerate() {
        assert_eq!(
            (word(0x3a850 + i * 4), word(0x3a834 + i * 4)),
            (width, height)
        );
    }
    for (i, &(spacing, divisions)) in GRID_PRESETS_INCH.iter().enumerate() {
        assert_eq!(
            (double(0x3aaf8 + i * 8), word(0x3ab48 + i * 4)),
            (spacing, divisions)
        );
    }
    for (i, &(spacing, divisions)) in GRID_PRESETS_CM.iter().enumerate() {
        assert_eq!(
            (double(0x3ab20 + i * 8), word(0x3ab5c + i * 4)),
            (spacing, divisions)
        );
    }
    assert_eq!(double(0x121d0), f64::from(MAX_COORDINATE));
    assert_eq!(double(0x2a258), KAPPA);
}

#[test]
fn stage3_rectangular_snap_rounds_to_nearest_and_truncates_below_zero() {
    let g = GridSettings::default().resolve(1.0);
    assert_eq!(g.x.step(), 9072);
    assert_eq!(g.snap(4535, 4536), (0, 9072));
    assert_eq!(g.snap(9072 * 3 + 1, 9072 * 5 - 1), (9072 * 3, 9072 * 5));
    // Truncating division pulls negative coordinates toward zero.
    assert_eq!(g.snap(-9072, -13_607), (0, 0));
    assert_eq!(g.snap(-13_608, 0), (-9072, 0));
}

#[test]
fn stage3_isometric_snap_lands_on_the_offset_lattice() {
    let g = grid(GridKind::Isometric, 1000.0, 1);
    assert_eq!(g.snap(10, 10), (0, 0));
    assert_eq!(g.snap(860, 510), (866, 500));
    assert_eq!(g.snap(1730, 990), (1732, 1000));
    for (x, y) in [(123, 456), (900, 40), (2500, 1300), (433, 250)] {
        let (sx, sy) = g.snap(x, y);
        assert_eq!((sx % 866, sy % 500), (0, 0));
        assert_eq!((sx / 866 + sy / 500) % 2, 0, "({sx}, {sy}) is off-lattice");
    }
}

#[test]
fn stage3_zero_step_grids_leave_points_alone() {
    for kind in [GridKind::Rectangular, GridKind::Isometric] {
        assert_eq!(grid(kind, 0.5, 1).snap(123, -45), (123, -45));
    }
}

#[test]
fn stage3_nudge_depends_on_grid_lock() {
    let rect = grid(GridKind::Rectangular, 1000.0, 2);
    assert_eq!(rect.nudge(false), (9072, -9072));
    assert_eq!(rect.nudge(true), (500, -500));
    let iso = grid(GridKind::Isometric, 1000.0, 1);
    assert_eq!(iso.nudge(false), (7856, -4536));
    assert_eq!(iso.nudge(true), (866, -500));
}

#[test]
fn stage3_auto_adjust_changes_density_with_zoom() {
    let settings = |unit, spacing, divisions, auto_adjust| GridSettings {
        x: axis(unit, spacing, divisions),
        y: axis(unit, spacing, divisions),
        auto_adjust,
        ..GridSettings::default()
    };
    let resolved = |s: GridSettings, zoom| {
        let x = s.resolve(zoom).x;
        (x.spacing, x.divisions)
    };

    let inch = settings(GridUnit::Inch, 1.0, 4, true);
    assert_eq!(resolved(inch, 1.0), (46_080.0, 4));
    assert_eq!(resolved(inch, 8.0), (46_080.0, 16));
    assert_eq!(resolved(inch, 0.125), (46_080.0, 1));
    // 10 -> 5 -> 1: halve while even, then divide by five.
    let cm = settings(GridUnit::Centimetre, 1.0, 10, true);
    assert_eq!(resolved(cm, 0.125), (18_144.0, 1));
    // No subdivisions to drop, so the major spacing doubles.
    let coarse = settings(GridUnit::Inch, 1.0, 1, true);
    assert_eq!(resolved(coarse, 0.125), (184_320.0, 1));

    let fixed = settings(GridUnit::Inch, 1.0, 4, false);
    assert_eq!(resolved(fixed, 8.0), (46_080.0, 4));
    // Degenerate spacing must not hang.
    let zero = settings(GridUnit::Inch, 0.0, 4, true);
    assert_eq!(resolved(zero, 8.0), (0.0, 4));
}

#[test]
fn stage3_rectangle_goes_across_first_whichever_way_it_is_dragged() {
    let p = |x: i32, y: i32| kurbo::Point::new(x.into(), y.into());
    for (x, y) in [
        (900, 500),
        (900, -500),
        (-900, 500),
        (-900, -500),
        (100, 200),
    ] {
        let expected = [
            PathEl::MoveTo(p(100, 200)),
            PathEl::LineTo(p(x, 200)),
            PathEl::LineTo(p(x, y)),
            PathEl::LineTo(p(100, y)),
            PathEl::LineTo(p(100, 200)),
            PathEl::ClosePath,
        ];
        assert_eq!(rectangle((100, 200), (x, y)).elements(), expected);
    }
}

/// Coordinates of the circle in Acorn's `Sign,aff`: centre (12 cm, 14 cm),
/// dragged 4 cm right and 4 cm down.
#[test]
fn stage3_ellipse_reproduces_the_sign_circle_exactly() {
    let cm = UNITS_PER_CM;
    let path = ellipse((12 * cm, 14 * cm), (16 * cm, 10 * cm));
    let p = |x: i32, y: i32| kurbo::Point::new(x.into(), y.into());
    let expected = [
        PathEl::MoveTo(p(269_046, 202_697)),
        PathEl::CurveTo(
            p(240_704, 174_354),
            p(194_751, 174_354),
            p(166_409, 202_697),
        ),
        PathEl::CurveTo(
            p(138_066, 231_039),
            p(138_066, 276_992),
            p(166_409, 305_334),
        ),
        PathEl::CurveTo(
            p(194_751, 333_677),
            p(240_704, 333_677),
            p(269_046, 305_334),
        ),
        PathEl::CurveTo(
            p(297_389, 276_992),
            p(297_389, 231_039),
            p(269_046, 202_697),
        ),
        PathEl::ClosePath,
    ];
    assert_eq!(path.elements(), expected);

    let Ok(bytes) = std::fs::read(Path::new(DRAW_TUTOR_DIR).join("Sign,aff")) else {
        return;
    };
    let sign = DrawDocument::parse(&bytes).expect("parse Sign,aff");
    assert!(
        sign.objects
            .iter()
            .any(|o| matches!(o, DrawObject::Path(obj) if obj.path == path)),
        "generated circle should equal the one stored in Sign,aff"
    );
}

/// 1920 by 1080 with two OS units to a pixel, as in the RPCEmu sessions.
const SCREEN: GridScreen = GridScreen {
    pixel_height: 512,
    height: 1080 * 512,
};

/// The first four were typed into `!Draw`, and read from the options it saved.
#[test]
fn stage3_typed_grid_spacing_is_limited_by_the_screen() {
    for (spacing, divisions, expected) in [
        (100.0, 4, (12.0, 4)),      // The height of the screen
        (0.0, 4, (1.0 / 720.0, 1)), // A pixel at 8:1
        (1.0, 50, (1.0, 50)),
        (0.02, 50, (0.02, 14)),
        (1.0, 0, (1.0, 1)),
        (1.0, -1, (1.0, 720)),
    ] {
        let axis = GridAxis::typed(GridUnit::Inch, spacing, divisions, SCREEN);
        assert_eq!((axis.spacing, axis.divisions), expected);
    }
}

#[test]
fn stage3_grid_presets_are_chosen_by_menu_position() {
    let tenths = GridAxis::preset(GridUnit::Inch, 3).unwrap();
    assert_eq!((tenths.spacing, tenths.divisions), (1.0, 10));
    let millimetres = GridAxis::preset(GridUnit::Centimetre, 1).unwrap();
    assert_eq!((millimetres.spacing, millimetres.divisions), (1.0, 10));
    assert_eq!(GridAxis::preset(GridUnit::Centimetre, 2), None);
}
