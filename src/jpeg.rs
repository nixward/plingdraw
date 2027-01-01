//! Decodes JPEGs to draw them.

use crate::pictures::PictureError;
use image::{ImageFormat, ImageReader};
use std::io::Cursor;
use tiny_skia::{ColorU8, Pixmap};

pub(crate) fn decode(file: &[u8]) -> Result<Pixmap, PictureError> {
    // The reader refuses pictures that would use up the memory.
    let rgb = ImageReader::with_format(Cursor::new(file), ImageFormat::Jpeg)
        .decode()?
        .into_rgb8();
    let mut picture = Pixmap::new(rgb.width(), rgb.height()).ok_or(PictureError::TooLarge)?;
    for (to, from) in picture.pixels_mut().iter_mut().zip(rgb.pixels()) {
        let [r, g, b] = from.0;
        *to = ColorU8::from_rgba(r, g, b, u8::MAX).premultiply();
    }
    Ok(picture)
}

/// How many numbers a file has for each pixel: 1 for greys, 3 for colours and 4 for inks.
pub(crate) fn components(file: &[u8]) -> Option<u8> {
    // Each segment has a marker of two bytes, then its length, which includes itself.
    let mut segments = file.get(2..)?;
    while let [0xff, marker, high, low, ..] = *segments {
        // The one that says the size. The others in this range are tables.
        if matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
            return segments.get(9).copied();
        }
        let length = usize::from(u16::from_be_bytes([high, low]));
        segments = segments.get(length + 2..)?;
    }
    None
}
