//! Reads the files that `!Draw` 1.47 can load: DrawFiles, sprites, JPEGs and text
//! (`0x164a8`).

use crate::area_check::{AreaError, check};
use crate::drawfile::{
    DRAW_FILE_MAGIC, DrawBBox, DrawColor, DrawDocument, DrawError, DrawObject, TextObject,
    decode_latin1, pad_to_4, write_u32,
};
use crate::fonts::riscos_byte;
use crate::path_entry::Coord;
use crate::selection::{HitScale, selectable_bbox, topmost_at};
use crate::sprite::{Sprite, SpriteError, first_sprite};
use crate::text_entry::TextStyle;
use crate::transform::{
    FontMetrics, JPEG, SPRITE, TEXT_AREA, TEXT_COLUMN, columns, natural_size, read_box,
    text_area_colours, text_bbox, translate_object, union,
};
use image::ImageDecoder;
use image::codecs::jpeg::JpegDecoder;
use std::io::{self, Cursor};
use std::path::Path;
use thiserror::Error;

/// Draw units in an inch.
const INCH: i32 = 46080;
/// What the system takes for a JPEG that does not say.
const DEFAULT_DPI: u32 = 90;
/// Far larger than any paper, but small enough to add up.
const MAX_SIZE: f64 = (1 << 28) as f64;
/// Goes before text that is not already a text area (`0x242f4`).
const AREA_HEADER: &[u8] =
    b"\\! 1\n\\F 0 Trinity.Medium 12\n\\F 1 Corpus.Medium 12\n\\0\\AD/\\L12\n";
/// Width and height of a new column, which is 1.5 inches.
const COLUMN_SIZE: i32 = 69120;
/// Between two columns.
const COLUMN_GAP: i32 = 11520;
/// Around several columns.
const COLUMNS_MARGIN: i32 = 9216;

