//! The numbers that say what each object in a DrawFile is.

pub(crate) const FONT_TABLE: u32 = 0;
pub(crate) const TEXT: u32 = 1;
pub(crate) const PATH: u32 = 2;
pub(crate) const SPRITE: u32 = 5;
pub(crate) const GROUP: u32 = 6;
/// An object with a tag for another program.
pub(crate) const TAGGED: u32 = 7;
pub(crate) const TEXT_AREA: u32 = 9;
/// Only inside a text area.
pub(crate) const TEXT_COLUMN: u32 = 10;
/// The settings of `!Draw`.
pub(crate) const OPTIONS: u32 = 11;
pub(crate) const TRANSFORMED_TEXT: u32 = 12;
pub(crate) const TRANSFORMED_SPRITE: u32 = 13;
pub(crate) const JPEG: u32 = 16;
/// The grid settings that `!Draw` 1.47 saves after the options.
pub(crate) const VIEW_SETTINGS: u32 = 17;
