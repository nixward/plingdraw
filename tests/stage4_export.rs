//! Stage 4 Verification Tests:
//! - Exporting a drawing

use plingdraw::drawfile::{DrawBBox, DrawColor, DrawObject};
use plingdraw::export::{ExportError, Format};
use plingdraw::fonts::DrawingFonts;
use plingdraw::style::PathLook;
use std::path::Path;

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
