//! Exporting a drawing for programs that cannot read DrawFiles. `!Draw` has only PostScript, which
//! it makes with the printer driver of RISC OS.

use crate::drawdefs::UNITS_PER_INCH;
use crate::drawfile::{DRAW_UNITS_PER_POINT, DrawBBox, DrawObject};
use crate::eps::{Eps, Inline};
use crate::fonts::DrawingFonts;
use crate::pdf::{Pdf, Separate};
use crate::render::{ViewTransform, draw_objects, render_for_export};
use crate::selection::selectable_bbox;
use crate::svg::Svg;
use kurbo::{Affine, Rect};
use std::io::Write;
use std::path::{Path, PathBuf};
use thiserror::Error;
use tiny_skia::Pixmap;

/// Pixels per inch of a PNG, unless the drawing is too large.
const PNG_DPI: f64 = 300.0;
/// The most pixels in a PNG, which take 256 MB while it is made.
const MAX_PIXELS: f64 = 64e6;
/// The same for one that is copied, which is made each time even if nobody wants it.
const MAX_COPIED_PIXELS: f64 = 2e6;
/// Space left round the objects, in Draw units. Thin lines and letters can go a little way out
/// of their boxes.
const MARGIN: f64 = DRAW_UNITS_PER_POINT;

#[derive(Debug, Error)]
pub enum ExportError {
    #[error("there is nothing in the drawing")]
    Empty,
    #[error("the picture is too large")]
    TooLarge,
    #[error("{0}")]
    Png(#[from] png::EncodingError),
}

/// A kind of file to export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Png,
    Svg,
    Pdf,
    /// Encapsulated PostScript, which `!Draw` can save too.
    Eps,
}

impl Format {
    pub const ALL: [Self; 4] = [Self::Png, Self::Svg, Self::Pdf, Self::Eps];

    pub fn name(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Svg => "SVG",
            Self::Pdf => "PDF",
            Self::Eps => "PostScript",
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Svg => "svg",
            Self::Pdf => "pdf",
            Self::Eps => "eps",
        }
    }

    /// The name to suggest for the exported file of a drawing.
    pub fn file_name(self, drawing: &Path) -> PathBuf {
        let name = drawing.file_name().unwrap_or_default().to_string_lossy();
        // RISC OS files have their type after a comma instead.
        let stem = [",aff", ".aff"].into_iter().find_map(|end| {
            let at = name.len().checked_sub(end.len())?;
            let (stem, found) = name.split_at_checked(at)?;
            found.eq_ignore_ascii_case(end).then_some(stem)
        });
        let extension = self.extension();
        drawing.with_file_name(format!("{}.{extension}", stem.unwrap_or(&name)))
    }

    /// The contents of the file.
    pub fn export(
        self,
        objects: &[DrawObject],
        fonts: &DrawingFonts,
    ) -> Result<Vec<u8>, ExportError> {
        match self {
            Self::Png => png(objects, fonts, MAX_PIXELS),
            Self::Svg => {
                let mut svg = Svg::new(bounds(objects)?);
                draw_objects(&mut svg, objects, fonts);
                Ok(svg.finish(DRAW_UNITS_PER_POINT).into_bytes())
            }
            Self::Pdf => Ok(pdf_of(objects, fonts, bounds(objects)?)),
            Self::Eps => {
                let bounds = bounds(objects)?;
                let mut eps = Eps::new(bounds.origin(), Inline);
                draw_objects(&mut eps, objects, fonts);
                Ok(eps.finish(bounds).into_bytes())
            }
        }
    }
}

impl Format {
    /// The same for the clipboard, where a picture has fewer pixels.
    pub(crate) fn copy(
        self,
        objects: &[DrawObject],
        fonts: &DrawingFonts,
    ) -> Result<Vec<u8>, ExportError> {
        match self {
            Self::Png => png(objects, fonts, MAX_COPIED_PIXELS),
            _ => self.export(objects, fonts),
        }
    }
}

/// A PDF of a page of the drawing, for printing. Objects outside it are not shown.
pub fn page_pdf(
    objects: &[DrawObject],
    fonts: &DrawingFonts,
    page: DrawBBox,
) -> Result<Vec<u8>, ExportError> {
    // Checks that there is something.
    bounds(objects)?;
    Ok(pdf_of(objects, fonts, page.to_kurbo_rect()))
}

fn pdf_of(objects: &[DrawObject], fonts: &DrawingFonts, area: Rect) -> Vec<u8> {
    let mut pdf = Pdf::new(area.origin(), Separate::default());
    draw_objects(&mut pdf, objects, fonts);
    pdf.finish(area)
}

/// The part of the drawing with objects in it.
fn bounds(objects: &[DrawObject]) -> Result<Rect, ExportError> {
    let boxes = objects.iter().filter_map(selectable_bbox);
    let all = boxes
        .map(|bbox| bbox.to_kurbo_rect())
        .reduce(|a, b| a.union(b));
    Ok(all.ok_or(ExportError::Empty)?.inflate(MARGIN, MARGIN))
}

/// Draws the objects on a transparent background.
fn png(
    objects: &[DrawObject],
    fonts: &DrawingFonts,
    max_pixels: f64,
) -> Result<Vec<u8>, ExportError> {
    let bounds = bounds(objects)?;
    let (width, height) = (bounds.width(), bounds.height());
    let scale = (PNG_DPI / f64::from(UNITS_PER_INCH)).min((max_pixels / (width * height)).sqrt());
    let pixels = |length: f64| (length * scale).ceil().max(1.0) as u32;
    let view = ViewTransform {
        affine: Affine::new([
            scale,
            0.0,
            0.0,
            -scale,
            -bounds.x0 * scale,
            bounds.y1 * scale,
        ]),
        scale: scale as f32,
    };
    let mut picture = Pixmap::new(pixels(width), pixels(height)).ok_or(ExportError::TooLarge)?;
    render_for_export(&mut picture.as_mut(), objects, fonts, view);

    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, picture.width(), picture.height());
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let per_metre = (scale * f64::from(UNITS_PER_INCH) / 0.0254).round() as u32;
    encoder.set_pixel_dims(Some(png::PixelDimensions {
        xppu: per_metre,
        yppu: per_metre,
        unit: png::Unit::Meter,
    }));
    let mut writer = encoder.write_header()?;
    let mut rows = writer.stream_writer()?;
    for row in picture.pixels().chunks(picture.width() as usize) {
        let row: Vec<u8> = row
            .iter()
            .flat_map(|pixel| {
                let pixel = pixel.demultiply();
                [pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()]
            })
            .collect();
        rows.write_all(&row).map_err(png::EncodingError::from)?;
    }
    rows.finish()?;
    writer.finish()?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::PathLook;
    use kurbo::Shape;

    #[test]
    fn a_png_of_a_very_large_drawing_has_fewer_dots_per_inch() {
        let (width, height) = (150.0, 100.0);
        let inch = f64::from(UNITS_PER_INCH);
        let area = Rect::new(0.0, 0.0, width * inch, height * inch);
        let path = PathLook::default().path_object(area.to_path(0.1));
        let objects = [DrawObject::Path(path)];
        let file = png(&objects, &DrawingFonts::default(), 60_000.0).unwrap();
        let reader = png::Decoder::new(&file[..]).read_info().unwrap();
        let info = reader.info();
        assert!((58_000..61_000).contains(&(info.width * info.height)));
        let inches = f64::from(info.width) / (f64::from(info.pixel_dims.unwrap().xppu) * 0.0254);
        assert!((inches - width).abs() < 1.0, "{inches}");
    }
}
