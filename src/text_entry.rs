//! The text tool and the text edit dialog, ported from `!Draw` 1.47.
//!
//! A click puts down a caret, and each line typed there becomes a text object.

use crate::drawfile::{DrawBBox, DrawColor, DrawObject, TextObject, decode_latin1};
use crate::object_type::TRANSFORMED_TEXT;
use crate::path_entry::Coord;
use crate::selection::Selection;
use crate::transform::{FontMetrics, field, replace_text, text_bbox, text_string};

/// Longest string the edit dialog takes: its buffer holds 255 with the terminator.
pub const MAX_EDITED_LEN: usize = 254;

/// The style given to new text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextStyle {
    /// Font number in the document's font table, or 0 for the system font.
    pub font_id: u8,
    /// Width and height in Draw units.
    pub font_size: Coord,
    pub fill: DrawColor,
    pub background_hint: DrawColor,
}

impl Default for TextStyle {
    /// Black system font, with characters 16 by 32 OS units (`0xae88`).
    fn default() -> Self {
        Self {
            font_id: 0,
            font_size: (4096, 8192),
            fill: DrawColor::BLACK,
            background_hint: DrawColor::WHITE,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Line {
    /// Left end of the baseline.
    start: Coord,
    text: String,
}

/// Where to draw the caret, in Draw units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caret {
    pub bottom: Coord,
    pub height: i32,
}

/// The text tool, and the line being typed with it if there is one.
///
/// The tool stays active after each line. Methods that complete a line return its
/// object, or `None` if nothing was typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextEntry {
    style: TextStyle,
    line: Option<Line>,
}

impl TextEntry {
    pub fn new(style: TextStyle) -> Self {
        Self { style, line: None }
    }

    pub fn style(&self) -> TextStyle {
        self.style
    }

    /// Changes the style of new text and of the line being typed (`0x182bc`).
    pub fn set_style(&mut self, style: TextStyle) {
        self.style = style;
    }

    /// True when there is no caret, so typing does nothing.
    pub fn is_empty(&self) -> bool {
        self.line.is_none()
    }

    /// The line as it would be if completed now. Its text may be empty.
    ///
    /// [`Self::caret`] goes after the text.
    pub fn preview(&self, fonts: &dyn FontMetrics) -> Option<TextObject> {
        let line = self.line.as_ref()?;
        let mut object = TextObject {
            bbox: DrawBBox {
                x0: 0,
                y0: 0,
                x1: 0,
                y1: 0,
            },
            fill: self.style.fill,
            background_hint: self.style.background_hint,
            font_id: self.style.font_id,
            font_size_x: self.style.font_size.0,
            font_size_y: self.style.font_size.1,
            baseline_x: line.start.0,
            baseline_y: line.start.1,
            text: line.text.clone(),
        };
        object.bbox = text_bbox(&object, fonts);
        Some(object)
    }

    /// The caret, after the text (`0x103fc`).
    pub fn caret(&self, fonts: &dyn FontMetrics) -> Option<Caret> {
        let line = self.line.as_ref()?;
        let TextStyle {
            font_id,
            font_size: size,
            ..
        } = self.style;
        let width = fonts.text_width(font_id, size, &line.text);
        // The system font has an eighth of its height below the baseline.
        let bottom = fonts.line_bottom(font_id, size).unwrap_or(-size.1 / 8);
        let width = width.map_or_else(
            || size.0.saturating_mul(line.text.chars().count() as i32),
            |width| width.round() as i32,
        );
        Some(Caret {
            bottom: (
                line.start.0.saturating_add(width),
                line.start.1.saturating_add(bottom),
            ),
            height: self.line_height(fonts),
        })
    }

    /// SELECT click: completes the line, then starts one at `at` (`0x12d70`).
    ///
    /// The position must already be snapped if the grid is locked.
    pub fn click(&mut self, at: Coord, fonts: &dyn FontMetrics) -> Option<TextObject> {
        let done = self.finish(fonts);
        self.line = Some(Line {
            start: at,
            text: String::new(),
        });
        done
    }

    /// Adds a character at the end of the line (`0x1ccf4`).
    ///
    /// Returns false if there is no line, or a DrawFile cannot hold the character.
    pub fn type_char(&mut self, c: char) -> bool {
        match &mut self.line {
            Some(line) if is_storable(c) => {
                line.text.push(c);
                true
            }
            _ => false,
        }
    }

    /// Delete or Backspace: removes the last character (`0x132fc`).
    ///
    /// The caret stays when there is nothing left to remove.
    pub fn delete_char(&mut self) {
        if let Some(line) = &mut self.line {
            line.text.pop();
        }
    }

    /// Return: completes the line and starts one below it (`0x1cc04`).
    ///
    /// The new line is not snapped to the grid. An empty line moves down too.
    pub fn new_line(&mut self, fonts: &dyn FontMetrics) -> Option<TextObject> {
        let (x, y) = self.line.as_ref()?.start;
        self.click((x, y.saturating_sub(self.line_height(fonts))), fonts)
    }

    /// Completes the line and removes the caret (`0x12f7c`).
    ///
    /// This is for a double-click, an ADJUST click, changing tool and Complete in the
    /// Enter menu, but not Return.
    pub fn finish(&mut self, fonts: &dyn FontMetrics) -> Option<TextObject> {
        let object = self.preview(fonts);
        self.line = None;
        object.filter(|object| !object.text.is_empty())
    }

    /// Escape: abandons the line (`0x8518`).
    pub fn cancel(&mut self) {
        self.line = None;
    }

    /// Distance between lines (`0x10334`).
    fn line_height(&self, fonts: &dyn FontMetrics) -> i32 {
        let TextStyle {
            font_id, font_size, ..
        } = self.style;
        match font_id {
            0 => None,
            id => fonts.line_height(id, font_size),
        }
        .unwrap_or(font_size.1)
    }
}

/// Printable characters that fit in a byte.
pub(crate) fn is_storable(c: char) -> bool {
    matches!(c, ' '..='\u{ff}') && c != '\u{7f}'
}

/// The selected text object's index, if Edit in the Select menu opens its dialog.
///
/// It must be the only object selected, and not in a group.
pub fn editable_text(doc: &[DrawObject], selection: &Selection) -> Option<usize> {
    let &[index] = selection.objects() else {
        return None;
    };
    text_of(doc.get(index)?).map(|_| index)
}

/// The string that the text edit dialog starts with. `None` if the object is not text.
pub(crate) fn text_of(object: &DrawObject) -> Option<String> {
    match object {
        DrawObject::Text(text) => Some(text.text.clone()),
        DrawObject::Raw {
            object_type: TRANSFORMED_TEXT,
            payload,
            ..
        } if payload.len() >= field::TEXT_STRING => Some(decode_latin1(text_string(payload))),
        _ => None,
    }
}

/// OK in the text edit dialog: changes the selected text (`0x22620`).
///
/// An empty string deletes the object and clears the selection. Characters that
/// cannot be typed are left out, as are any beyond [`MAX_EDITED_LEN`]. Returns
/// whether anything was done.
pub fn edit_text(
    doc: &mut Vec<DrawObject>,
    selection: &mut Selection,
    new: &str,
    fonts: &dyn FontMetrics,
) -> bool {
    let Some(index) = editable_text(doc, selection) else {
        return false;
    };
    let new = new.chars().filter(|&c| is_storable(c));
    let new: String = new.take(MAX_EDITED_LEN).collect();
    if new.is_empty() {
        doc.remove(index);
        selection.clear();
        return true;
    }
    replace_text(&mut doc[index], &new, fonts)
}
