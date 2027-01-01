//! Moving, rotating and stretching the selection, ported from `!Draw` 1.47.
//!
//! A move shifts every selected object by the same amount. For the others, the
//! handle that was dragged only decides the angle or the scale. Each selected object
//! then turns about its own centre, or stretches away from its own top left.
//! Contents of a group use the group's centre or corner.
//!
//! Coordinates are truncated exactly where `!Draw` truncates them.

use crate::drawdefs::{MAX_COORDINATE, UNITS_PER_INCH};
use crate::drawfile::{
    DrawBBox, DrawObject, PathObject, Payload, TextObject, decode_latin1, edit_tagged_contents,
    encode_latin1, pad_to_4, read_i32, tagged_contents, write_object,
};
use crate::object_type::{
    JPEG, SPRITE, TAGGED, TEXT_AREA, TEXT_COLUMN, TRANSFORMED_SPRITE, TRANSFORMED_TEXT,
};
use crate::path_entry::Coord;
use crate::selection::{Selection, can_rotate, selectable_bbox};
use crate::sprite::Sprite;
use crate::stroke;
use kurbo::{Affine, BezPath, PathEl, Point, Rect, Shape, Vec2};

/// Scale of the fixed-point numbers in a stored matrix.
const FIXED_ONE: f64 = 65536.0;
/// To the precision `!Draw` stores (`0x196fc`).
const RADIANS_PER_DEGREE: f64 = 0.017_453_292_5;
/// Smallest font size left by a stretch, a sixteenth of a point (`0x282c4`).
const MIN_FONT_SIZE: i32 = 40;
/// `!Draw` takes this from rotated path coordinates before truncating them (`0x27608`),
/// which looks like a mistake: see `docs/quirks.md`.
const PATH_BIAS: Vec2 = Vec2::new(1.0, 1.0);
/// Around several columns of a text area.
const COLUMNS_MARGIN: i32 = 9216;
/// Flattening tolerance for measuring outlines, in Draw units.
const BOUNDS_TOLERANCE: f64 = 1.0;

/// Where the fields of undecoded objects are, as offsets into their payloads.
pub(crate) mod field {
    pub const BBOX: usize = 0;
    pub const MATRIX: usize = 16;
    pub const SPRITE: usize = 16;

    pub const TEXT_FLAGS: usize = 40;
    pub const TEXT_FILL: usize = 44;
    pub const TEXT_FONT: usize = 52;
    pub const TEXT_SIZE: usize = 56;
    pub const TEXT_BASELINE: usize = 64;
    pub const TEXT_STRING: usize = 72;

    pub const TRANSFORMED_SPRITE: usize = 40;

    pub const JPEG_SIZE: usize = 16;
    pub const JPEG_MATRIX: usize = 32;
    pub const JPEG_DATA: usize = 60;

    pub const FIRST_COLUMN: usize = 16;
    pub const COLUMN_LEN: usize = 24;
}

/// How transformed text is set. `!Draw` has no menu entries for these, but draws them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TextFlags {
    /// Uses the kerning pairs of the font.
    pub kerned: bool,
    /// Each character goes to the left of the one before. The text ends at the origin.
    pub reversed: bool,
    pub underlined: bool,
}

impl TextFlags {
    /// The flags of a transformed text object (`0xd948`).
    pub(crate) fn of(payload: &[u8]) -> Self {
        let bits = read_i32(payload, field::TEXT_FLAGS);
        Self {
            kerned: bits & 1 != 0,
            reversed: bits & 2 != 0,
            underlined: bits & 4 != 0,
        }
    }
}

/// Measures text, which needs the fonts the drawing uses.
pub trait FontMetrics {
    /// Box around the inked text after `transform`, in Draw units.
    ///
    /// Text starts at the origin before it is transformed. The Font Manager transforms the
    /// upright box of each character, so the box of rotated text is bigger than its ink:
    /// see `docs/quirks.md`. An underline does not count as ink.
    ///
    /// `None` means the font is missing. `!Draw` then assumes each character is as
    /// wide as the font size.
    fn text_box(
        &self,
        font_id: u8,
        size: (i32, i32),
        transform: Affine,
        flags: TextFlags,
        text: &str,
    ) -> Option<Rect>;

    /// Height of the box that holds any character in the font, in Draw units.
    ///
    /// `!Draw` moves down this far for a new line of text. The Font Manager gives it
    /// in whole OS units, 256 Draw units each. `None` means the font is missing, and
    /// the font size is used instead.
    fn line_height(&self, _font_id: u8, _size: (i32, i32)) -> Option<i32> {
        None
    }

    /// Bottom of the same box, measured from the baseline. It is negative for most fonts.
    fn line_bottom(&self, _font_id: u8, _size: (i32, i32)) -> Option<i32> {
        None
    }

    /// Outlines of the text after `transform`, in Draw units, for Convert to path.
    ///
    /// There is one path for each character, which is empty if it has no ink. Holes are
    /// found with the even-odd rule. `None` means the font is missing.
    fn outlines(
        &self,
        _font_id: u8,
        _size: (i32, i32),
        _transform: Affine,
        _flags: TextFlags,
        _text: &str,
    ) -> Option<Vec<BezPath>> {
        None
    }

    /// The line under text with the underline flag, after `transform`.
    fn underline(
        &self,
        _font_id: u8,
        _size: (i32, i32),
        _transform: Affine,
        _flags: TextFlags,
        _text: &str,
    ) -> Option<BezPath> {
        None
    }

    /// How far text moves the caret, in Draw units. `None` means the font is missing.
    fn text_width(&self, _font_id: u8, _size: (i32, i32), _text: &str) -> Option<f64> {
        None
    }
}

/// Treats every font as missing.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoFonts;

impl FontMetrics for NoFonts {
    fn text_box(&self, _: u8, _: (i32, i32), _: Affine, _: TextFlags, _: &str) -> Option<Rect> {
        None
    }
}

/// An anticlockwise turn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rotation {
    pub sin: f64,
    pub cos: f64,
}

