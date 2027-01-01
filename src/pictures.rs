//! Keeps the pictures in a drawing ready to be drawn again.
//!
//! The whole drawing is drawn again each time it scrolls, and decoding a picture takes much longer
//! than drawing it.

use crate::jpeg;
use crate::sprite::{Sprite, SpriteError};
use crate::transform::natural_size;
use kurbo::Vec2;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, PoisonError};
use thiserror::Error;
use tiny_skia::{ColorU8, Pixmap};

/// Memory for pictures that were drawn before.
const CACHE_BYTES: usize = 256 << 20;
/// Looking through more than this takes too long. Errors are kept too, and take no memory.
const CACHE_LENGTH: usize = 1024;

/// Why a picture cannot be drawn.
#[derive(Debug, Error)]
pub(crate) enum PictureError {
    #[error("{0}")]
    Sprite(#[from] SpriteError),
    #[error("{0}")]
    Jpeg(#[from] image::ImageError),
    #[error("The picture is too large")]
    TooLarge,
}

/// A decoded sprite, and its natural size in Draw units.
pub(crate) struct SpritePicture {
    pub pixels: Pixmap,
    pub size: Vec2,
}

type Cached<T> = Result<Arc<T>, Arc<PictureError>>;

/// The hash and length of a file.
type Key = (u64, usize);

/// Pictures by their files, with the last one used at the end.
struct Cache<T>(Mutex<Vec<(Key, Cached<T>)>>);

impl<T> Cache<T> {
    const fn new() -> Self {
        Self(Mutex::new(Vec::new()))
    }

    fn get(
        &self,
        file: &[u8],
        decode: impl FnOnce(&[u8]) -> Result<T, PictureError>,
        bytes: impl Fn(&T) -> usize,
    ) -> Cached<T> {
        let mut hasher = DefaultHasher::new();
        file.hash(&mut hasher);
        let key = (hasher.finish(), file.len());
        let lock = || self.0.lock().unwrap_or_else(PoisonError::into_inner);

        let mut cache = lock();
        if let Some(at) = cache.iter().position(|(known, _)| *known == key) {
            let entry = cache.remove(at);
            let picture = entry.1.clone();
            cache.push(entry);
            return picture;
        }
        // Other threads can draw in the meantime.
        drop(cache);
        let picture = decode(file).map(Arc::new).map_err(Arc::new);
        let mut cache = lock();
        cache.push((key, picture.clone()));
        let size = |picture: &Cached<T>| picture.as_ref().map_or(0, |picture| bytes(picture));
        let mut used: usize = cache.iter().map(|(_, old)| size(old)).sum();
        while (used > CACHE_BYTES || cache.len() > CACHE_LENGTH) && cache.len() > 1 {
            used -= size(&cache.remove(0).1);
        }
        picture
    }
}

pub(crate) fn jpeg(file: &[u8]) -> Cached<Pixmap> {
    static JPEGS: Cache<Pixmap> = Cache::new();
    JPEGS.get(file, jpeg::decode, |pixels| pixels.data().len())
}

/// Decodes the sprite at the start of `bytes`.
pub(crate) fn sprite(bytes: &[u8]) -> Cached<SpritePicture> {
    static SPRITES: Cache<SpritePicture> = Cache::new();
    SPRITES.get(bytes, decode_sprite, |picture| picture.pixels.data().len())
}

fn decode_sprite(bytes: &[u8]) -> Result<SpritePicture, PictureError> {
    let sprite = Sprite::parse(bytes)?;
    let (width, height) = (sprite.width as u32, sprite.height as u32);
    let mut pixels = Pixmap::new(width, height).ok_or(PictureError::TooLarge)?;
    let colours = sprite.to_rgba8();
    for (pixel, colour) in pixels.pixels_mut().iter_mut().zip(colours.chunks_exact(4)) {
        let [r, g, b, a] = [0, 1, 2, 3].map(|channel| colour[channel]);
        *pixel = ColorU8::from_rgba(r, g, b, a).premultiply();
    }
    let size = natural_size(&sprite);
    Ok(SpritePicture { pixels, size })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn a_picture_is_decoded_once_even_if_it_is_damaged() {
        let cache = Cache::new();
        let times = Cell::new(0);
        let get = |file: &[u8]| {
            let decode = |file: &[u8]| {
                times.set(times.get() + 1);
                if file.is_empty() {
                    return Err(PictureError::TooLarge);
                }
                Ok(file.to_vec())
            };
            cache.get(file, decode, Vec::len)
        };
        for _ in 0..3 {
            assert_eq!(*get(b"picture").unwrap(), b"picture");
            assert!(get(b"").is_err());
        }
        assert_eq!(times.get(), 2);
    }

    #[test]
    fn the_pictures_used_longest_ago_are_dropped() {
        let cache = Cache::new();
        let times = Cell::new(0);
        let get = |file: &[u8]| {
            let decode = |_: &[u8]| {
                times.set(times.get() + 1);
                Ok(())
            };
            cache.get(file, decode, |()| CACHE_BYTES / 2).unwrap();
        };
        for file in [b"a", b"b", b"a", b"c", b"a"] {
            get(file);
        }
        assert_eq!(times.get(), 3, "a was used again, so b was dropped");
        get(b"b");
        assert_eq!(times.get(), 4);
    }
}
