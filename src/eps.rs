//! Draws objects as Encapsulated PostScript.

use crate::drawfile::DRAW_UNITS_PER_POINT;
use crate::jpeg;
use crate::page::{Page, Pictures};
use crate::render::Picture;
use flate2::Compression;
use flate2::write::ZlibEncoder;
use kurbo::Rect;
use std::collections::HashSet;
use std::fmt::Write as _;
use std::io::Write as _;
use tiny_skia::Pixmap;

/// What the operators of a page mean. Those of a PDF keep the colours of shapes and lines apart.
const OPERATORS: &str = "\
/cm { 6 array astore concat } def
/q { gsave } def /Q { grestore } def
/m { moveto } def /l { lineto } def /c { curveto } def /h { closepath } def
/w { setlinewidth } def /J { setlinecap } def /j { setlinejoin } def
/M { setmiterlimit } def /d { setdash } def
/rg { 3 array astore /shape exch def } def /RG { 3 array astore /line exch def } def
/f { shape aload pop setrgbcolor fill } def /f* { shape aload pop setrgbcolor eofill } def
/S { line aload pop setrgbcolor stroke } def
/B { gsave f grestore S } def /B* { gsave f* grestore S } def
/W { clip } def /n { newpath } def
";
/// Digits in a line of data.
const LINE_LEN: usize = 76;

/// Writes pictures where they are drawn.
pub(crate) struct Inline;

pub(crate) type Eps = Page<Inline>;

impl Eps {
    /// The file, for the part of the drawing that the page was started for.
    pub(crate) fn finish(self, bounds: Rect) -> String {
        let [width, height] =
            [bounds.width(), bounds.height()].map(|length| length / DRAW_UNITS_PER_POINT);
        format!(
            "%!PS-Adobe-3.0 EPSF-3.0\n\
             %%BoundingBox: 0 0 {} {}\n\
             %%HiResBoundingBox: 0 0 {width} {height}\n\
             %%Creator: plingdraw\n\
             %%LanguageLevel: 3\n\
             %%Pages: 1\n\
             %%EndComments\n\
             %%Page: 1 1\n\
             save 40 dict begin\n\
             {OPERATORS}{}\
             end restore showpage\n\
             %%EOF\n",
            width.ceil(),
            height.ceil(),
            self.body
        )
    }
}

impl Pictures for Inline {
    fn draw(&mut self, body: &mut String, picture: &Picture<'_>) {
        let (pixels, file) = match picture {
            Picture::Sprite(pixels) => (pixels, None),
            Picture::Jpeg(pixels, file) => {
                let components = jpeg::components(file).filter(|n| matches!(n, 1 | 3));
                (pixels, components.map(|components| (components, file)))
            }
        };
        let (width, height) = (pixels.width(), pixels.height());
        // Writing to a string cannot fail.
        let _ = match file {
            Some((components, file)) => {
                let colours = if components == 1 { "Gray" } else { "RGB" };
                let range = "0 1 ".repeat(components.into());
                write_picture(
                    body,
                    &format!("/Device{colours} setcolorspace"),
                    &format!("/ImageType 1 /Decode [{range}]"),
                    "DCTDecode",
                    (width, height),
                    file,
                )
            }
            None => {
                let (colours, hole) = solid_colours(pixels);
                // Pixels with one colour that is not used anywhere else are not drawn.
                let kind = match hole {
                    Some([r, g, b]) => format!("/ImageType 4 /MaskColor [{r} {g} {b}]"),
                    None => "/ImageType 1".to_owned(),
                };
                write_picture(
                    body,
                    "/DeviceRGB setcolorspace",
                    &format!("{kind} /Decode [0 1 0 1 0 1]"),
                    "FlateDecode",
                    (width, height),
                    &compress(&colours),
                )
            }
        };
    }
}

fn write_picture(
    body: &mut String,
    colours: &str,
    kind: &str,
    filter: &str,
    (width, height): (u32, u32),
    data: &[u8],
) -> std::fmt::Result {
    // The braces are needed so that the data can follow. What is left of it is skipped.
    writeln!(
        body,
        "{{ /data currentfile /ASCIIHexDecode filter def {colours}\n\
         << {kind} /Width {width} /Height {height} /BitsPerComponent 8\n\
         /ImageMatrix [{width} 0 0 -{height} 0 {height}]\n\
         /DataSource data /{filter} filter >> image data flushfile }} exec"
    )?;
    for line in data.chunks(LINE_LEN / 2) {
        for byte in line {
            write!(body, "{byte:02x}")?;
        }
        body.push('\n');
    }
    body.push_str(">\n");
    Ok(())
}

pub(crate) fn compress(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    // Writing to memory cannot fail.
    let _ = encoder.write_all(bytes);
    encoder.finish().unwrap_or_default()
}

/// The colours of a picture as if on white paper, as PostScript has no partly transparent
/// pixels, and the colour given to those that are transparent, if there are any.
fn solid_colours(pixels: &Pixmap) -> (Vec<u8>, Option<[u8; 3]>) {
    // The colours are already multiplied by the alpha.
    let on_white = |pixel: &tiny_skia::PremultipliedColorU8| {
        let white = u8::MAX - pixel.alpha();
        [pixel.red(), pixel.green(), pixel.blue()].map(|value| value.saturating_add(white))
    };
    let pixels = pixels.pixels();
    let hole = if pixels.iter().any(|pixel| pixel.alpha() == 0) {
        let used = pixels.iter().filter(|pixel| pixel.alpha() > 0);
        let used: HashSet<_> = used.map(on_white).collect();
        (0..1 << 24)
            .map(|colour: u32| {
                let [_, r, g, b] = colour.to_be_bytes();
                [r, g, b]
            })
            .find(|colour| !used.contains(colour))
    } else {
        None
    };
    let colours = pixels.iter().flat_map(|pixel| match hole {
        Some(hole) if pixel.alpha() == 0 => hole,
        _ => on_white(pixel),
    });
    (colours.collect(), hole)
}