impl Rotation {
    pub const NONE: Self = Self { sin: 0.0, cos: 1.0 };

    fn turn(self, centre: Coord, p: Point) -> Point {
        let (cx, cy) = (f64::from(centre.0), f64::from(centre.1));
        let (dx, dy) = (p.x - cx, p.y - cy);
        Point::new(
            cx + self.cos * dx - dy * self.sin,
            cy + dy * self.cos + dx * self.sin,
        )
    }

    /// The same turn as a stored matrix (`0x272b4`).
    fn matrix(self, centre: Coord) -> [i32; 6] {
        let (cx, cy) = (f64::from(centre.0), f64::from(centre.1));
        let cos = (self.cos * FIXED_ONE) as i32;
        let sin = (self.sin * FIXED_ONE) as i32;
        [
            cos,
            sin,
            -sin,
            cos,
            (cx * (1.0 - self.cos) + cy * self.sin) as i32,
            (cy * (1.0 - self.cos) - cx * self.sin) as i32,
        ]
    }
}

/// Scale factors for a stretch. Negative ones mirror.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stretch {
    pub x: f64,
    pub y: f64,
}

impl Stretch {
    fn mirrors(self) -> bool {
        self.x < 0.0 || self.y < 0.0
    }

    fn abs(self) -> Self {
        Self {
            x: self.x.abs(),
            y: self.y.abs(),
        }
    }

    /// Scales a point, leaving `origin` where it is (`0x27b38`).
    fn scale(self, origin: Coord, p: Point) -> Point {
        Point::new(
            (1.0 - self.x) * f64::from(origin.0) + self.x * p.x,
            (1.0 - self.y) * f64::from(origin.1) + self.y * p.y,
        )
    }

    fn scale_coord(self, origin: Coord, p: Coord) -> Coord {
        truncate(self.scale(origin, point(p)))
    }

    /// The same stretch as a stored matrix (`0x27a40`).
    fn matrix(self, origin: Coord) -> [i32; 6] {
        [
            (self.x * FIXED_ONE) as i32,
            0,
            0,
            (self.y * FIXED_ONE) as i32,
            (f64::from(origin.0) * (1.0 - self.x)) as i32,
            (f64::from(origin.1) * (1.0 - self.y)) as i32,
        ]
    }
}

/// A drag of a selected object's body (`0x20c40`, `0x1ed48`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MoveDrag {
    start: Coord,
}

impl MoveDrag {
    /// Starts a drag. All pointer positions are snapped if the grid is locked, so an
    /// object that is off the grid stays off it by the same amount.
    pub fn new(pointer: Coord) -> Self {
        Self { start: pointer }
    }

    /// How far the selection has moved, for [`translate`].
    pub fn offset(&self, pointer: Coord) -> Coord {
        (pointer.0 - self.start.0, pointer.1 - self.start.1)
    }
}

/// A drag of an object's rotate handle (`0x20c68`, `0x1ed88`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RotateDrag {
    centre: Coord,
    start: Rotation,
}

impl RotateDrag {
    /// Starts a drag. Neither `pointer` nor any later position is snapped to the grid,
    /// even if it is locked (`0x17210`).
    ///
    /// Returns `None` if the object has no bounding box or its centre is at `pointer`.
    pub fn new(object: &DrawObject, pointer: Coord) -> Option<Self> {
        let centre = centre(selectable_bbox(object)?);
        let start = direction(centre, pointer)?;
        Some(Self { centre, start })
    }

    /// The turn from the start of the drag to `pointer`.
    ///
    /// Returns `None` at the centre, which has no direction.
    pub fn rotation(&self, pointer: Coord) -> Option<Rotation> {
        let now = direction(self.centre, pointer)?;
        Some(Rotation {
            sin: self.start.cos * now.sin - self.start.sin * now.cos,
            cos: self.start.cos * now.cos + self.start.sin * now.sin,
        })
    }
}

/// A drag of an object's stretch handle (`0x20c04`, `0x1ee3c`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StretchDrag {
    size: Vec2,
    start: Coord,
}

impl StretchDrag {
    /// Starts a drag. All pointer positions are snapped if the grid is locked.
    ///
    /// Returns `None` if the object has no bounding box.
    pub fn new(object: &DrawObject, pointer: Coord) -> Option<Self> {
        selectable_bbox(object).map(|bbox| Self::of_box(bbox, pointer))
    }

    /// The same for something with this box, such as a column of a text area.
    pub(crate) fn of_box(bbox: DrawBBox, pointer: Coord) -> Self {
        Self {
            size: size(bbox),
            start: pointer,
        }
    }

    pub fn stretch(&self, pointer: Coord) -> Stretch {
        let moved = point(pointer) - point(self.start);
        // Something with no width cannot be made wider.
        let ratio = |old: f64, new: f64| if old == 0.0 { 1.0 } else { new / old };
        Stretch {
            x: ratio(self.size.x, self.size.x + moved.x),
            y: ratio(self.size.y, self.size.y - moved.y),
        }
    }
}

/// A stretch would put part of the drawing beyond the largest coordinate.
#[derive(Debug, Clone, Copy, PartialEq, thiserror::Error)]
#[error("Scale factor too big for this selection (maximum is {maximum:.2})")]
pub struct TooLarge {
    /// The largest factor that fits.
    pub maximum: f64,
}

/// A number typed into the Transform menu (`0x191b4`).
///
/// Use [`TransformEntry::typed`] to read one. A scale of 0 flattens the selected objects.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TransformEntry {
    /// Degrees anticlockwise.
    Rotate(f64),
    ScaleX(f64),
    ScaleY(f64),
    /// Scales only the line widths of paths. The menu does not accept a minus sign.
    ScaleLines(f64),
    /// Scales in both directions, and line widths.
    Magnify(f64),
}

