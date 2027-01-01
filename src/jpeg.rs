//! Decodes JPEGs to draw them.

use image::{ImageFormat, ImageReader};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::io::Cursor;
use std::sync::{Arc, Mutex, PoisonError};
use tiny_skia::Pixmap;

/// Memory for pictures that were drawn before.
const CACHE_BYTES: usize = 256 << 20;

/// The hash and length of a file.
type Key = (u64, usize);

/// Pictures by the hash and length of their files, with the last one used at the end.
///
/// The whole drawing is drawn again each time it scrolls, and decoding a photograph takes much
/// longer than drawing it.
static CACHE: Mutex<Vec<(Key, Arc<Pixmap>)>> = Mutex::new(Vec::new());

pub fn decode(file: &[u8]) -> Result<Arc<Pixmap>, String> {
    let mut hasher = DefaultHasher::new();
    file.hash(&mut hasher);
    let key = (hasher.finish(), file.len());
    let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(at) = cache.iter().position(|(known, _)| *known == key) {
        let entry = cache.remove(at);
        let picture = Arc::clone(&entry.1);
        cache.push(entry);
        return Ok(picture);
    }

    // The reader refuses pictures that would use up the memory.
    let reader = ImageReader::with_format(Cursor::new(file), ImageFormat::Jpeg);
    let image = reader.decode().map_err(|error| error.to_string())?;
    let rgb = image.into_rgb8();
    let mut picture = Pixmap::new(rgb.width(), rgb.height()).ok_or("The picture is too large")?;
    for (to, from) in picture.pixels_mut().iter_mut().zip(rgb.pixels()) {
        let [r, g, b] = from.0;
        *to = tiny_skia::ColorU8::from_rgba(r, g, b, u8::MAX).premultiply();
    }
    let picture = Arc::new(picture);
    cache.push((key, Arc::clone(&picture)));
    let mut used: usize = cache.iter().map(|(_, old)| old.data().len()).sum();
    while used > CACHE_BYTES && cache.len() > 1 {
        used -= cache.remove(0).1.data().len();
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
