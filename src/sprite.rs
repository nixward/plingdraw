//! Acorn sprite files (filetype `0xFF9`) and the single sprites held in DrawFile objects.

use crate::drawfile::{decode_latin1, read_u32, write_u32};
use thiserror::Error;

/// A sprite file is a sprite area without its first word, so stored offsets are 4 too large.
const AREA_OFFSET_BIAS: usize = 4;
const AREA_HEADER_LEN: usize = 12;
const SPRITE_HEADER_LEN: usize = 44;
const PALETTE_ENTRY_LEN: usize = 8;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SpriteError {
    #[error("sprite data truncated: needed {needed} bytes, got {available}")]
    Truncated { needed: usize, available: usize },
    #[error("sprite offset {0} is out of range")]
    InvalidOffset(usize),
    #[error("invalid sprite row bounds: bits {first_bit} to {last_bit} at {bits_per_pixel} bpp")]
    InvalidRowBounds {
        first_bit: usize,
        last_bit: usize,
        bits_per_pixel: usize,
    },
    #[error("unsupported sprite mode word {0:#x}")]
    UnsupportedMode(u32),
}

/// How a sprite's transparency mask is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaskFormat {
    /// Laid out exactly like the image; any non-zero pixel is opaque. Used with mode numbers.
    LikeImage,
    /// One bit per pixel, set when opaque.
    Binary,
    /// Eight bits of alpha per pixel.
    Alpha,
}

/// Pixel format described by a sprite's mode word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpriteMode {
    pub bits_per_pixel: usize,
    /// Horizontal and vertical resolution. 45 dpi rows are twice as tall as 90 dpi ones.
    pub dpi: (u32, u32),
    pub mask: MaskFormat,
}

impl SpriteMode {
    /// Decodes a screen mode number (below 256) or a RISC OS 3.5 sprite mode word.
    pub fn from_word(word: u32) -> Result<Self, SpriteError> {
        let unsupported = SpriteError::UnsupportedMode(word);
        if word < 256 {
            let (bits_per_pixel, x_eig, y_eig) = numbered_mode(word).ok_or(unsupported)?;
            return Ok(Self {
                bits_per_pixel,
                dpi: (180 >> x_eig, 180 >> y_eig),
                mask: MaskFormat::LikeImage,
            });
        }
        // With bit 0 clear this would be a pointer, which means nothing in a file.
        if word & 1 == 0 {
            return Err(unsupported);
        }
        let bits_per_pixel = match (word >> 27) & 0xF {
            kind @ 1..=6 => 1 << (kind - 1),
            _ => return Err(unsupported),
        };
        Ok(Self {
            bits_per_pixel,
            dpi: ((word >> 1) & 0x1FFF, (word >> 14) & 0x1FFF),
            mask: if word >> 31 == 1 {
                MaskFormat::Alpha
            } else {
                MaskFormat::Binary
            },
        })
    }
}