impl TransformEntry {
    /// Reads a number typed into the box for `entry`, such as `TransformEntry::ScaleX`.
    ///
    /// Returns `None` if there is no number, and then nothing should change. `!Draw` uses 0,
    /// which flattens the selection if it is a scale: see `docs/fixes.md`.
    ///
    /// As in `!Draw`, anything after the number is ignored.
    pub fn typed(entry: fn(f64) -> Self, text: &str) -> Option<Self> {
        let text = text.trim_start();
        let unsigned = text.strip_prefix('-').unwrap_or(text);
        let mut points = 0;
        let len = unsigned
            .find(|c: char| {
                points += usize::from(c == '.');
                !(c.is_ascii_digit() || c == '.' && points == 1)
            })
            .unwrap_or(unsigned.len());
        let sign = text.len() - unsigned.len();
        text[..sign + len].parse().ok().map(entry)
    }

    /// Whether a character can be typed into the box for this entry (`0x1a680`).
    pub fn accepts(&self, c: char) -> bool {
        c.is_ascii_digit() || c == '.' || c == '-' && !matches!(self, Self::ScaleLines(_))
    }

    /// Whether this kind of entry can be chosen for the selected objects (`0x19124`).
    pub fn is_available(&self, objects: &[DrawObject], selection: &Selection) -> bool {
        let mut selected = selection.objects().iter().filter_map(|&i| objects.get(i));
        match self {
            Self::Rotate(_) => selected.any(can_rotate),
            Self::ScaleLines(_) => selected.any(has_path),
            _ => selected.next().is_some(),
        }
    }
}

/// Whether an object has lines that [`scale_line_widths`] changes.
fn has_path(object: &DrawObject) -> bool {
    match object {
        DrawObject::Path(_) => true,
        DrawObject::Group(group) => group.children.iter().any(has_path),
        // `!Draw` does not change these: see `docs/fixes.md`.
        DrawObject::Raw {
            object_type: TAGGED,
            payload,
            ..
        } => tagged_contents(payload).as_ref().is_some_and(has_path),
        _ => false,
    }
}

/// Applies an entry in the Transform menu to the selected objects.
///
/// Turning by 0 and scaling by 1 do nothing at all.
pub fn transform(
    objects: &mut [DrawObject],
    selection: &Selection,
    entry: TransformEntry,
    fonts: &dyn FontMetrics,
) -> Result<(), TooLarge> {
    let (by, lines) = match entry {
        TransformEntry::Rotate(degrees) => {
            if degrees != 0.0 {
                let (sin, cos) = (degrees * RADIANS_PER_DEGREE).sin_cos();
                rotate(objects, selection, Rotation { sin, cos }, fonts);
            }
            return Ok(());
        }
        TransformEntry::ScaleX(x) => (Stretch { x, y: 1.0 }, 1.0),
        TransformEntry::ScaleY(y) => (Stretch { x: 1.0, y }, 1.0),
        TransformEntry::ScaleLines(by) => (Stretch { x: 1.0, y: 1.0 }, by),
        TransformEntry::Magnify(by) => (Stretch { x: by, y: by }, by),
    };
    let scales_shape = by != Stretch { x: 1.0, y: 1.0 };
    if scales_shape {
        check_size(objects, selection, by)?;
    }
    if lines != 1.0 {
        check_line_widths(objects, selection, lines)?;
    }
    // The shape comes first, because its origin is a corner of the box, which includes
    // the width of the line.
    if scales_shape {
        stretch(objects, selection, by, fonts)?;
    }
    if lines != 1.0 {
        for &index in selection.objects() {
            if let Some(object) = objects.get_mut(index) {
                scale_line_widths(object, lines);
                update_bbox(object, fonts);
            }
        }
    }
    Ok(())
}

/// Moves the selected objects (`0x271f0`).
///
/// `!Draw` recalculates bounding boxes afterwards. Shifting them gives the same
/// result for boxes it calculated itself, and does not need the fonts.
pub fn translate(objects: &mut [DrawObject], selection: &Selection, by: Coord) {
    for &index in selection.objects() {
        if let Some(object) = objects.get_mut(index) {
            match selection.column_of(index) {
                Some(column) => edit_column(object, column, |bbox| shift_box(bbox, by)),
                None => translate_object(object, by),
            }
        }
    }
}

/// Rotates the selected objects, each about its own centre (`0x27988`).
///
/// Text and sprites first become their transformed equivalents. System font text
/// and text areas stay upright, and only move if they are in a group.
pub fn rotate(
    objects: &mut [DrawObject],
    selection: &Selection,
    rotation: Rotation,
    fonts: &dyn FontMetrics,
) {
    for &index in selection.objects() {
        // A column would turn about its own middle and stay upright (`0x277b4`), so nothing changes.
        if let Some(object) = objects.get_mut(index)
            && selection.column_of(index).is_none()
        {
            make_transformable(object);
            rotate_object(object, rotation, None);
            update_bbox(object, fonts);
        }
    }
}

/// Stretches the selected objects, each away from its own top left (`0x2853c`).
///
/// Line widths do not change. Nothing changes if the result would be too large.
pub fn stretch(
    objects: &mut [DrawObject],
    selection: &Selection,
    stretch: Stretch,
    fonts: &dyn FontMetrics,
) -> Result<(), TooLarge> {
    check_size(objects, selection, stretch)?;
    for &index in selection.objects() {
        if let Some(object) = objects.get_mut(index) {
            if let Some(column) = selection.column_of(index) {
                edit_column(object, column, |bbox| {
                    stretch_box(bbox, stretch, (bbox.x0, bbox.y1))
                });
                continue;
            }
            if stretch.mirrors() {
                make_transformable(object);
            }
            stretch_object(object, stretch, None);
            update_bbox(object, fonts);
        }
    }
    Ok(())
}

