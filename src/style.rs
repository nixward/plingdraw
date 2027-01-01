//! The Style menu, ported from `!Draw` 1.47.
//!
//! Choosing something from it changes the selected objects, and also the style that new
//! objects get. The menu's presets are in [`crate::drawdefs`].

use crate::drawfile::{
    CapStyle, DashPattern, DrawBBox, DrawColor, DrawObject, JoinStyle, PathObject, PathStyle,
    TAGGED, WindingRule, edit_tagged_contents, tagged_contents,
};
use crate::selection::Selection;
use crate::text_entry::TextStyle;
use crate::transform::{
    FontMetrics, TEXT_AREA, TRANSFORMED_TEXT, field, path_bbox, text_area_colours, update_bbox,
};
use kurbo::BezPath;

/// Line widths and font sizes must be less than this: 1000 point (`0x1c1fc`).
const TOO_LARGE: f64 = 640_000.0;
/// Smallest font size, 1 point (`0x1c1e4`).
const MIN_FONT_SIZE: f64 = 640.0;
const UNITS_PER_POINT: f64 = 640.0;
/// Triangle cap sizes are stored in sixteenths of the line width.
pub(crate) const CAP_UNITS: f64 = 16.0;

/// One entry chosen from the Style menu (`0x182bc`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StyleChange {
    /// In Draw units. 0 is the thinnest line the screen or printer can show.
    LineWidth(i32),
    LineColour(DrawColor),
    FillColour(DrawColor),
    LinePattern(Option<DashPattern>),
    Join(JoinStyle),
    StartCap(CapStyle),
    EndCap(CapStyle),
    /// Triangle caps at both ends share one width and one height.
    CapWidth(u8),
    CapHeight(u8),
    Winding(WindingRule),
    /// Number in the font table, from [`crate::clipboard::font_number`]; 0 is the system font.
    Font(u8),
    /// Sets both the width and the height.
    FontSize(i32),
    /// Leaves the width alone.
    FontHeight(i32),
    TextColour(DrawColor),
    Background(DrawColor),
}

/// Numbers typed into the menu. Pass 0 for anything that is not a number.
///
/// They return `None` for a number out of range, which `!Draw` ignores without an error.
impl StyleChange {
    /// A line width in points (`0x19f94`).
    pub fn typed_line_width(points: f64) -> Option<Self> {
        in_range(points * UNITS_PER_POINT, 0.0, TOO_LARGE).map(Self::LineWidth)
    }

    /// A cap width, as a multiple of the line width (`0x1a0ec`).
    pub fn typed_cap_width(multiple: f64) -> Option<Self> {
        cap_size(multiple).map(Self::CapWidth)
    }

    /// A cap height, as a multiple of the line width (`0x1a0ec`).
    pub fn typed_cap_height(multiple: f64) -> Option<Self> {
        cap_size(multiple).map(Self::CapHeight)
    }

    /// A font size in points (`0x19e28`).
    pub fn typed_font_size(points: f64) -> Option<Self> {
        in_range(points * UNITS_PER_POINT, MIN_FONT_SIZE, TOO_LARGE).map(Self::FontSize)
    }

    /// A font height in points (`0x19e28`).
    pub fn typed_font_height(points: f64) -> Option<Self> {
        in_range(points * UNITS_PER_POINT, MIN_FONT_SIZE, TOO_LARGE).map(Self::FontHeight)
    }
}

fn cap_size(multiple: f64) -> Option<u8> {
    in_range(multiple * CAP_UNITS, 0.0, 256.0).and_then(|size| u8::try_from(size).ok())
}

/// Truncates, then checks against a range that does not include its end (`0x184c8`).
fn in_range(value: f64, min: f64, end: f64) -> Option<i32> {
    let value = value.trunc();
    (min..end).contains(&value).then_some(value as i32)
}

/// How a path is drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathLook {
    pub fill: DrawColor,
    pub outline: DrawColor,
    pub outline_width: i32,
    pub style: PathStyle,
}

impl Default for PathLook {
    /// A thin black outline and no fill (`0xae30`).
    fn default() -> Self {
        Self {
            fill: DrawColor::TRANSPARENT,
            outline: DrawColor::BLACK,
            outline_width: 0,
            style: PathStyle {
                join: JoinStyle::Bevelled,
                winding: WindingRule::EvenOdd,
                cap_width: 16,
                cap_length: 32,
                ..PathStyle::default()
            },
        }
    }
}

