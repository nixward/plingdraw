//! Window template files (filetype `0xFEC`), which hold `!Draw`'s dialog boxes.
//!
//! All positions are in OS units, with Y increasing upwards.

use crate::drawfile::{decode_latin1, read_i32, read_u32};
use thiserror::Error;

const FILE_HEADER_LEN: usize = 16;
const ENTRY_LEN: usize = 24;
const WINDOW_LEN: usize = 88;
const ICON_LEN: usize = 32;
const FONT_LEN: usize = 48;
/// Entry type for a window, the only type there is.
const WINDOW: u32 = 1;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum TemplateError {
    #[error("template file truncated: needed {needed} bytes, got {available}")]
    Truncated { needed: usize, available: usize },
    #[error("unknown template entry type {0}")]
    UnknownType(u32),
}

/// Corners of a box in OS units: bottom left, then top right.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OsBox {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl OsBox {
    fn read(bytes: &[u8], at: usize) -> Self {
        Self {
            x0: read_i32(bytes, at),
            y0: read_i32(bytes, at + 4),
            x1: read_i32(bytes, at + 8),
            y1: read_i32(bytes, at + 12),
        }
    }

    pub fn width(self) -> i32 {
        self.x1.saturating_sub(self.x0)
    }

    pub fn height(self) -> i32 {
        self.y1.saturating_sub(self.y0)
    }
}

/// The flags word shared by icons and window titles.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IconFlags(pub u32);

impl IconFlags {
    fn bit(self, bit: u32) -> bool {
        self.0 >> bit & 1 != 0
    }

    pub fn has_text(self) -> bool {
        self.bit(0)
    }

    pub fn has_sprite(self) -> bool {
        self.bit(1)
    }

    pub fn has_border(self) -> bool {
        self.bit(2)
    }

    pub fn centred_x(self) -> bool {
        self.bit(3)
    }

    pub fn centred_y(self) -> bool {
        self.bit(4)
    }

    pub fn is_filled(self) -> bool {
        self.bit(5)
    }

    pub fn has_outline_font(self) -> bool {
        self.bit(6)
    }

    /// The text is in a buffer rather than in the icon.
    pub fn is_indirected(self) -> bool {
        self.bit(8)
    }

    pub fn right_aligned(self) -> bool {
        self.bit(9)
    }

    /// How the icon reacts to the mouse, such as 3 for a click or 15 for a writable icon.
    pub fn button_type(self) -> u8 {
        (self.0 >> 12 & 15) as u8
    }

    /// Exclusive selection group; at most one icon in each is selected.
    pub fn group(self) -> u8 {
        (self.0 >> 16 & 31) as u8
    }

    pub fn is_selected(self) -> bool {
        self.bit(21)
    }

    pub fn is_shaded(self) -> bool {
        self.bit(22)
    }

    pub fn is_deleted(self) -> bool {
        self.bit(23)
    }

    /// Wimp colour of the text, unless the icon has an outline font.
    pub fn foreground(self) -> u8 {
        (self.0 >> 24 & 15) as u8
    }

    /// Wimp colour of the background, unless the icon has an outline font.
    pub fn background(self) -> u8 {
        (self.0 >> 28) as u8
    }

    /// Number of the icon's font in [`TemplateFile::fonts`], counting from 1.
    pub fn font(self) -> Option<u8> {
        self.has_outline_font().then_some((self.0 >> 24) as u8)
    }
}

/// What an icon or title shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IconData {
    /// The text, or the name of the sprite if there is no text.
    pub text: String,
    /// Commands that say what can be typed, the border and the sprite, if there are any.
    pub validation: Option<String>,
    /// Size of the text buffer, including a terminator. Twelve for fixed text.
    pub buffer_len: usize,
}