/// Scales the whole selection's box to see if it still fits (`0x28610`).
fn check_size(
    objects: &[DrawObject],
    selection: &Selection,
    stretch: Stretch,
) -> Result<(), TooLarge> {
    if stretch.x.max(stretch.y).abs() <= 1.0 {
        return Ok(());
    }
    let boxes = selection.objects().iter();
    let Some(bounds) = union(boxes.filter_map(|&i| selection.bbox_of(objects, i))) else {
        return Ok(());
    };
    let origin = (bounds.x0, bounds.y1);
    let limit = f64::from(MAX_COORDINATE);
    let fits = [(bounds.x0, bounds.y0), (bounds.x1, bounds.y1)]
        .into_iter()
        .map(|corner| stretch.scale(origin, point(corner)))
        .all(|p| p.x.abs() <= limit && p.y.abs() <= limit);
    if fits {
        return Ok(());
    }
    // The space to the right of and above the top left corner decides the maximum.
    let room = |start: i32, size: i32| match size {
        0 => f64::from(i32::MAX),
        size => (limit - f64::from(start)) / f64::from(size),
    };
    let across = room(bounds.x0, bounds.x1 - bounds.x0);
    let up = room(bounds.y1, bounds.y1 - bounds.y0);
    Err(TooLarge {
        maximum: across.min(up).max(1.0),
    })
}

/// Checks the widest line in the selection (`0x28720`).
fn check_line_widths(
    objects: &[DrawObject],
    selection: &Selection,
    by: f64,
) -> Result<(), TooLarge> {
    fn widest(object: &DrawObject) -> i32 {
        match object {
            DrawObject::Path(path) => path.outline_width,
            DrawObject::Group(group) => group.children.iter().map(widest).max().unwrap_or(0),
            DrawObject::Raw {
                object_type: TAGGED,
                payload,
                ..
            } => tagged_contents(payload).as_ref().map_or(0, widest),
            _ => 0,
        }
    }
    let selected = selection.objects().iter().filter_map(|&i| objects.get(i));
    let widest = f64::from(selected.map(widest).max().unwrap_or(0));
    let limit = f64::from(MAX_COORDINATE);
    if (widest * by).abs() <= limit {
        Ok(())
    } else {
        Err(TooLarge {
            maximum: limit / widest,
        })
    }
}

/// Scales the line widths of a path, or of all the paths in a group (`0x27dc4`).
fn scale_line_widths(object: &mut DrawObject, by: f64) {
    match object {
        DrawObject::Path(path) => {
            path.outline_width = (f64::from(path.outline_width) * by.abs()) as i32;
        }
        DrawObject::Group(group) => {
            for child in &mut group.children {
                scale_line_widths(child, by);
            }
        }
        DrawObject::Raw {
            object_type: TAGGED,
            payload,
            ..
        } => edit_tagged_contents(payload, |object| scale_line_widths(object, by)),
        _ => {}
    }
}

/// Converts text and sprites to the object types that have a matrix (`0x23d40`).
fn make_transformable(object: &mut DrawObject) {
    match object {
        DrawObject::Text(text) if text.font_id != 0 => *object = transformed_text(text),
        DrawObject::Group(group) => group.children.iter_mut().for_each(make_transformable),
        DrawObject::Raw {
            object_type: SPRITE,
            bbox: Some(bbox),
            payload,
        } => {
            // Leave a sprite that cannot be understood as it is.
            if payload.len() >= field::SPRITE
                && let Some(matrix) = sprite_matrix(*bbox, &payload[field::SPRITE..])
            {
                let mut new = payload[..field::MATRIX].to_vec();
                new.extend(matrix.iter().flat_map(|word| word.to_le_bytes()));
                new.extend_from_slice(&payload[field::SPRITE..]);
                *object = DrawObject::Raw {
                    object_type: TRANSFORMED_SPRITE,
                    bbox: Some(*bbox),
                    payload: new.into(),
                };
            }
        }
        // `!Draw` leaves these alone (`0x27988`, `0x2853c`): see `docs/fixes.md`.
        DrawObject::Raw {
            object_type: TAGGED,
            payload,
            ..
        } => edit_tagged_contents(payload, make_transformable),
        _ => {}
    }
}

/// Inserts an identity matrix and a word of font flags after the bounding box.
fn transformed_text(text: &TextObject) -> DrawObject {
    let mut bytes = Vec::new();
    write_object(&mut bytes, &DrawObject::Text(text.clone()));
    let body = &bytes[8..];
    let one = FIXED_ONE as i32;
    let mut payload = body[..field::MATRIX].to_vec();
    payload.extend(
        [one, 0, 0, one, 0, 0, 0]
            .iter()
            .flat_map(|w| w.to_le_bytes()),
    );
    payload.extend_from_slice(&body[field::MATRIX..]);
    DrawObject::Raw {
        object_type: TRANSFORMED_TEXT,
        bbox: Some(text.bbox),
        payload: payload.into(),
    }
}

/// Matrix that draws a sprite at its natural size into `bbox`.
fn sprite_matrix(bbox: DrawBBox, sprite: &[u8]) -> Option<[i32; 6]> {
    let natural = sprite_size(sprite)?;
    let size = size(bbox);
    Some([
        (size.x * FIXED_ONE / natural.x) as i32,
        0,
        0,
        (size.y * FIXED_ONE / natural.y) as i32,
        bbox.x0,
        bbox.y0,
    ])
}

/// Size of a sprite in Draw units when its pixels are drawn one to one.
fn sprite_size(sprite: &[u8]) -> Option<Vec2> {
    Some(natural_size(&Sprite::parse(sprite).ok()?))
}

pub(crate) fn natural_size(sprite: &Sprite) -> Vec2 {
    let length =
        |pixels: usize, dpi: u32| pixels as f64 * f64::from(UNITS_PER_INCH) / f64::from(dpi);
    Vec2::new(
        length(sprite.width, sprite.mode.dpi.0),
        length(sprite.height, sprite.mode.dpi.1),
    )
}

