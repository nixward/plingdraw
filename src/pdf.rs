//! Draws objects as a PDF with one page.

use crate::drawfile::DRAW_UNITS_PER_POINT;
use crate::eps::compress;
use crate::jpeg;
use crate::page::{Page, Pictures};
use crate::render::Picture;
use kurbo::Rect;
use pdf_writer::{Filter, Finish, Name, Ref, TextStr};
use std::fmt::Write;

/// A picture to be put in the file.
struct Stored {
    width: u32,
    height: u32,
    /// 1 for greys, 3 for colours.
    components: u8,
    filter: Filter,
    data: Vec<u8>,
    /// The alpha of each pixel, if any are transparent.
    alpha: Option<Vec<u8>>,
}

/// Pictures are kept apart from the page, which refers to them.
#[derive(Default)]
pub(crate) struct Separate(Vec<Stored>);

pub(crate) type Pdf = Page<Separate>;

impl Pictures for Separate {
    fn draw(&mut self, body: &mut String, picture: &Picture<'_>) {
        // Writing to a string cannot fail.
        let _ = writeln!(body, "/P{} Do", self.0.len());
        let (pixels, file) = match picture {
            Picture::Sprite(pixels) => (pixels, None),
            Picture::Jpeg(pixels, file) => {
                // The inks of other files can be the wrong way round, so those become pixels.
                let components = jpeg::components(file).filter(|n| matches!(n, 1 | 3));
                (pixels, components.map(|components| (components, file)))
            }
        };
        let (width, height) = (pixels.width(), pixels.height());
        self.0.push(match file {
            Some((components, file)) => Stored {
                width,
                height,
                components,
                filter: Filter::DctDecode,
                data: file.to_vec(),
                alpha: None,
            },
            None => {
                let pixels = pixels.pixels();
                let colours = pixels.iter().flat_map(|pixel| {
                    let pixel = pixel.demultiply();
                    [pixel.red(), pixel.green(), pixel.blue()]
                });
                let is_solid = pixels
                    .iter()
                    .all(tiny_skia::PremultipliedColorU8::is_opaque);
                let alpha = || pixels.iter().map(|pixel| pixel.alpha()).collect::<Vec<_>>();
                Stored {
                    width,
                    height,
                    components: 3,
                    filter: Filter::FlateDecode,
                    data: compress(&colours.collect::<Vec<_>>()),
                    alpha: (!is_solid).then(|| compress(&alpha())),
                }
            }
        });
    }
}

impl Pdf {
    /// The file, for the part of the drawing that the page was started for.
    pub(crate) fn finish(self, bounds: Rect) -> Vec<u8> {
        let mut next = 0;
        let mut new_ref = || {
            next += 1;
            Ref::new(next)
        };
        let [catalog, pages, page, content, info] = std::array::from_fn(|_| new_ref());
        let pictures: Vec<_> = self
            .pictures
            .0
            .iter()
            .map(|_| (new_ref(), new_ref()))
            .collect();

        let mut pdf = pdf_writer::Pdf::new();
        pdf.catalog(catalog).pages(pages);
        pdf.pages(pages).kids([page]).count(1);
        pdf.document_info(info).creator(TextStr("plingdraw"));

        let mut sheet = pdf.page(page);
        let [width, height] =
            [bounds.width(), bounds.height()].map(|length| (length / DRAW_UNITS_PER_POINT) as f32);
        sheet.media_box(pdf_writer::Rect::new(0.0, 0.0, width, height));
        sheet.parent(pages).contents(content);
        let mut resources = sheet.resources();
        let mut names = resources.x_objects();
        for (index, (picture, _)) in pictures.iter().enumerate() {
            names.pair(Name(format!("P{index}").as_bytes()), *picture);
        }
        names.finish();
        resources.finish();
        sheet.finish();

        for (stored, (picture, mask)) in self.pictures.0.iter().zip(pictures) {
            let (width, height) = (stored.width as i32, stored.height as i32);
            let mut image = pdf.image_xobject(picture, &stored.data);
            image.filter(stored.filter);
            image.width(width).height(height);
            image.bits_per_component(8);
            if stored.components == 1 {
                image.color_space().device_gray();
            } else {
                image.color_space().device_rgb();
            }
            if stored.alpha.is_some() {
                image.s_mask(mask);
            }
            image.finish();
            if let Some(alpha) = &stored.alpha {
                let mut image = pdf.image_xobject(mask, alpha);
                image.filter(Filter::FlateDecode);
                image.width(width).height(height);
                image.bits_per_component(8).color_space().device_gray();
            }
        }
        let body = compress(self.body.as_bytes());
        pdf.stream(content, &body).filter(Filter::FlateDecode);
        pdf.finish()
    }
}
