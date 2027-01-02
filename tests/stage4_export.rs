//! Stage 4 Verification Tests:
//! - Exporting a drawing as a PNG, an SVG, a PDF or PostScript
//! - Other programs draw the last three in the same way as the port

use plingdraw::drawfile::{DrawBBox, DrawColor, DrawDocument, DrawObject};
use plingdraw::export::{ExportError, Format};
use plingdraw::fonts::DrawingFonts;
use plingdraw::render::{ViewTransform, render_document_to_pixmap};
use plingdraw::style::PathLook;
use resvg::{tiny_skia, usvg};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

const INCH: i32 = 46_080;
/// Left round the objects.
const MARGIN: i32 = 640;

const fn area(x0: i32, y0: i32, x1: i32, y1: i32) -> DrawBBox {
    DrawBBox { x0, y0, x1, y1 }
}

/// A rectangle with no outline.
fn rectangle(area: DrawBBox, fill: DrawColor) -> DrawObject {
    let look = PathLook {
        fill,
        outline: DrawColor::TRANSPARENT,
        ..PathLook::default()
    };
    let path = kurbo::Shape::to_path(&area.to_kurbo_rect(), 0.1);
    DrawObject::Path(look.path_object(path))
}

const RED: DrawColor = DrawColor::from_rgb(255, 0, 0);
const BLUE: DrawColor = DrawColor::from_rgb(0, 0, 255);

/// A red square of an inch, a long way from the origin, with a blue one on its top right corner.
fn squares() -> Vec<DrawObject> {
    let (x, y) = (-3 * INCH, 5 * INCH);
    let half = INCH / 2;
    vec![
        rectangle(area(x, y, x + INCH, y + INCH), RED),
        rectangle(area(x + half, y + half, x + INCH, y + INCH), BLUE),
    ]
}

struct Png {
    size: (u32, u32),
    dots_per_metre: u32,
    pixels: Vec<u8>,
}

impl Png {
    fn of(objects: &[DrawObject]) -> Self {
        let fonts = DrawingFonts::new(objects);
        let file = Format::Png.export(objects, &fonts).unwrap();
        let mut reader = png::Decoder::new(&file[..]).read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size()];
        reader.next_frame(&mut pixels).unwrap();
        let info = reader.info();
        assert_eq!(info.color_type, png::ColorType::Rgba);
        let dims = info.pixel_dims.unwrap();
        assert_eq!((dims.xppu, dims.unit), (dims.yppu, png::Unit::Meter));
        Self {
            size: info.size(),
            dots_per_metre: dims.xppu,
            pixels,
        }
    }

    fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * self.size.0 + x) * 4) as usize;
        self.pixels[at..at + 4].try_into().unwrap()
    }
}

#[test]
fn stage4_a_png_is_cropped_to_the_objects_and_has_their_real_size() {
    let png = Png::of(&squares());
    // 300 dpi, with a point on each side.
    let side = (f64::from(INCH + 2 * MARGIN) * 300.0 / f64::from(INCH)).ceil() as u32;
    assert_eq!(png.size, (side, side));
    assert_eq!(png.dots_per_metre, 11_811);
    assert_eq!(png.pixel(0, 0), [0; 4], "transparent");
    assert_eq!(png.pixel(side / 4, side / 4), [255, 0, 0, 255]);
    assert_eq!(png.pixel(side / 4, side * 3 / 4), [255, 0, 0, 255]);
    assert_eq!(png.pixel(side * 3 / 4, side / 4), [0, 0, 255, 255]);
}

#[test]
fn stage4_an_empty_drawing_is_not_exported() {
    for format in Format::ALL {
        let result = format.export(&[], &DrawingFonts::default());
        assert!(matches!(result, Err(ExportError::Empty)));
    }
}

#[test]
fn stage4_exported_files_are_named_after_the_drawing() {
    let name = |path: &str| Format::Png.file_name(Path::new(path));
    assert_eq!(name("/a/Sign,aff"), Path::new("/a/Sign.png"));
    assert_eq!(name("DrawFile.AFF"), Path::new("DrawFile.png"));
    assert_eq!(name("v1.2"), Path::new("v1.2.png"));
    assert_eq!(name("é"), Path::new("é.png"));
}

fn svg(objects: &[DrawObject]) -> String {
    let file = Format::Svg.export(objects, &DrawingFonts::new(objects));
    String::from_utf8(file.unwrap()).unwrap()
}