/// Moves an object, using the functions in the table at `0x3ac60`.
pub(crate) fn translate_object(object: &mut DrawObject, by: Coord) {
    match object {
        DrawObject::Text(text) => {
            text.bbox = shift_box(text.bbox, by);
            (text.baseline_x, text.baseline_y) = shift((text.baseline_x, text.baseline_y), by);
        }
        DrawObject::Path(path) => {
            path.bbox = shift_box(path.bbox, by);
            map_points(&mut path.path, |p| p + point(by).to_vec2());
        }
        DrawObject::Group(group) => {
            group.bbox = shift_box(group.bbox, by);
            for child in &mut group.children {
                translate_object(child, by);
            }
        }
        DrawObject::Raw {
            object_type,
            bbox,
            payload,
        } => {
            // Where the object holds its position, apart from its bounding box.
            let position = match *object_type {
                SPRITE => None,
                // `!Draw` does not move these (`0x202b8`): see `docs/fixes.md`.
                TAGGED => {
                    edit_tagged_contents(payload, |object| translate_object(object, by));
                    None
                }
                TEXT_AREA => return move_text_area(payload, bbox, by),
                TRANSFORMED_TEXT if payload.len() >= field::TEXT_STRING => {
                    Some(field::TEXT_BASELINE)
                }
                TRANSFORMED_SPRITE if payload.len() >= field::TRANSFORMED_SPRITE => {
                    Some(field::MATRIX + 16)
                }
                JPEG if payload.len() >= field::JPEG_DATA => Some(field::JPEG_MATRIX + 16),
                _ => return,
            };
            if let Some(at) = position {
                let moved = shift(read_coord(payload, at), by);
                write_coord(payload, at, moved);
            }
            if let Some(old) = *bbox {
                set_bbox(payload, bbox, shift_box(old, by));
            }
        }
        DrawObject::FontTable(_) | DrawObject::Options(_) => {}
    }
}

/// Rotates about `centre`, or the object's own centre (`0x27354`).
fn rotate_object(object: &mut DrawObject, rotation: Rotation, about: Option<Coord>) {
    let Some(bbox) = selectable_bbox(object) else {
        return;
    };
    let centre = about.unwrap_or_else(|| centre(bbox));
    // Something that stays upright moves with its own middle.
    let middle = bbox.to_kurbo_rect().center();
    let turned = rotation.turn(centre, middle);

    match object {
        DrawObject::Text(text) => {
            let baseline = Point::new(text.baseline_x.into(), text.baseline_y.into());
            (text.baseline_x, text.baseline_y) = truncate(turned - (middle - baseline));
        }
        DrawObject::Path(path) => {
            map_points(&mut path.path, |p| rotation.turn(centre, p) - PATH_BIAS)
        }
        DrawObject::Group(group) => {
            for child in &mut group.children {
                rotate_object(child, rotation, Some(centre));
            }
        }
        DrawObject::Raw {
            object_type,
            bbox: stored,
            payload,
        } => match *object_type {
            TAGGED => edit_tagged_contents(payload, |object| {
                rotate_object(object, rotation, Some(centre));
            }),
            SPRITE => {
                let corner = truncate(turned - size(bbox) / 2.0);
                set_bbox(payload, stored, place(corner, size(bbox)));
            }
            TEXT_AREA => {
                let moved = truncate((turned - middle).to_point());
                move_text_area(payload, stored, moved);
            }
            TRANSFORMED_TEXT if payload.len() >= field::TEXT_STRING => {
                let baseline = point(read_coord(payload, field::TEXT_BASELINE));
                let baseline = truncate(rotation.turn(centre, baseline));
                write_coord(payload, field::TEXT_BASELINE, baseline);
                apply_matrix(payload, field::MATRIX, rotation.matrix(centre));
                // The baseline holds the position, so the matrix must not move it.
                write_coord(payload, field::MATRIX + 16, (0, 0));
            }
            TRANSFORMED_SPRITE if payload.len() >= field::TRANSFORMED_SPRITE => {
                apply_matrix(payload, field::MATRIX, rotation.matrix(centre));
            }
            JPEG if payload.len() >= field::JPEG_DATA => {
                apply_matrix(payload, field::JPEG_MATRIX, rotation.matrix(centre));
            }
            _ => {}
        },
        DrawObject::FontTable(_) | DrawObject::Options(_) => {}
    }
}

/// Stretches away from `about`, or the object's own top left (`0x27ab4`).
fn stretch_object(object: &mut DrawObject, stretch: Stretch, about: Option<Coord>) {
    let Some(bbox) = selectable_bbox(object) else {
        return;
    };
    let origin = about.unwrap_or((bbox.x0, bbox.y1));

    match object {
        DrawObject::Text(text) => stretch_text(text, stretch, origin),
        DrawObject::Path(path) => {
            map_points(&mut path.path, |p| stretch.scale(origin, p));
        }
        DrawObject::Group(group) => {
            for child in &mut group.children {
                stretch_object(child, stretch, Some(origin));
            }
        }
        DrawObject::Raw {
            object_type,
            bbox: stored,
            payload,
        } => match *object_type {
            TAGGED => edit_tagged_contents(payload, |object| {
                stretch_object(object, stretch, Some(origin));
            }),
            SPRITE => set_bbox(payload, stored, stretch_sprite_box(bbox, stretch, origin)),
            TEXT_AREA => stretch_text_area(payload, stored, stretch, origin),
            TRANSFORMED_TEXT if payload.len() >= field::TEXT_STRING => {
                stretch_transformed_text(payload, stretch, origin);
            }
            TRANSFORMED_SPRITE if payload.len() >= field::TRANSFORMED_SPRITE => {
                apply_matrix(payload, field::MATRIX, stretch.matrix(origin));
            }
            JPEG if payload.len() >= field::JPEG_DATA => {
                apply_matrix(payload, field::JPEG_MATRIX, stretch.matrix(origin));
            }
            _ => {}
        },
        DrawObject::FontTable(_) | DrawObject::Options(_) => {}
    }
}

/// Text that is still a plain text object never mirrors; only its box does (`0x27c98`).
fn stretch_text(text: &mut TextObject, stretch: Stretch, origin: Coord) {
    let bbox = text.bbox;
    if stretch.x < 0.0 {
        text.baseline_x -= bbox.x1 + bbox.x0 - 2 * origin.0;
    }
    if stretch.y < 0.0 {
        text.baseline_y -= bbox.y1 + bbox.y0 - 2 * origin.1;
    }
    let stretch = stretch.abs();
    text.font_size_x = (f64::from(text.font_size_x) * stretch.x) as i32;
    text.font_size_y = (f64::from(text.font_size_y) * stretch.y) as i32;
    (text.baseline_x, text.baseline_y) =
        stretch.scale_coord(origin, (text.baseline_x, text.baseline_y));
}