impl IconData {
    /// The argument of a validation command such as `S`, for a sprite, or `R`, for a border.
    pub fn validation_command(&self, letter: char) -> Option<&str> {
        self.validation.as_deref()?.split(';').find_map(|command| {
            let mut chars = command.chars();
            chars
                .next()
                .filter(|c| c.eq_ignore_ascii_case(&letter))
                .map(|_| chars.as_str())
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Icon {
    /// Position in the window's work area.
    pub bbox: OsBox,
    pub flags: IconFlags,
    pub data: IconData,
}

/// The window's colours, as Wimp colour numbers. 255 for none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowColours {
    pub title_foreground: u8,
    pub title_background: u8,
    pub work_foreground: u8,
    pub work_background: u8,
    pub scroll_outer: u8,
    pub scroll_inner: u8,
    pub title_focus: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    pub name: String,
    pub visible: OsBox,
    pub scroll: (i32, i32),
    pub flags: u32,
    pub colours: WindowColours,
    pub work_area: OsBox,
    pub title_flags: IconFlags,
    pub title: IconData,
    pub work_flags: u32,
    pub min_size: (u16, u16),
    pub icons: Vec<Icon>,
}

/// An outline font used by icons in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateFont {
    /// Width and height in sixteenths of a point.
    pub size: (i32, i32),
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TemplateFile {
    pub windows: Vec<Window>,
    pub fonts: Vec<TemplateFont>,
}

impl TemplateFile {
    pub fn parse(bytes: &[u8]) -> Result<Self, TemplateError> {
        let mut windows = Vec::new();
        let mut entry = FILE_HEADER_LEN;
        loop {
            // A zero word ends the list.
            let start = read_u32(slice(bytes, entry, 4)?, 0) as usize;
            if start == 0 {
                break;
            }
            let fields = slice(bytes, entry, ENTRY_LEN)?;
            let kind = read_u32(fields, 8);
            if kind != WINDOW {
                return Err(TemplateError::UnknownType(kind));
            }
            let record = slice(bytes, start, read_u32(fields, 4) as usize)?;
            windows.push(parse_window(string(&fields[12..]), record)?);
            entry += ENTRY_LEN;
        }
        Ok(Self {
            windows,
            fonts: parse_fonts(bytes)?,
        })
    }

    pub fn window(&self, name: &str) -> Option<&Window> {
        self.windows.iter().find(|window| window.name == name)
    }
}

/// The font list runs from the offset in the first word to the end of the file.
fn parse_fonts(bytes: &[u8]) -> Result<Vec<TemplateFont>, TemplateError> {
    let start = match read_i32(slice(bytes, 0, 4)?, 0) {
        // No fonts.
        -1 | 0 => return Ok(Vec::new()),
        start => start as u32 as usize,
    };
    slice(bytes, start, 0)?;
    let fonts = bytes[start..].chunks_exact(FONT_LEN);
    Ok(fonts
        .map(|font| TemplateFont {
            size: (read_i32(font, 0), read_i32(font, 4)),
            name: string(&font[8..]),
        })
        .collect())
}

fn parse_window(name: String, record: &[u8]) -> Result<Window, TemplateError> {
    let header = slice(record, 0, WINDOW_LEN)?;
    let half = |at: usize| u16::from_le_bytes([header[at], header[at + 1]]);
    let title_flags = IconFlags(read_u32(header, 56));

    let count = read_u32(header, 84) as usize;
    let icons = slice(record, WINDOW_LEN, count.saturating_mul(ICON_LEN))?
        .chunks_exact(ICON_LEN)
        .map(|icon| {
            let flags = IconFlags(read_u32(icon, 16));
            Ok(Icon {
                bbox: OsBox::read(icon, 0),
                flags,
                data: icon_data(record, flags, &icon[20..32])?,
            })
        })
        .collect::<Result<_, _>>()?;

    Ok(Window {
        name,
        visible: OsBox::read(header, 0),
        scroll: (read_i32(header, 16), read_i32(header, 20)),
        flags: read_u32(header, 28),
        colours: WindowColours {
            title_foreground: header[32],
            title_background: header[33],
            work_foreground: header[34],
            work_background: header[35],
            scroll_outer: header[36],
            scroll_inner: header[37],
            title_focus: header[38],
        },
        work_area: OsBox::read(header, 40),
        title_flags,
        title: icon_data(record, title_flags, &header[72..84])?,
        work_flags: read_u32(header, 60),
        min_size: (half(68), half(70)),
        icons,
    })
}

/// Reads the last 12 bytes of an icon, following offsets to text elsewhere in the record.
fn icon_data(record: &[u8], flags: IconFlags, data: &[u8]) -> Result<IconData, TemplateError> {
    if !flags.is_indirected() {
        return Ok(IconData {
            text: string(data),
            validation: None,
            buffer_len: data.len(),
        });
    }
    // Zero and -1 mean there is none.
    let string_at = |at: i32| match at {
        ..=0 => Ok(None),
        at => slice(record, at as usize, 0).map(|_| Some(string(&record[at as usize..]))),
    };
    // Without text, the validation field is the length of a sprite name or an area pointer.
    let validation = if flags.has_text() {
        string_at(read_i32(data, 4))?
    } else {
        None
    };
    Ok(IconData {
        text: string_at(read_i32(data, 0))?.unwrap_or_default(),
        validation,
        buffer_len: read_u32(data, 8) as usize,
    })
}

/// Text up to the first control character.
fn string(bytes: &[u8]) -> String {
    let len = bytes.iter().position(|&b| b < b' ');
    decode_latin1(&bytes[..len.unwrap_or(bytes.len())])
}

fn slice(bytes: &[u8], start: usize, len: usize) -> Result<&[u8], TemplateError> {
    let needed = start.saturating_add(len);
    bytes.get(start..needed).ok_or(TemplateError::Truncated {
        needed,
        available: bytes.len(),
    })
}