impl PathLook {
    /// The look of an existing path.
    pub fn of(path: &PathObject) -> Self {
        Self {
            fill: path.fill,
            outline: path.outline,
            outline_width: path.outline_width,
            style: path.style.clone(),
        }
    }

    /// Makes an object from a path.
    pub fn path_object(&self, path: BezPath) -> PathObject {
        let mut object = PathObject {
            bbox: DrawBBox {
                x0: 0,
                y0: 0,
                x1: 0,
                y1: 0,
            },
            fill: self.fill,
            outline: self.outline,
            outline_width: self.outline_width,
            style: self.style.clone(),
            path,
        };
        object.bbox = path_bbox(&object);
        object
    }

    fn put_on(self, path: &mut PathObject) {
        path.fill = self.fill;
        path.outline = self.outline;
        path.outline_width = self.outline_width;
        path.style = self.style;
    }

    /// Makes a change, unless it is for text (`0x21e6c`, `0x22134`).
    fn change(&mut self, change: &StyleChange) {
        let style = &mut self.style;
        match change {
            StyleChange::LineWidth(width) => self.outline_width = *width,
            StyleChange::LineColour(colour) => self.outline = *colour,
            StyleChange::FillColour(colour) => self.fill = *colour,
            StyleChange::LinePattern(dash) => style.dash.clone_from(dash),
            StyleChange::Join(join) => style.join = *join,
            StyleChange::StartCap(cap) => style.start_cap = *cap,
            StyleChange::EndCap(cap) => style.end_cap = *cap,
            StyleChange::CapWidth(width) => style.cap_width = (*width).into(),
            StyleChange::CapHeight(height) => style.cap_length = (*height).into(),
            StyleChange::Winding(winding) => style.winding = *winding,
            StyleChange::Font(_)
            | StyleChange::FontSize(_)
            | StyleChange::FontHeight(_)
            | StyleChange::TextColour(_)
            | StyleChange::Background(_) => {}
        }
    }
}

/// The style given to new objects.
///
/// A path already being entered keeps the style it was started with. Text being typed
/// changes: see [`crate::text_entry::TextEntry::set_style`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CurrentStyle {
    pub path: PathLook,
    pub text: TextStyle,
}

impl CurrentStyle {
    /// Makes a change, which `!Draw` does even if objects are selected (`0x183ac`).
    pub fn change(&mut self, change: &StyleChange) {
        self.path.change(change);
        change_text(&mut self.text, change);
    }
}

/// Makes a change, unless it is for paths (`0x21ddc`).
fn change_text(text: &mut TextStyle, change: &StyleChange) {
    match change {
        StyleChange::Font(font_id) => text.font_id = *font_id,
        StyleChange::FontSize(size) => text.font_size = (*size, *size),
        StyleChange::FontHeight(height) => text.font_size.1 = *height,
        StyleChange::TextColour(colour) => text.fill = *colour,
        StyleChange::Background(colour) => text.background_hint = *colour,
        _ => {}
    }
}

/// Changes the selected objects, and everything in selected groups (`0x220b0`, `0x22388`).
///
/// Each object takes only what applies to it. Text areas only take the colours, as their
/// text sets its own fonts. Transformed text cannot use the system font, so it keeps the
/// font it has. `!Draw` does not change what is in tagged objects: see `docs/fixes.md`.
///
/// Call [`CurrentStyle::change`] as well.
pub fn change_selection(
    doc: &mut [DrawObject],
    selection: &Selection,
    change: &StyleChange,
    fonts: &dyn FontMetrics,
) {
    for &index in selection.objects() {
        if let Some(object) = doc.get_mut(index) {
            change_object(object, change);
            update_bbox(object, fonts);
        }
    }
}

fn change_object(object: &mut DrawObject, change: &StyleChange) {
    match object {
        DrawObject::Path(path) => {
            let mut look = PathLook::of(path);
            look.change(change);
            look.put_on(path);
        }
        DrawObject::Group(group) => {
            for child in &mut group.children {
                change_object(child, change);
            }
        }
        DrawObject::Text(text) => {
            let mut style = TextStyle {
                font_id: text.font_id,
                font_size: (text.font_size_x, text.font_size_y),
                fill: text.fill,
                background_hint: text.background_hint,
            };
            change_text(&mut style, change);
            text.font_id = style.font_id;
            (text.font_size_x, text.font_size_y) = style.font_size;
            text.fill = style.fill;
            text.background_hint = style.background_hint;
        }
        DrawObject::Raw {
            object_type: TRANSFORMED_TEXT,
            payload,
            ..
        } if payload.len() >= field::TEXT_STRING => change_transformed_text(payload, change),
        DrawObject::Raw {
            object_type: TEXT_AREA,
            payload,
            ..
        } => {
            // The background follows the text colour (`0x21fc0`).
            if let Some(at) = text_area_colours(payload) {
                match change {
                    StyleChange::TextColour(colour) => put_word(payload, at, colour.0),
                    StyleChange::Background(colour) => put_word(payload, at + 4, colour.0),
                    _ => {}
                }
            }
        }
        DrawObject::Raw {
            object_type: TAGGED,
            payload,
            ..
        } => edit_tagged_contents(payload, |object| change_object(object, change)),
        DrawObject::Raw { .. } | DrawObject::FontTable(_) | DrawObject::Options(_) => {}
    }
}