/// Moves the change of size into the font size, and leaves the rest in the matrix (`0x281b0`).
fn stretch_transformed_text(payload: &mut [u8], stretch: Stretch, origin: Coord) {
    let Stretch { x: sx, y: sy } = stretch;
    let matrix = read_matrix(payload, field::MATRIX);
    let [a, b, c, d] = [0, 1, 2, 3].map(|i| f64::from(matrix[i]) / FIXED_ONE);

    let mut along = ((sx * a).powi(2) + (sy * b).powi(2)).sqrt();
    let mut across = if along == 0.0 {
        0.0
    } else {
        ((c * c + d * d).sqrt() * sx * sy * (a * d - b * c) / along).abs()
    };
    let (size_x, size_y) = read_coord(payload, field::TEXT_SIZE);
    let size_x = scale_font_size(size_x, &mut along);
    let size_y = scale_font_size(size_y, &mut across);
    write_coord(payload, field::TEXT_SIZE, (size_x, size_y));

    let baseline = read_coord(payload, field::TEXT_BASELINE);
    let baseline = stretch.scale_coord(origin, baseline);
    write_coord(payload, field::TEXT_BASELINE, baseline);

    for (index, scale, length) in [
        (0, sx, along),
        (1, sy, along),
        (2, sx, across),
        (3, sy, across),
    ] {
        let value = (f64::from(matrix[index]) * scale / length) as i32;
        write_i32_at(payload, field::MATRIX + index * 4, value);
    }
}

/// Below the minimum size, the scale is left to the matrix instead.
fn scale_font_size(size: i32, scale: &mut f64) -> i32 {
    let scaled = (f64::from(size) * *scale) as i32;
    if scaled < MIN_FONT_SIZE {
        *scale = 1.0;
    }
    scaled.max(MIN_FONT_SIZE)
}

/// The opposite corner is worked out from the size, so rounding can move it (`0x27f30`).
///
/// Only a sprite that could not be converted gets here mirrored. Its box moves, but
/// `!Draw` would also flip the image.
fn stretch_sprite_box(bbox: DrawBBox, stretch: Stretch, origin: Coord) -> DrawBBox {
    let mut corner = (bbox.x0, bbox.y0);
    if stretch.x < 0.0 {
        corner.0 = 2 * origin.0 - bbox.x1;
    }
    if stretch.y < 0.0 {
        corner.1 = 2 * origin.1 - bbox.y1;
    }
    let stretch = stretch.abs();
    let size = size(bbox);
    place(
        stretch.scale_coord(origin, corner),
        Vec2::new(size.x * stretch.x, size.y * stretch.y),
    )
}

/// Moves a text area and all its columns (`0x27060`).
fn move_text_area(payload: &mut Payload, stored: &mut Option<DrawBBox>, by: Coord) {
    for column in columns(payload) {
        let bbox = shift_box(read_box(payload, column), by);
        write_box(payload, column, bbox);
    }
    if let Some(bbox) = *stored {
        set_bbox(payload, stored, shift_box(bbox, by));
    }
}

/// Stretches a text area, unless it has several columns (`0x28104`).
fn stretch_text_area(
    payload: &mut Payload,
    stored: &mut Option<DrawBBox>,
    stretch: Stretch,
    origin: Coord,
) {
    let [column] = columns(payload)[..] else {
        return;
    };
    let bbox = stretch_box(read_box(payload, column), stretch, origin);
    write_box(payload, column, bbox);
    set_bbox(payload, stored, bbox);
}

/// Stretches the box of a column (`0x28034`).
fn stretch_box(bbox: DrawBBox, stretch: Stretch, origin: Coord) -> DrawBBox {
    let size = size(bbox);
    let (x, y) = stretch.scale_coord(origin, (bbox.x0, bbox.y0));
    let (width, height) = ((size.x * stretch.x) as i32, (size.y * stretch.y) as i32);
    DrawBBox {
        x0: x.min(x + width),
        y0: y.min(y + height),
        x1: x.max(x + width),
        y1: y.max(y + height),
    }
}

/// Changes the box of one column of a text area, then that of the area (`0x27014`, `0x28158`).
fn edit_column(object: &mut DrawObject, column: usize, edit: impl FnOnce(DrawBBox) -> DrawBBox) {
    let DrawObject::Raw {
        object_type: TEXT_AREA,
        bbox,
        payload,
    } = object
    else {
        return;
    };
    let columns = columns(payload);
    if let Some(&at) = columns.get(column) {
        let edited = edit(read_box(payload, at));
        write_box(payload, at, edited);
        let boxes = columns.iter().map(|&at| read_box(payload, at));
        if let Some(around) = area_box(boxes) {
            set_bbox(payload, bbox, around);
        }
    }
}

/// The box of a text area with these columns, which is larger if there are several (`0x26aac`).
pub(crate) fn area_box(columns: impl ExactSizeIterator<Item = DrawBBox>) -> Option<DrawBBox> {
    let margin = if columns.len() > 1 { COLUMNS_MARGIN } else { 0 };
    union(columns).map(|bbox| DrawBBox {
        x0: bbox.x0.saturating_sub(margin),
        y0: bbox.y0.saturating_sub(margin),
        x1: bbox.x1.saturating_add(margin),
        y1: bbox.y1.saturating_add(margin),
    })
}

/// Offset of a text area's text colour, which its background colour follows (`0x24350`).
///
/// `None` if the text area is cut short.
pub(crate) fn text_area_colours(payload: &[u8]) -> Option<usize> {
    let columns_end = field::FIRST_COLUMN + columns(payload).len() * field::COLUMN_LEN;
    // A zero and two reserved words come first.
    let colours = columns_end + 12;
    (payload.len() >= colours + 8).then_some(colours)
}

