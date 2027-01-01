//! Saving part of a drawing, as in the Save menu of `!Draw` 1.47: the selection, or the sprites,
//! text area or JPEG in it.

use crate::clipboard;
use crate::drawfile::{DrawDocument, DrawObject, read_u32};
use crate::fonts::DrawingFonts;
use crate::object_type::{JPEG, SPRITE, TEXT_AREA, TRANSFORMED_SPRITE};
use crate::save::fonts_used;
use crate::selection::Selection;
use crate::sprite::sprite_file;
use crate::transform::{field, text_area_colours};
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Why there is nothing to save. Most are messages of `!Draw`.
#[derive(Debug, Error, Clone, Copy, PartialEq, Eq)]
pub enum PartError {
    #[error("Nothing is selected")]
    NoSelection,
    #[error("No selected sprites")]
    NoSprites,
    #[error("No selected text area")]
    NoTextArea,
    #[error("You may only export one text area - deselect others")]
    ManyTextAreas,
    #[error("No selected JPEG")]
    NoJpeg,
    #[error("You may only export one JPEG - deselect others")]
    ManyJpegs,
}

/// Something to save by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SavedPart {
    /// The selected objects, as a DrawFile.
    Selection,
    /// All the selected sprites, in one file.
    Sprites,
    /// The source of a text area.
    TextArea,
    Jpeg,
}

impl SavedPart {
    pub const ALL: [Self; 4] = [Self::Selection, Self::Sprites, Self::TextArea, Self::Jpeg];

    /// The entry in the menu.
    pub fn name(self) -> &'static str {
        match self {
            Self::Selection => "Save selection",
            Self::Sprites => "Save sprites",
            Self::TextArea => "Save text area",
            Self::Jpeg => "Save JPEG",
        }
    }

    /// The name to suggest for the file, next to that of the drawing. They are those of `!Draw`,
    /// with endings that say what is in the file.
    pub fn file_name(self, drawing: &Path) -> PathBuf {
        drawing.with_file_name(match self {
            Self::Selection => "Selection.aff",
            Self::Sprites => "Sprite.spr",
            Self::TextArea => "TextArea.txt",
            Self::Jpeg => "JPEGImage.jpg",
        })
    }

    /// Whether there is anything like this in the selection, although it can be too much.
    pub fn is_in(self, objects: &[DrawObject], selection: &Selection) -> bool {
        let mut selected = selection.objects().iter().filter_map(|&i| objects.get(i));
        selected.any(|object| match object {
            DrawObject::Raw { object_type, .. } => match self {
                Self::Selection => true,
                Self::Sprites => matches!(*object_type, SPRITE | TRANSFORMED_SPRITE),
                Self::TextArea => *object_type == TEXT_AREA,
                Self::Jpeg => *object_type == JPEG,
            },
            _ => self == Self::Selection,
        })
    }

    /// The contents of the file. Objects in groups do not count, as in `!Draw`.
    pub fn contents(
        self,
        objects: &[DrawObject],
        selection: &Selection,
        fonts: &DrawingFonts,
    ) -> Result<Vec<u8>, PartError> {
        let payloads = |wanted: u32| {
            let selected = selection.objects().iter().filter_map(|&i| objects.get(i));
            selected.filter_map(move |object| match object {
                DrawObject::Raw {
                    object_type,
                    payload,
                    ..
                } if *object_type == wanted => Some(payload.as_slice()),
                _ => None,
            })
        };
        // `!Draw` saves the first object as a JPEG (`0x16eb4`), whatever it is.
        let only = |wanted, none, many| {
            let mut found = payloads(wanted);
            match (found.next(), found.next()) {
                (Some(payload), None) => Ok(payload),
                (None, _) => Err(none),
                _ => Err(many),
            }
        };
        match self {
            Self::Selection => selected_drawing(objects, selection, fonts)
                .map(|drawing| drawing.to_bytes())
                .ok_or(PartError::NoSelection),
            // `0x1617c`
            Self::Sprites => {
                let selected = selection.objects().iter().filter_map(|&i| objects.get(i));
                let sprites: Vec<_> = selected.filter_map(sprite).collect();
                if sprites.is_empty() {
                    return Err(PartError::NoSprites);
                }
                Ok(sprite_file(&sprites))
            }
            // `0x16c70`
            Self::TextArea => {
                let (none, many) = (PartError::NoTextArea, PartError::ManyTextAreas);
                let payload = only(TEXT_AREA, none, many)?;
                let text = &payload[text_area_colours(payload).ok_or(none)? + 8..];
                let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
                Ok(text[..end].to_vec())
            }
            Self::Jpeg => {
                let (none, many) = (PartError::NoJpeg, PartError::ManyJpegs);
                let payload = only(JPEG, none, many)?;
                let file = payload.get(field::JPEG_DATA..).ok_or(none)?;
                let length = read_u32(payload, field::JPEG_DATA - 4) as usize;
                Ok(file.get(..length).unwrap_or(file).to_vec())
            }
        }
    }
}

/// The selected objects as a drawing of their own, with the fonts they use but no settings
/// (`0x15e08`).
pub(crate) fn selected_drawing(
    objects: &[DrawObject],
    selection: &Selection,
    fonts: &DrawingFonts,
) -> Option<DrawDocument> {
    let mut drawing = clipboard::copy(objects, selection)?;
    // The fonts of a drawing are not kept in its font table while it is open.
    let is_table = |object: &DrawObject| matches!(object, DrawObject::FontTable(_));
    drawing.objects.retain(|object| !is_table(object));
    let fonts = fonts_used(&mut drawing.objects, fonts);
    if !fonts.is_empty() {
        drawing.objects.insert(0, DrawObject::FontTable(fonts));
    }
    Some(drawing)
}

/// The sprite in an object, without the bytes after it.
fn sprite(object: &DrawObject) -> Option<&[u8]> {
    let DrawObject::Raw {
        object_type,
        payload,
        ..
    } = object
    else {
        return None;
    };
    let start = match *object_type {
        SPRITE => field::SPRITE,
        TRANSFORMED_SPRITE => field::TRANSFORMED_SPRITE,
        _ => return None,
    };
    crate::sprite::sprite_record(payload.get(start..)?).ok()
}