/// Changes transformed text in its file form (`0x22014`).
fn change_transformed_text(payload: &mut [u8], change: &StyleChange) {
    match change {
        StyleChange::Font(0) => {}
        StyleChange::Font(font_id) => payload[field::TEXT_FONT] = *font_id,
        StyleChange::FontSize(size) => {
            put_word(payload, field::TEXT_SIZE, *size as u32);
            put_word(payload, field::TEXT_SIZE + 4, *size as u32);
        }
        StyleChange::FontHeight(height) => {
            put_word(payload, field::TEXT_SIZE + 4, *height as u32);
        }
        StyleChange::TextColour(colour) => put_word(payload, field::TEXT_FILL, colour.0),
        StyleChange::Background(colour) => put_word(payload, field::TEXT_FILL + 4, colour.0),
        _ => {}
    }
}

/// What the Style menu shows for the selection (`0x18200`).
///
/// A part that is `None` is greyed out. With several objects, the last one that has a part
/// decides it. When nothing is selected everything is `None`, and outside select mode the
/// menu shows the [`CurrentStyle`] instead.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShownStyle {
    pub path: Option<PathLook>,
    /// Font number, and size as width and height.
    pub font: Option<(u8, (i32, i32))>,
    /// Text and background colours. Text areas have these but no font.
    pub text_colours: Option<(DrawColor, DrawColor)>,
}

impl ShownStyle {
    /// For tools other than Select, which show the style of new objects.
    pub fn of_new_objects(style: &CurrentStyle) -> Self {
        let text = style.text;
        Self {
            path: Some(style.path.clone()),
            font: Some((text.font_id, text.font_size)),
            text_colours: Some((text.fill, text.background_hint)),
        }
    }

    pub fn of_selection(doc: &[DrawObject], selection: &Selection) -> Self {
        let mut shown = Self::default();
        for object in selection.objects().iter().filter_map(|&i| doc.get(i)) {
            shown.look_at(object);
        }
        shown
    }

    fn look_at(&mut self, object: &DrawObject) {
        match object {
            DrawObject::Path(path) => self.path = Some(PathLook::of(path)),
            DrawObject::Group(group) => group.children.iter().for_each(|c| self.look_at(c)),
            DrawObject::Text(text) => {
                self.font = Some((text.font_id, (text.font_size_x, text.font_size_y)));
                self.text_colours = Some((text.fill, text.background_hint));
            }
            DrawObject::Raw {
                object_type: TRANSFORMED_TEXT,
                payload,
                ..
            } if payload.len() >= field::TEXT_STRING => {
                let size = |at| word(payload, field::TEXT_SIZE + at) as i32;
                self.font = Some((payload[field::TEXT_FONT], (size(0), size(4))));
                self.text_colours = Some(colours(payload, field::TEXT_FILL));
            }
            DrawObject::Raw {
                object_type: TEXT_AREA,
                payload,
                ..
            } => {
                if let Some(at) = text_area_colours(payload) {
                    self.text_colours = Some(colours(payload, at));
                }
            }
            DrawObject::Raw {
                object_type: TAGGED,
                payload,
                ..
            } => {
                if let Some(object) = tagged_contents(payload) {
                    self.look_at(&object);
                }
            }
            DrawObject::Raw { .. } | DrawObject::FontTable(_) | DrawObject::Options(_) => {}
        }
    }
}

fn colours(payload: &[u8], at: usize) -> (DrawColor, DrawColor) {
    (
        DrawColor(word(payload, at)),
        DrawColor(word(payload, at + 4)),
    )
}

fn word(payload: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(payload[at..at + 4].try_into().unwrap())
}

fn put_word(payload: &mut [u8], at: usize, value: u32) {
    payload[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