/// Offsets of the bounding boxes of a text area's columns.
pub(crate) fn columns(payload: &[u8]) -> Vec<usize> {
    (field::FIRST_COLUMN..)
        .step_by(field::COLUMN_LEN)
        .take_while(|&at| {
            payload.len() >= at + field::COLUMN_LEN && read_i32(payload, at) == TEXT_COLUMN as i32
        })
        .map(|at| at + 8)
        .collect()
}

/// Changes the string of a text or transformed text object (`0x22508`).
///
/// Returns false, changing nothing, for any other object.
pub(crate) fn replace_text(object: &mut DrawObject, new: &str, fonts: &dyn FontMetrics) -> bool {
    match object {
        DrawObject::Text(text) => text.text = new.to_owned(),
        DrawObject::Raw {
            object_type: TRANSFORMED_TEXT,
            payload,
            ..
        } if payload.len() >= field::TEXT_STRING => {
            payload.truncate(field::TEXT_STRING);
            encode_latin1(payload, new);
            payload.push(0);
            pad_to_4(payload);
        }
        _ => return false,
    }
    update_bbox(object, fonts);
    true
}

/// Recalculates bounding boxes after a change (`0x1e478`).
pub(crate) fn update_bbox(object: &mut DrawObject, fonts: &dyn FontMetrics) {
    match object {
        DrawObject::Text(text) => text.bbox = text_bbox(text, fonts),
        DrawObject::Path(path) => path.bbox = path_bbox(path),
        DrawObject::Group(group) => {
            for child in &mut group.children {
                update_bbox(child, fonts);
            }
            if let Some(bbox) = union(group.children.iter().filter_map(selectable_bbox)) {
                group.bbox = bbox;
            }
        }
        DrawObject::Raw {
            object_type,
            bbox,
            payload,
        } => {
            let new = match *object_type {
                TAGGED => {
                    edit_tagged_contents(payload, |object| update_bbox(object, fonts));
                    tagged_contents(payload).as_ref().and_then(selectable_bbox)
                }
                TRANSFORMED_TEXT if payload.len() >= field::TEXT_STRING => {
                    Some(transformed_text_bbox(payload, fonts))
                }
                TRANSFORMED_SPRITE if payload.len() >= field::TRANSFORMED_SPRITE => {
                    sprite_size(&payload[field::TRANSFORMED_SPRITE..]).map(|size| {
                        let matrix = read_matrix(payload, field::MATRIX);
                        transformed_box(
                            Rect::from_origin_size(Point::ORIGIN, size.to_size()),
                            matrix,
                        )
                    })
                }
                JPEG if payload.len() >= field::JPEG_DATA => {
                    let size = point(read_coord(payload, field::JPEG_SIZE));
                    let matrix = read_matrix(payload, field::JPEG_MATRIX);
                    Some(transformed_box(
                        Rect::from_points(Point::ORIGIN, size),
                        matrix,
                    ))
                }
                _ => None,
            };
            if let Some(new) = new {
                set_bbox(payload, bbox, new);
            }
        }
        DrawObject::FontTable(_) | DrawObject::Options(_) => {}
    }
}

/// Bounds of a path, including its line with the dashes and caps (`0x1de2c`).
pub(crate) fn path_bbox(path: &PathObject) -> DrawBBox {
    let width = path.outline_width.into();
    let outline = stroke::outline(&path.path, &path.style, width, BOUNDS_TOLERANCE);
    // The path's own box stands in if there was nothing to stroke.
    nearest_box(if outline.is_empty() {
        path.path.bounding_box()
    } else {
        outline.bounding_box()
    })
}

/// Bounds of a text object (`0x1dc8c`).
pub(crate) fn text_bbox(text: &TextObject, fonts: &dyn FontMetrics) -> DrawBBox {
    let size = (text.font_size_x, text.font_size_y);
    let (x, y) = (text.baseline_x, text.baseline_y);
    if text.font_id != 0
        && let Some(ink) = fonts.text_box(
            text.font_id,
            size,
            Affine::translate(point((x, y)).to_vec2()),
            TextFlags::default(),
            &text.text,
        )
    {
        return nearest_box(ink);
    }
    let length = text.text.chars().count() as f64;
    let y1 = y.saturating_add((f64::from(size.1) * 7.0 / 8.0) as i32);
    DrawBBox {
        x0: x,
        y0: y1.saturating_sub(size.1),
        x1: x.saturating_add((length * f64::from(size.0)) as i32),
        y1,
    }
}

/// Matrix of a transformed text object, with its baseline added.
pub(crate) fn text_matrix(payload: &[u8]) -> [i32; 6] {
    let mut matrix = read_matrix(payload, field::MATRIX);
    let baseline = read_coord(payload, field::TEXT_BASELINE);
    // Only a damaged file has numbers that are too large for this.
    matrix[4] = matrix[4].wrapping_add(baseline.0);
    matrix[5] = matrix[5].wrapping_add(baseline.1);
    matrix
}

/// The string of a transformed text object, as stored.
pub(crate) fn text_string(payload: &[u8]) -> &[u8] {
    let string = &payload[field::TEXT_STRING..];
    string.split(|&b| b == 0).next().unwrap_or(string)
}

/// Bounds of a transformed text object (`0x1e148`).
fn transformed_text_bbox(payload: &[u8], fonts: &dyn FontMetrics) -> DrawBBox {
    let mut matrix = text_matrix(payload);
    let size = read_coord(payload, field::TEXT_SIZE);
    let string = text_string(payload);
    let text = decode_latin1(string);
    let font_id = payload[field::TEXT_FONT];
    if let Some(ink) = fonts.text_box(font_id, size, affine(matrix), TextFlags::of(payload), &text)
    {
        return nearest_box(ink);
    }
    let length = string.len() as f64 * f64::from(size.0);
    let eighth = size.1 / 8;
    // `!Draw` allows for the descenders twice here (`0x1dfd0`).
    matrix[5] = matrix[5].wrapping_sub(eighth);
    let cell = Rect::new(
        0.0,
        (-eighth).into(),
        length,
        (f64::from(size.1) * 7.0 / 8.0).trunc(),
    );
    transformed_box(cell, matrix)
}