#[test]
fn stage4_an_svg_has_exact_coordinates_and_the_real_size() {
    let svg = svg(&squares());
    // An inch and a point on each side.
    assert!(svg.contains(r#"width="74pt" height="74pt" viewBox="0 0 47360 47360""#));
    assert!(svg.contains(r##"fill="#ff0000""##) && svg.contains(r##"fill="#0000ff""##));
    // The corners of the blue square, in some order.
    for corner in ["23680", "46720", "640"] {
        assert!(svg.contains(corner), "{svg}");
    }
    assert_eq!(svg.matches("<path").count(), 2);
}

/// Draw units in a pixel, as in `!Draw` at 1:1.
const PIXEL: f64 = 512.0;

/// Draws the SVG of a drawing.
fn drawn_svg(doc: &DrawDocument) -> tiny_skia::Pixmap {
    let tree = usvg::Tree::from_str(&svg(&doc.objects), &usvg::Options::default()).unwrap();
    // `usvg` has 96 pixels to an inch.
    let scale = (96.0 * PIXEL / f64::from(INCH)).recip() as f32;
    let size = tree.size();
    let (width, height) = (
        (size.width() * scale) as u32,
        (size.height() * scale) as u32,
    );
    let mut drawn = tiny_skia::Pixmap::new(width, height).unwrap();
    drawn.fill(tiny_skia::Color::WHITE);
    let transform = tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut drawn.as_mut());
    drawn
}

/// Compares a drawing with what another program made of it, and returns the average difference
/// between the colours, and how many pixels are very different. Both are for each pixel that is
/// not white.
fn compare(doc: &DrawDocument, drawn: &tiny_skia::Pixmap) -> (f64, f64) {
    let (width, height) = (drawn.width(), drawn.height());
    let mut boxes = doc.objects.iter().filter_map(|object| match object {
        DrawObject::Path(path) => Some(path.bbox),
        DrawObject::Text(text) => Some(text.bbox),
        DrawObject::Group(group) => Some(group.bbox),
        DrawObject::Raw {
            object_type: 5 | 9 | 12 | 13 | 16,
            bbox,
            ..
        } => *bbox,
        _ => None,
    });
    let first = boxes.next().unwrap().to_kurbo_rect();
    let bounds = boxes.fold(first, |all, bbox| all.union(bbox.to_kurbo_rect()));
    let (left, top) = (bounds.x0 - 640.0, bounds.y1 + 640.0);
    let scale = 1.0 / PIXEL;
    let view = ViewTransform {
        affine: kurbo::Affine::new([scale, 0.0, 0.0, -scale, -left * scale, top * scale]),
        scale: scale as f32,
    };
    let ours = render_document_to_pixmap(doc, width, height, [255; 4], view).unwrap();

    let (mut inked, mut total, mut different) = (0.0, 0.0, 0.0);
    for (a, b) in ours.data().chunks(4).zip(drawn.data().chunks(4)) {
        let difference = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        if a.iter().chain(b).any(|&channel| channel < 255) {
            inked += 1.0;
        }
        total += f64::from(difference);
        if difference > 128 {
            different += 1.0;
        }
    }
    assert!(inked > 100.0);
    (total / inked, different / inked)
}

fn assert_same_as_ours(name: &str, file: &[u8]) {
    let doc = DrawDocument::parse(file).unwrap();
    let assert_close = |format, limit, (average, different): (f64, f64)| {
        assert!(
            average < limit && different < 0.01,
            "{name} as {format}: {average} {different}"
        );
    };
    // The port makes lines at least a pixel wide on the screen, but not in a file.
    assert_close("SVG", 7.0, compare(&doc, &drawn_svg(&doc)));
    let fonts = DrawingFonts::new(&doc.objects);
    let pdf = Format::Pdf.export(&doc.objects, &fonts);
    if let Some(drawn) = poppler(&pdf.unwrap()) {
        // Poppler changes the width of thin lines a little.
        assert_close("PDF", 14.0, compare(&doc, &drawn));
    }
    let eps = Format::Eps.export(&doc.objects, &fonts);
    if let Some(drawn) = ghostscript(&eps.unwrap()) {
        // Ghostscript makes small letters darker.
        assert_close("EPS", 20.0, compare(&doc, &drawn));
    }
}

/// Draws a PDF, if this computer has a program for that.
fn poppler(file: &[u8]) -> Option<tiny_skia::Pixmap> {
    /// It can only place lines on whole pixels, so it draws this much larger first.
    const LARGER: u32 = 4;
    let mut command = Command::new("pdftoppm");
    let large = drawn_by(command.args(["-png", "-r", "360", "-"]), file)?;
    let (width, height) = (large.width() / LARGER, large.height() / LARGER);
    let mut drawn = tiny_skia::Pixmap::new(width, height).unwrap();
    for (index, pixel) in drawn.data_mut().iter_mut().enumerate() {
        let (at, channel) = (index as u32 / 4, index % 4);
        let (left, top) = (at % width * LARGER, at / width * LARGER);
        let rows = (top..top + LARGER).map(|y| (y * large.width() + left) as usize * 4);
        let values = rows.flat_map(|row| (0..LARGER as usize).map(move |x| row + x * 4 + channel));
        let total: u32 = values.map(|at| u32::from(large.data()[at])).sum();
        *pixel = (total / (LARGER * LARGER)) as u8;
    }
    Some(drawn)
}

/// Draws a PostScript file, if this computer has a program for that.
fn ghostscript(file: &[u8]) -> Option<tiny_skia::Pixmap> {
    let mut command = Command::new("gs");
    command.args(["-q", "-dSAFER", "-dBATCH", "-dNOPAUSE", "-dEPSCrop"]);
    // It makes shapes up to a pixel wider, so they are drawn larger first.
    command.args(["-sDEVICE=png16m", "-r720", "-dDownScaleFactor=8"]);
    drawn_by(command.args(["-sOutputFile=-", "-"]), file)
}

/// Gives a program a file, and gets a PNG from it.
fn drawn_by(command: &mut Command, file: &[u8]) -> Option<tiny_skia::Pixmap> {
    let command = command.stdin(Stdio::piped()).stdout(Stdio::piped());
    let Ok(mut program) = command.spawn() else {
        // Where tests are run automatically on Linux, it has to be there.
        let needed = cfg!(target_os = "linux") && std::env::var_os("CI").is_some();
        assert!(!needed, "no {command:?}");
        eprintln!("{command:?} is not on this computer");
        return None;
    };
    let mut input = program.stdin.take().unwrap();
    let output = std::thread::scope(|scope| {
        scope.spawn(move || input.write_all(file));
        program.wait_with_output().unwrap()
    });
    assert!(output.status.success());
    let errors = || String::from_utf8_lossy(&output.stdout).into_owned();
    Some(tiny_skia::Pixmap::decode_png(&output.stdout).unwrap_or_else(|_| panic!("{}", errors())))
}

macro_rules! same_as_ours {
    ($($test:ident: $file:literal)*) => {
        $(#[test]
        fn $test() {
            assert_same_as_ours($file, include_bytes!(concat!("data/", $file, ".aff")));
        })*
    };
}

// Separate tests, so that they run at the same time.
same_as_ours! {
    stage4_caps_and_dashes_are_drawn_the_same: "draw147_caps"
    stage4_styles_sprites_and_text_are_drawn_the_same: "draw147_style_3"
    stage4_groups_are_drawn_the_same: "draw147_blend_after"
    stage4_photographs_are_drawn_the_same: "draw147_insert_4"
    stage4_text_areas_are_drawn_the_same: "text_areas"
    stage4_missing_fonts_are_drawn_the_same: "draw147_to_path_missing_font"
    stage4_underlines_are_drawn_the_same: "draw147_underline_before"
}

#[test]
#[cfg_attr(not(has_risc_os), ignore = "needs files from RISC OS")]
fn stage4_map_is_drawn_the_same() {
    let hostfs = Path::new(env!("PLINGDRAW_HOSTFS"));
    for name in ["Sign,aff", "Map,aff"] {
        let file = hostfs.join("Documents/UserGuide/DrawTutor").join(name);
        let file = std::fs::read(file).unwrap();
        assert_same_as_ours(name, &file);
    }
}

#[test]
fn stage4_thin_lines_are_as_wide_in_a_png_as_on_the_screen() {
    let mut path = kurbo::BezPath::new();
    path.move_to((0.0, 0.0));
    path.line_to((f64::from(INCH), 0.0));
    let png = Png::of(&[DrawObject::Path(PathLook::default().path_object(path))]);
    let (width, height) = png.size;
    let covered: f64 = (0..height)
        .map(|y| f64::from(png.pixel(width / 2, y)[3]) / 255.0)
        .sum();
    // 300 dpi instead of 90.
    assert!((covered - 300.0 / 90.0).abs() < 0.1, "{covered}");
}