#[derive(Debug, Error)]
pub enum ImportError {
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("{0}")]
    Draw(#[from] DrawError),
    #[error("Invalid sprite file: {0}")]
    Sprite(#[from] SpriteError),
    #[error("Invalid JPEG: {0}")]
    Jpeg(#[from] image::ImageError),
    #[error("{0}")]
    TextArea(#[from] AreaError),
    #[error("The picture is too large")]
    TooLarge,
    #[error("There is nothing in the file")]
    Empty,
    #[error("Draw cannot load this")]
    UnknownType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileType {
    Draw,
    Sprites,
    Jpeg,
    Text,
}

impl FileType {
    /// By the end of the name, which can be a RISC OS type such as `,ff9`.
    fn of_name(path: &Path) -> Option<Self> {
        let name = path.file_name()?.to_str()?;
        let (_, end) = name.rsplit_once([',', '.'])?;
        Some(match end.to_ascii_lowercase().as_str() {
            "aff" | "draw" => Self::Draw,
            "ff9" | "spr" => Self::Sprites,
            "c85" | "jpg" | "jpeg" => Self::Jpeg,
            "fff" | "txt" => Self::Text,
            _ => return None,
        })
    }

    fn of_contents(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(DRAW_FILE_MAGIC) {
            Some(Self::Draw)
        } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
            Some(Self::Jpeg)
        } else if first_sprite(bytes).is_ok_and(|sprite| Sprite::parse(sprite).is_ok()) {
            Some(Self::Sprites)
        } else {
            let is_text = |&b: &u8| b >= b' ' && b != 0x7f || matches!(b, b'\n' | b'\r' | b'\t');
            bytes.iter().all(is_text).then_some(Self::Text)
        }
    }
}

/// What a file holds.
#[derive(Debug, Clone, PartialEq)]
pub enum Contents {
    Drawing(DrawDocument),
    /// A sprite or a JPEG, with its bottom left at the origin.
    Picture(DrawObject),
    /// Text that does not have any new lines.
    Line(String),
    /// Text with the commands of a text area, and its number of columns.
    Area(Vec<u8>, usize),
}

pub fn read_file(path: &Path) -> Result<Contents, ImportError> {
    let bytes = std::fs::read(path)?;
    let file_type = FileType::of_name(path).or_else(|| FileType::of_contents(&bytes));
    match file_type.ok_or(ImportError::UnknownType)? {
        FileType::Draw => Ok(Contents::Drawing(DrawDocument::parse(&bytes)?)),
        FileType::Sprites => sprite(&bytes).map(Contents::Picture),
        FileType::Jpeg => jpeg(&bytes).map(Contents::Picture),
        FileType::Text => text(&bytes),
    }
}

/// An object with the first sprite in a file, at its natural size (`0x14934`).
fn sprite(file: &[u8]) -> Result<DrawObject, ImportError> {
    let record = first_sprite(file)?;
    let size = natural_size(&Sprite::parse(record)?);
    let bbox = size_box(size.x, size.y)?;
    let mut payload = box_bytes(bbox);
    payload.extend_from_slice(record);
    pad_to_4(&mut payload);
    Ok(raw(SPRITE, bbox, payload))
}

/// An object with a JPEG (`0x14af8`).
fn jpeg(file: &[u8]) -> Result<DrawObject, ImportError> {
    let (width, height) = JpegDecoder::new(Cursor::new(file))?.dimensions();
    let (x_dpi, y_dpi) = jpeg_density(file);
    // `!Draw` rounds the size of a pixel down, not that of the picture.
    let length = |pixels: u32, dpi: u32| f64::from(pixels) * f64::from((INCH as u32 / dpi).max(1));
    let bbox = size_box(length(width, x_dpi), length(height, y_dpi))?;

    let mut payload = box_bytes(bbox);
    let one = 1 << 16;
    let size = [bbox.x1 as u32, bbox.y1 as u32, x_dpi, y_dpi];
    for word in size.into_iter().chain([one, 0, 0, one, 0, 0]) {
        write_u32(&mut payload, word);
    }
    write_u32(&mut payload, file.len() as u32);
    payload.extend_from_slice(file);
    pad_to_4(&mut payload);
    Ok(raw(JPEG, bbox, payload))
}

/// Dots per inch, as `JPEG_Info` gives them in RISC OS 5.30.
fn jpeg_density(file: &[u8]) -> (u32, u32) {
    let unknown = (DEFAULT_DPI, DEFAULT_DPI);
    // Each segment has a marker of two bytes, then its length, which includes itself.
    let mut segments = file.get(2..).unwrap_or_default();
    while let [0xff, marker, high, low, ..] = *segments {
        let length = usize::from(u16::from_be_bytes([high, low]));
        let Some(segment) = segments.get(4..length + 2) else {
            break;
        };
        if marker == 0xe0
            && let [b'J', b'F', b'I', b'F', 0, _, _, unit, x1, x0, y1, y0, ..] = *segment
        {
            let density = [[x1, x0], [y1, y0]].map(|bytes| u32::from(u16::from_be_bytes(bytes)));
            let dpi = match unit {
                1 => density,
                2 => density.map(|per_cm| per_cm * 254 / 100),
                // Only the shape of the pixels is known, which is ignored.
                _ => return unknown,
            };
            return if dpi.contains(&0) {
                unknown
            } else {
                (dpi[0], dpi[1])
            };
        }
        // The picture itself starts here.
        if marker == 0xda {
            break;
        }
        segments = &segments[length + 2..];
    }
    unknown
}

/// Text becomes a line if it has no new line, and a text area if it does (`0x14e5c`).
fn text(file: &[u8]) -> Result<Contents, ImportError> {
    let mut text = riscos_text(file)?;
    if text.is_empty() {
        return Err(ImportError::Empty);
    }
    if !text.contains(&b'\n') {
        return Ok(Contents::Line(decode_latin1(&text)));
    }
    if text.last() != Some(&b'\n') {
        text.push(b'\n');
    }
    if text[0] != b'\\' {
        let plain = std::mem::replace(&mut text, AREA_HEADER.to_vec());
        for c in plain {
            if c == b'\\' {
                text.push(c);
            }
            text.push(c);
        }
    }
    let columns = check(&text)?;
    Ok(Contents::Area(text, columns))
}

/// Converts text to the characters and new lines of RISC OS. Text that is not UTF-8 is taken
/// to have its characters already.
fn riscos_text(file: &[u8]) -> Result<Vec<u8>, ImportError> {
    let file = file.strip_prefix("\u{feff}".as_bytes()).unwrap_or(file);
    // This also finds UTF-16.
    if file.contains(&0) {
        return Err(ImportError::UnknownType);
    }
    let text = match std::str::from_utf8(file) {
        Ok(text) => text
            .chars()
            .map(|c| riscos_byte(c).unwrap_or(b'?'))
            .collect(),
        Err(_) => file.to_vec(),
    };
    let mut lines = Vec::with_capacity(text.len());
    let mut last = 0;
    for c in text {
        match c {
            b'\n' if last == b'\r' => {}
            b'\r' => lines.push(b'\n'),
            _ => lines.push(c),
        }
        last = c;
    }
    Ok(lines)
}

/// Makes a line of text, with its baseline at the origin (`0x14ca4`).
pub(crate) fn line(text: String, style: &TextStyle, fonts: &dyn FontMetrics) -> DrawObject {
    let mut object = TextObject {
        bbox: EMPTY,
        fill: style.fill,
        background_hint: style.background_hint,
        font_id: style.font_id,
        font_size_x: style.font_size.0,
        font_size_y: style.font_size.1,
        baseline_x: 0,
        baseline_y: 0,
        text,
    };
    object.bbox = text_bbox(&object, fonts);
    DrawObject::Text(object)
}

/// Makes a text area (`0x26978`, `0x2666c`).
///
/// If it replaces another, it takes the columns and colours of that one. More columns go to
/// the right of its last.
pub(crate) fn text_area(text: &[u8], count: usize, replaced: Option<&DrawObject>) -> DrawObject {
    let old = match replaced {
        Some(DrawObject::Raw { payload, .. }) => &payload[..],
        _ => &[],
    };
    let old_columns = columns(old).into_iter().map(|at| read_box(old, at));
    let mut boxes: Vec<_> = old_columns.take(count).collect();
    if boxes.is_empty() {
        boxes.push(DrawBBox {
            x0: 0,
            y0: 0,
            x1: COLUMN_SIZE,
            y1: COLUMN_SIZE,
        });
    }
    while let (true, Some(last)) = (boxes.len() < count, boxes.last()) {
        let x0 = last.x1.saturating_add(COLUMN_GAP);
        boxes.push(DrawBBox {
            x0,
            x1: x0.saturating_add(COLUMN_SIZE),
            ..*last
        });
    }
    let mut bbox = union(boxes.iter().copied()).unwrap_or(EMPTY);
    if boxes.len() > 1 {
        bbox.x0 = bbox.x0.saturating_sub(COLUMNS_MARGIN);
        bbox.y0 = bbox.y0.saturating_sub(COLUMNS_MARGIN);
        bbox.x1 = bbox.x1.saturating_add(COLUMNS_MARGIN);
        bbox.y1 = bbox.y1.saturating_add(COLUMNS_MARGIN);
    }

    let mut payload = box_bytes(bbox);
    for column in boxes {
        write_u32(&mut payload, TEXT_COLUMN);
        write_u32(&mut payload, 24);
        payload.extend(box_bytes(column));
    }
    for _ in 0..3 {
        write_u32(&mut payload, 0);
    }
    match text_area_colours(old) {
        Some(at) => payload.extend_from_slice(&old[at..at + 8]),
        None => {
            write_u32(&mut payload, DrawColor::BLACK.0);
            write_u32(&mut payload, DrawColor::WHITE.0);
        }
    }
    payload.extend_from_slice(text);
    payload.push(0);
    pad_to_4(&mut payload);
    raw(TEXT_AREA, bbox, payload)
}

/// The topmost text area at this point, even if there are other objects above it.
pub(crate) fn text_area_at(objects: &[DrawObject], at: Coord, scale: HitScale) -> Option<usize> {
    let mut below = objects.len();
    while let Some(index) = topmost_at(&objects[..below], at, scale) {
        if matches!(&objects[index], DrawObject::Raw { object_type: TEXT_AREA, payload, .. }
            if text_area_colours(payload).is_some())
        {
            return Some(index);
        }
        below = index;
    }
    None
}

/// Moves objects so that the bottom left of the box around them is here (`0xc9fc`).
pub(crate) fn place(objects: &mut [DrawObject], at: Coord) {
    if let Some(from) = union(objects.iter().filter_map(selectable_bbox)) {
        let by = (at.0.saturating_sub(from.x0), at.1.saturating_sub(from.y0));
        for object in objects {
            translate_object(object, by);
        }
    }
}

const EMPTY: DrawBBox = DrawBBox {
    x0: 0,
    y0: 0,
    x1: 0,
    y1: 0,
};

fn size_box(width: f64, height: f64) -> Result<DrawBBox, ImportError> {
    // Not a number if a sprite says it has no dots per inch.
    if !(width <= MAX_SIZE && height <= MAX_SIZE) {
        return Err(ImportError::TooLarge);
    }
    Ok(DrawBBox {
        x1: width as i32,
        y1: height as i32,
        ..EMPTY
    })
}

fn box_bytes(bbox: DrawBBox) -> Vec<u8> {
    let corners = [bbox.x0, bbox.y0, bbox.x1, bbox.y1];
    corners.into_iter().flat_map(i32::to_le_bytes).collect()
}

fn raw(object_type: u32, bbox: DrawBBox, payload: Vec<u8>) -> DrawObject {
    DrawObject::Raw {
        object_type,
        bbox: Some(bbox),
        payload,
    }
}