/// Bits per pixel and x/y eigen factors of the built-in graphics modes.
///
/// Modes 3, 6 and 7 are text only.
fn numbered_mode(mode: u32) -> Option<(usize, u32, u32)> {
    Some(match mode {
        0 | 33 | 37 | 41 | 44 => (1, 1, 2),
        4 | 50 => (1, 2, 2),
        18 | 23 | 25 | 29 => (1, 1, 1),
        1 | 51 => (2, 2, 2),
        5 => (2, 3, 2),
        8 | 11 | 34 | 38 | 42 | 45 => (2, 1, 2),
        19 | 26 | 30 => (2, 1, 1),
        2 => (4, 3, 2),
        9 | 52 => (4, 2, 2),
        12 | 14 | 16 | 17 | 35 | 39 | 43 | 46 => (4, 1, 2),
        20 | 27 | 31 => (4, 1, 1),
        22 => (4, 0, 1),
        48 => (4, 2, 1),
        10 => (8, 3, 2),
        13 | 53 => (8, 2, 2),
        15 | 24 | 36 | 40 => (8, 1, 2),
        21 | 28 | 32 => (8, 1, 1),
        47 | 49 => (8, 2, 1),
        _ => return None,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sprite {
    pub name: String,
    pub width: usize,
    pub height: usize,
    pub mode: SpriteMode,
    /// RGB entries stored with the sprite; empty when it has no palette.
    pub palette: Vec<[u8; 3]>,
    /// Unused bits before the first pixel of each row.
    first_bit: usize,
    /// Rows run top to bottom, each a whole number of words.
    image: Vec<u8>,
    mask: Option<Vec<u8>>,
}

impl Sprite {
    /// Parses the sprite at the start of `bytes`; anything after it is ignored.
    ///
    /// The payload of a DrawFile sprite object has this layout after its bounding box.
    pub fn parse(bytes: &[u8]) -> Result<Self, SpriteError> {
        Self::parse_record(sprite_record(bytes)?)
    }

    fn parse_record(record: &[u8]) -> Result<Self, SpriteError> {
        let word = |offset| read_u32(record, offset) as usize;
        let mode = SpriteMode::from_word(read_u32(record, 40))?;

        let name = &record[4..16];
        let name = name.split(|&b| b == 0).next().unwrap_or(name);
        let stride = word(16).saturating_add(1).saturating_mul(4);
        let height = word(20).saturating_add(1);
        let (first_bit, last_bit) = (word(24), word(28));
        let (image_offset, mask_offset) = (word(32), word(36));

        let bpp = mode.bits_per_pixel;
        let row_end = stride
            .saturating_mul(8)
            .saturating_sub(31usize.saturating_sub(last_bit));
        if first_bit > 31
            || last_bit > 31
            || first_bit >= row_end
            || !first_bit.is_multiple_of(bpp)
            || !row_end.is_multiple_of(bpp)
        {
            return Err(SpriteError::InvalidRowBounds {
                first_bit,
                last_bit,
                bits_per_pixel: bpp,
            });
        }
        let width = (row_end - first_bit) / bpp;

        let image = block(record, image_offset, stride.saturating_mul(height))?;
        let mask = if mask_offset == image_offset {
            None
        } else {
            let mask_stride = match mode.mask {
                MaskFormat::LikeImage => stride,
                MaskFormat::Binary => row_stride(width),
                MaskFormat::Alpha => row_stride(width.saturating_mul(8)),
            };
            Some(block(
                record,
                mask_offset,
                mask_stride.saturating_mul(height),
            )?)
        };

        // Entries are pairs of `0xBBGGRRxx` words for flashing colours; use the first.
        let palette = record[SPRITE_HEADER_LEN..image_offset.min(mask_offset)]
            .chunks_exact(PALETTE_ENTRY_LEN)
            .map(|entry| [entry[1], entry[2], entry[3]])
            .collect();

        Ok(Self {
            name: decode_latin1(name),
            width,
            height,
            mode,
            palette,
            first_bit,
            image: image.to_vec(),
            mask: mask.map(<[u8]>::to_vec),
        })
    }

    /// Decodes to unpremultiplied RGBA, `width * height * 4` bytes from the top row down.
    ///
    /// Pixels are not stretched to square; see [`SpriteMode::dpi`].
    pub fn to_rgba8(&self) -> Vec<u8> {
        let bpp = self.mode.bits_per_pixel;
        let colours = if bpp <= 8 {
            colour_table(bpp, &self.palette)
        } else {
            Vec::new()
        };
        let stride = self.image.len() / self.height;
        let mut out = Vec::with_capacity(self.width * self.height * 4);
        for (y, row) in self.image.chunks_exact(stride).enumerate() {
            for x in 0..self.width {
                let pixel = read_pixel(row, self.first_bit + x * bpp, bpp);
                let [r, g, b] = match bpp {
                    16 => [0, 5, 10].map(|shift| {
                        let channel = (pixel >> shift & 0x1F) as u8;
                        channel << 3 | channel >> 2
                    }),
                    32 => [0, 8, 16].map(|shift| (pixel >> shift) as u8),
                    _ => colours[pixel as usize],
                };
                out.extend([r, g, b, self.alpha(x, y)]);
            }
        }
        out
    }

    fn alpha(&self, x: usize, y: usize) -> u8 {
        let Some(mask) = &self.mask else {
            return u8::MAX;
        };
        let stride = mask.len() / self.height;
        let row = &mask[y * stride..][..stride];
        let bpp = self.mode.bits_per_pixel;
        let opaque = match self.mode.mask {
            MaskFormat::Alpha => return row[x],
            MaskFormat::Binary => read_pixel(row, x, 1) != 0,
            MaskFormat::LikeImage => read_pixel(row, self.first_bit + x * bpp, bpp) != 0,
        };
        if opaque { u8::MAX } else { 0 }
    }

    pub const fn has_mask(&self) -> bool {
        self.mask.is_some()
    }
}

/// The desktop palette, also used for 16-colour sprites without their own.
pub const DESKTOP_COLOURS: [[u8; 3]; 16] = [
    [0xFF, 0xFF, 0xFF],
    [0xDD, 0xDD, 0xDD],
    [0xBB, 0xBB, 0xBB],
    [0x99, 0x99, 0x99],
    [0x77, 0x77, 0x77],
    [0x55, 0x55, 0x55],
    [0x33, 0x33, 0x33],
    [0x00, 0x00, 0x00],
    [0x00, 0x44, 0x99],
    [0xEE, 0xEE, 0x00],
    [0x00, 0xCC, 0x00],
    [0xDD, 0x00, 0x00],
    [0xEE, 0xEE, 0xBB],
    [0x55, 0x88, 0x00],
    [0xFF, 0xBB, 0x00],
    [0x00, 0xBB, 0xFF],
];

/// Desktop greys for 4-colour sprites without a palette.
const WIMP_4: [[u8; 3]; 4] = [
    DESKTOP_COLOURS[0],
    DESKTOP_COLOURS[2],
    DESKTOP_COLOURS[4],
    DESKTOP_COLOURS[7],
];

/// Colours for every pixel value of a sprite with 8 bits per pixel or fewer.
///
/// Palettes of an unexpected length are ignored, as the format requires.
fn colour_table(bits_per_pixel: usize, palette: &[[u8; 3]]) -> Vec<[u8; 3]> {
    if palette.len() == 1 << bits_per_pixel {
        return palette.to_vec();
    }
    match bits_per_pixel {
        1 => vec![DESKTOP_COLOURS[0], DESKTOP_COLOURS[7]],
        2 => WIMP_4.to_vec(),
        4 => DESKTOP_COLOURS.to_vec(),
        _ => (0..=255)
            .map(|value| vidc1_colour(value, palette))
            .collect(),
    }
}

/// Looks up a 256-colour pixel the way the VIDC1 video chip did.
///
/// The low four bits select one of 16 programmable colours. The high four bits
/// replace the top bit of red and blue and the top two bits of green. A 64-entry
/// palette already includes the effect of bits 4 and 5.
fn vidc1_colour(value: u8, palette: &[[u8; 3]]) -> [u8; 3] {
    let bit = |n: u8| (value >> n) & 1;
    let index = usize::from(value);
    let base = match palette.len() {
        64 => palette[index % 64].map(|channel| channel >> 4),
        16 => palette[index % 16].map(|channel| channel >> 4),
        _ => {
            let tint = value & 3;
            [tint | bit(2) << 2, tint, tint | bit(3) << 2]
        }
    };
    let red = base[0] & 7 | bit(4) << 3;
    let green = base[1] & 3 | bit(5) << 2 | bit(6) << 3;
    let blue = base[2] & 7 | bit(7) << 3;
    [red, green, blue].map(|channel| channel * 0x11)
}

/// Reads a pixel of 1 to 32 bits from a row packed from the least significant bit up.
fn read_pixel(row: &[u8], bit: usize, bits_per_pixel: usize) -> u32 {
    let start = bit / 8;
    if bits_per_pixel < 8 {
        return (u32::from(row[start]) >> (bit % 8)) & ((1 << bits_per_pixel) - 1);
    }
    row[start..start + bits_per_pixel / 8]
        .iter()
        .rev()
        .fold(0, |value, &byte| value << 8 | u32::from(byte))
}

/// Parses every sprite in a `,ff9` file, in file order.
pub fn parse_sprite_file(bytes: &[u8]) -> Result<Vec<Sprite>, SpriteError> {
    require(bytes, AREA_HEADER_LEN)?;
    let count = read_u32(bytes, 0);
    let mut offset = read_u32(bytes, 4) as usize;
    let mut sprites = Vec::new();
    for _ in 0..count {
        let rest = offset
            .checked_sub(AREA_OFFSET_BIAS)
            .filter(|&start| start >= AREA_HEADER_LEN)
            .and_then(|start| bytes.get(start..))
            .ok_or(SpriteError::InvalidOffset(offset))?;
        let record = sprite_record(rest)?;
        sprites.push(Sprite::parse_record(record)?);
        offset += record.len();
    }
    Ok(sprites)
}

/// The bytes of the first sprite in a `,ff9` file.
pub(crate) fn first_sprite(bytes: &[u8]) -> Result<&[u8], SpriteError> {
    require(bytes, AREA_HEADER_LEN)?;
    let offset = read_u32(bytes, 4) as usize;
    let start = offset.wrapping_sub(AREA_OFFSET_BIAS);
    if read_u32(bytes, 0) == 0 || start < AREA_HEADER_LEN {
        return Err(SpriteError::InvalidOffset(offset));
    }
    sprite_record(
        bytes
            .get(start..)
            .ok_or(SpriteError::InvalidOffset(offset))?,
    )
}

/// A `,ff9` file with these sprites.
pub(crate) fn sprite_file(sprites: &[&[u8]]) -> Vec<u8> {
    let first = AREA_HEADER_LEN + AREA_OFFSET_BIAS;
    let length: usize = sprites.iter().map(|sprite| sprite.len()).sum();
    let mut file = Vec::with_capacity(AREA_HEADER_LEN + length);
    for word in [sprites.len(), first, first + length] {
        write_u32(&mut file, word as u32);
    }
    file.extend(sprites.iter().copied().flatten());
    file
}

/// Slices off the first sprite using the size in its header.
pub(crate) fn sprite_record(bytes: &[u8]) -> Result<&[u8], SpriteError> {
    require(bytes, SPRITE_HEADER_LEN)?;
    let size = read_u32(bytes, 0) as usize;
    if size < SPRITE_HEADER_LEN {
        return Err(SpriteError::InvalidOffset(size));
    }
    require(bytes, size)?;
    Ok(&bytes[..size])
}

/// Slices pixel data out of a sprite, rejecting offsets inside the header.
fn block(record: &[u8], offset: usize, len: usize) -> Result<&[u8], SpriteError> {
    if offset < SPRITE_HEADER_LEN {
        return Err(SpriteError::InvalidOffset(offset));
    }
    let end = offset.saturating_add(len);
    require(record, end)?;
    Ok(&record[offset..end])
}

fn require(bytes: &[u8], needed: usize) -> Result<(), SpriteError> {
    if bytes.len() < needed {
        return Err(SpriteError::Truncated {
            needed,
            available: bytes.len(),
        });
    }
    Ok(())
}

/// Bytes needed for `bits`, rounded up to a whole word.
const fn row_stride(bits: usize) -> usize {
    bits.div_ceil(32) * 4
}
