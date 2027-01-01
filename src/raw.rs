//! Reads the fields of objects that keep the form they have in the file.
//!
//! Each of these checks the length once, so that the fields are always there.

use crate::drawfile::{DrawColor, DrawObject, read_i32, read_u32};
use crate::object_type::TRANSFORMED_TEXT;
use crate::path_entry::Coord;
use crate::transform::{TextFlags, affine, field, read_coord, read_matrix};
use kurbo::Affine;

/// Text with a matrix (`0xd840`).
#[derive(Debug, Clone, Copy)]
pub(crate) struct TransformedText<'a>(&'a [u8]);

impl<'a> TransformedText<'a> {
    pub fn of(object: &'a DrawObject) -> Option<Self> {
        match object {
            DrawObject::Raw {
                object_type: TRANSFORMED_TEXT,
                payload,
                ..
            } => Self::new(payload),
            _ => None,
        }
    }

    pub fn new(payload: &'a [u8]) -> Option<Self> {
        (payload.len() >= field::TEXT_STRING).then_some(Self(payload))
    }

    pub fn font_id(self) -> u8 {
        self.0[field::TEXT_FONT]
    }

    /// The width and height of the font.
    pub fn size(self) -> Coord {
        read_coord(self.0, field::TEXT_SIZE)
    }

    pub fn fill(self) -> DrawColor {
        DrawColor(read_u32(self.0, field::TEXT_FILL))
    }

    pub fn background_hint(self) -> DrawColor {
        DrawColor(read_u32(self.0, field::TEXT_FILL + 4))
    }

    pub fn baseline(self) -> Coord {
        read_coord(self.0, field::TEXT_BASELINE)
    }

    pub fn flags(self) -> TextFlags {
        TextFlags::from_bits(read_i32(self.0, field::TEXT_FLAGS))
    }

    /// The matrix with the baseline added.
    pub fn matrix(self) -> [i32; 6] {
        let mut matrix = read_matrix(self.0, field::MATRIX);
        let baseline = self.baseline();
        // Only a damaged file has numbers that are too large for this.
        matrix[4] = matrix[4].wrapping_add(baseline.0);
        matrix[5] = matrix[5].wrapping_add(baseline.1);
        matrix
    }

    /// The characters as stored.
    pub fn string(self) -> &'a [u8] {
        let string = &self.0[field::TEXT_STRING..];
        string.split(|&b| b == 0).next().unwrap_or(string)
    }
}

/// A sprite with a matrix, which is for the picture at its natural size (`0xd634`).
#[derive(Debug, Clone, Copy)]
pub(crate) struct TransformedSprite<'a>(&'a [u8]);

impl<'a> TransformedSprite<'a> {
    pub fn new(payload: &'a [u8]) -> Option<Self> {
        (payload.len() >= field::TRANSFORMED_SPRITE).then_some(Self(payload))
    }

    pub fn matrix(self) -> [i32; 6] {
        read_matrix(self.0, field::MATRIX)
    }

    pub fn sprite(self) -> &'a [u8] {
        &self.0[field::TRANSFORMED_SPRITE..]
    }
}

/// A JPEG.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Jpeg<'a>(&'a [u8]);

impl<'a> Jpeg<'a> {
    pub fn new(payload: &'a [u8]) -> Option<Self> {
        (payload.len() >= field::JPEG_DATA).then_some(Self(payload))
    }

    /// Width and height before the matrix.
    pub fn size(self) -> Coord {
        read_coord(self.0, field::JPEG_SIZE)
    }

    pub fn matrix(self) -> [i32; 6] {
        read_matrix(self.0, field::JPEG_MATRIX)
    }

    /// From a square of size 1, with its origin at the bottom left, to the drawing.
    pub fn place(self) -> Affine {
        let (width, height) = self.size();
        affine(self.matrix()) * Affine::scale_non_uniform(width.into(), height.into())
    }

    /// The file, without the bytes after it.
    pub fn file(self) -> &'a [u8] {
        let length = read_u32(self.0, field::JPEG_DATA - 4) as usize;
        let data = &self.0[field::JPEG_DATA..];
        data.get(..length).unwrap_or(data)
    }
}