/// Bounds of a transformed rectangle, with truncated corners (`0x1df3c`).
fn transformed_box(rect: Rect, matrix: [i32; 6]) -> DrawBBox {
    let affine = affine(matrix);
    let corners = [
        (rect.x0, rect.y0),
        (rect.x1, rect.y0),
        (rect.x1, rect.y1),
        (rect.x0, rect.y1),
    ]
    .map(|corner| truncate(affine * Point::from(corner)));
    let (xs, ys) = (corners.map(|c| c.0), corners.map(|c| c.1));
    DrawBBox {
        x0: xs.into_iter().min().unwrap_or_default(),
        y0: ys.into_iter().min().unwrap_or_default(),
        x1: xs.into_iter().max().unwrap_or_default(),
        y1: ys.into_iter().max().unwrap_or_default(),
    }
}

/// Applies `outer` after the matrix stored at `offset` (`0x26cc8`).
fn apply_matrix(payload: &mut [u8], offset: usize, outer: [i32; 6]) {
    let product = affine(outer) * affine(read_matrix(payload, offset));
    for (index, value) in product.as_coeffs().into_iter().enumerate() {
        let scale = if index < 4 { FIXED_ONE } else { 1.0 };
        write_i32_at(payload, offset + index * 4, (value * scale) as i32);
    }
}

/// Converts a stored matrix; its translation is in whole Draw units.
pub(crate) fn affine(matrix: [i32; 6]) -> Affine {
    let [a, b, c, d] = [0, 1, 2, 3].map(|i| f64::from(matrix[i]) / FIXED_ONE);
    Affine::new([a, b, c, d, matrix[4].into(), matrix[5].into()])
}

fn map_points(path: &mut BezPath, map: impl Fn(Point) -> Point) {
    let map = |p| point(truncate(map(p)));
    for element in path.elements_mut() {
        *element = match *element {
            PathEl::MoveTo(p) => PathEl::MoveTo(map(p)),
            PathEl::LineTo(p) => PathEl::LineTo(map(p)),
            PathEl::QuadTo(c, p) => PathEl::QuadTo(map(c), map(p)),
            PathEl::CurveTo(c1, c2, p) => PathEl::CurveTo(map(c1), map(c2), map(p)),
            PathEl::ClosePath => PathEl::ClosePath,
        };
    }
}

fn direction(centre: Coord, pointer: Coord) -> Option<Rotation> {
    let offset = point(pointer) - point(centre);
    let length = (offset.x * offset.x + offset.y * offset.y).sqrt();
    (length > 0.0).then(|| Rotation {
        sin: offset.y / length,
        cos: offset.x / length,
    })
}

fn centre(bbox: DrawBBox) -> Coord {
    truncate(bbox.to_kurbo_rect().center())
}

fn size(bbox: DrawBBox) -> Vec2 {
    bbox.to_kurbo_rect().size().to_vec2()
}

fn shift((x, y): Coord, by: Coord) -> Coord {
    (x.saturating_add(by.0), y.saturating_add(by.1))
}

fn shift_box(bbox: DrawBBox, by: Coord) -> DrawBBox {
    let ((x0, y0), (x1, y1)) = (shift((bbox.x0, bbox.y0), by), shift((bbox.x1, bbox.y1), by));
    DrawBBox { x0, y0, x1, y1 }
}

/// A box with its bottom left at `corner`.
fn place((x, y): Coord, size: Vec2) -> DrawBBox {
    DrawBBox {
        x0: x,
        y0: y,
        x1: (f64::from(x) + size.x) as i32,
        y1: (f64::from(y) + size.y) as i32,
    }
}

pub(crate) fn union(boxes: impl Iterator<Item = DrawBBox>) -> Option<DrawBBox> {
    boxes.reduce(|a, b| DrawBBox {
        x0: a.x0.min(b.x0),
        y0: a.y0.min(b.y0),
        x1: a.x1.max(b.x1),
        y1: a.y1.max(b.y1),
    })
}

fn nearest_box(rect: Rect) -> DrawBBox {
    DrawBBox {
        x0: rect.x0.round() as i32,
        y0: rect.y0.round() as i32,
        x1: rect.x1.round() as i32,
        y1: rect.y1.round() as i32,
    }
}

pub(crate) fn point((x, y): Coord) -> Point {
    Point::new(x.into(), y.into())
}

fn truncate(p: Point) -> Coord {
    (p.x as i32, p.y as i32)
}

/// The box is in the contents too, so this is the only way to change it.
fn set_bbox(payload: &mut Payload, stored: &mut Option<DrawBBox>, bbox: DrawBBox) {
    // Writing the same box would copy contents that are shared.
    if payload.len() >= field::BBOX + 16
        && (*stored != Some(bbox) || read_box(payload, field::BBOX) != bbox)
    {
        write_box(payload, field::BBOX, bbox);
        *stored = Some(bbox);
    }
}

pub(crate) fn read_box(payload: &[u8], offset: usize) -> DrawBBox {
    let ((x0, y0), (x1, y1)) = (read_coord(payload, offset), read_coord(payload, offset + 8));
    DrawBBox { x0, y0, x1, y1 }
}

fn write_box(payload: &mut [u8], offset: usize, bbox: DrawBBox) {
    write_coord(payload, offset, (bbox.x0, bbox.y0));
    write_coord(payload, offset + 8, (bbox.x1, bbox.y1));
}

pub(crate) fn read_matrix(payload: &[u8], offset: usize) -> [i32; 6] {
    std::array::from_fn(|i| read_i32(payload, offset + i * 4))
}

pub(crate) fn read_coord(payload: &[u8], offset: usize) -> Coord {
    (read_i32(payload, offset), read_i32(payload, offset + 4))
}

fn write_coord(payload: &mut [u8], offset: usize, (x, y): Coord) {
    write_i32_at(payload, offset, x);
    write_i32_at(payload, offset + 4, y);
}

fn write_i32_at(payload: &mut [u8], offset: usize, value: i32) {
    payload[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}
