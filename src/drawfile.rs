//! Acorn RISC OS DrawFile (filetype `0xAFF`) binary parser, data model, and serializer.
//!
//! Coordinates in DrawFiles are signed 32-bit integers in **Draw units**:
//! - 1 point = 640 Draw units
//! - 1 inch  = 72 * 640 = 46,080 Draw units (180 OS units * 256)
//! - Origin `(0, 0)` is bottom-left (Y increases upwards).

use kurbo::{BezPath, PathEl, Point, QuadBez, Rect};
use thiserror::Error;

/// Draw units per typographic point (1/72 inch).
pub const DRAW_UNITS_PER_POINT: f64 = 640.0;
/// Draw units per RISC OS screen OS unit (1/180 inch).
pub const DRAW_UNITS_PER_OS_UNIT: f64 = 256.0;

pub const DRAW_FILE_MAGIC: &[u8; 4] = b"Draw";
pub const DRAW_MAJOR_VERSION: u32 = 201;

/// Object type of the grid settings that `!Draw` 1.47 saves after the options.
pub(crate) const VIEW_SETTINGS: u32 = 17;
/// Object type of an object with a tag for another program.
pub(crate) const TAGGED: u32 = 7;
/// Where the object is in a tagged object, after the box and the tag.
const TAGGED_CONTENTS: usize = 20;
/// Groups and tagged objects are handled recursively, so a damaged file could otherwise use up
/// the stack.
const MAX_GROUP_DEPTH: usize = 100;

#[derive(Debug, Error)]
pub enum DrawError {
    #[error("file too short ({0} bytes) for DrawFile header (40 bytes)")]
    HeaderTooShort(usize),
    #[error("invalid DrawFile magic {0:?} (expected b\"Draw\")")]
    InvalidMagic([u8; 4]),
    #[error("unsupported major version {0} (expected <= {DRAW_MAJOR_VERSION})")]
    UnsupportedMajorVersion(u32),
    #[error("truncated object at byte offset {offset}: needed {needed} bytes, left {available}")]
    TruncatedObject {
        offset: usize,
        needed: usize,
        available: usize,
    },
    #[error("invalid object size {size} at offset {offset} (must be >= 8 and 4-byte aligned)")]
    InvalidObjectSize { offset: usize, size: usize },
    #[error("malformed path stream at offset {offset}: unknown tag {tag}")]
    InvalidPathTag { offset: usize, tag: u32 },
    #[error("path at offset {offset} does not start with a move")]
    PathWithoutMove { offset: usize },
    #[error("group at offset {offset} is inside more than {MAX_GROUP_DEPTH} others")]
    GroupsTooDeep { offset: usize },
}

/// RISC OS ColourTrans word (`0xBBGGRR00`, or `0xFFFFFFFF` for transparent).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrawColor(pub u32);

impl DrawColor {
    pub const TRANSPARENT: Self = Self(0xFFFF_FFFF);
    pub const BLACK: Self = Self(0x0000_0000);
    pub const WHITE: Self = Self(0xFFFF_FF00);

    pub const fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Self(((b as u32) << 24) | ((g as u32) << 16) | ((r as u32) << 8))
    }

    pub const fn is_transparent(self) -> bool {
        self.0 == 0xFFFF_FFFF
    }

    pub const fn to_rgba8(self) -> Option<[u8; 4]> {
        if self.is_transparent() {
            None
        } else {
            let r = ((self.0 >> 8) & 0xFF) as u8;
            let g = ((self.0 >> 16) & 0xFF) as u8;
            let b = ((self.0 >> 24) & 0xFF) as u8;
            Some([r, g, b, 255])
        }
    }
}

/// Axis-aligned bounding box in signed 32-bit Draw units (`x0, y0` bottom-left, `x1, y1` top-right).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrawBBox {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl DrawBBox {
    pub fn to_kurbo_rect(self) -> Rect {
        Rect::new(
            self.x0 as f64,
            self.y0 as f64,
            self.x1 as f64,
            self.y1 as f64,
        )
    }

    pub fn from_kurbo_rect(r: Rect) -> Self {
        Self {
            x0: r.x0.floor() as i32,
            y0: r.y0.floor() as i32,
            x1: r.x1.ceil() as i32,
            y1: r.y1.ceil() as i32,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindingRule {
    NonZero,
    EvenOdd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinStyle {
    Mitred,
    Round,
    Bevelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapStyle {
    Butt,
    Round,
    Square,
    Triangle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DashPattern {
    pub offset: i32,
    pub elements: Vec<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathStyle {
    pub join: JoinStyle,
    pub end_cap: CapStyle,
    pub start_cap: CapStyle,
    pub winding: WindingRule,
    /// Size of triangle caps, in sixteenths of the line width.
    pub cap_width: u8,
    pub cap_length: u8,
    pub dash: Option<DashPattern>,
}

impl Default for PathStyle {
    fn default() -> Self {
        Self {
            join: JoinStyle::Mitred,
            end_cap: CapStyle::Butt,
            start_cap: CapStyle::Butt,
            winding: WindingRule::NonZero,
            cap_width: 0,
            cap_length: 0,
            dash: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PathObject {
    pub bbox: DrawBBox,
    pub fill: DrawColor,
    pub outline: DrawColor,
    pub outline_width: i32,
    pub style: PathStyle,
    /// Vector path geometry in Draw units, backed directly by `kurbo::BezPath`.
    pub path: BezPath,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontEntry {
    pub id: u8,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextObject {
    pub bbox: DrawBBox,
    pub fill: DrawColor,
    pub background_hint: DrawColor,
    pub font_id: u8,
    pub font_size_x: i32,
    pub font_size_y: i32,
    pub baseline_x: i32,
    pub baseline_y: i32,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GroupObject {
    pub bbox: DrawBBox,
    pub name: [u8; 12],
    pub children: Vec<DrawObject>,
}

impl GroupObject {
    /// Name of a new group: spaces, which `!Draw` never shows (`0x3ab94`).
    pub const UNNAMED: [u8; 12] = [b' '; 12];
}

/// `!Draw` view and tool settings saved with a document (object type 11).
///
/// Flag words keep their raw values so that files round-trip unchanged.
#[derive(Debug, Clone, PartialEq)]
pub struct OptionsObject {
    /// Always zero in files written by `!Draw`; not part of the document bounds.
    pub bbox: DrawBBox,
    /// `(n + 1) << 8` for paper size An, so 0x500 is A4.
    pub paper_size: u32,
    /// Bit 0 shows the limits, bit 4 is landscape, bit 8 uses printer margins.
    pub paper_options: u32,
    /// Major grid spacing in inches or centimetres.
    pub grid_spacing: f64,
    pub grid_divisions: u32,
    pub grid_isometric: u32,
    pub grid_auto_adjust: u32,
    pub grid_shown: u32,
    pub grid_locked: u32,
    /// 0 for inches, 1 for centimetres.
    pub grid_centimetres: u32,
    pub zoom_multiplier: u32,
    pub zoom_divider: u32,
    pub zoom_locked: u32,
    pub toolbox_shown: u32,
    /// One bit per tool, from bit 0 (line) to bit 7 (select).
    pub entry_mode: u32,
    pub undo_buffer_bytes: u32,
}

impl OptionsObject {
    /// Body length after the type and size words; the object is always 88 bytes.
    const BODY_LEN: usize = 80;
}

impl Default for OptionsObject {
    /// `!Draw`'s built-in defaults, used when there is no Choices file (`0x39d60`).
    fn default() -> Self {
        Self {
            bbox: DrawBBox {
                x0: 0,
                y0: 0,
                x1: 0,
                y1: 0,
            },
            paper_size: 0x500,
            paper_options: 0,
            grid_spacing: 1.0,
            grid_divisions: 2,
            grid_isometric: 0,
            grid_auto_adjust: 0,
            grid_shown: 0,
            grid_locked: 0,
            grid_centimetres: 1,
            zoom_multiplier: 1,
            zoom_divider: 1,
            zoom_locked: 0,
            toolbox_shown: 1,
            entry_mode: 1 << 1,
            undo_buffer_bytes: 8192,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum DrawObject {
    FontTable(Vec<FontEntry>),
    Text(TextObject),
    Path(PathObject),
    Group(GroupObject),
    Options(OptionsObject),
    /// Preserves raw payload bytes for object types not yet decoded in detail (e.g. Sprite=5)
    /// so round-trip serialization stays lossless across stages.
    Raw {
        object_type: u32,
        bbox: Option<DrawBBox>,
        payload: Vec<u8>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct DrawDocument {
    pub major_version: u32,
    pub minor_version: u32,
    pub creator: [u8; 12],
    pub bbox: DrawBBox,
    pub objects: Vec<DrawObject>,
}

impl DrawDocument {
    pub fn parse(bytes: &[u8]) -> Result<Self, DrawError> {
        if bytes.len() < 40 {
            return Err(DrawError::HeaderTooShort(bytes.len()));
        }
        let magic: [u8; 4] = bytes[0..4].try_into().unwrap();
        if &magic != DRAW_FILE_MAGIC {
            return Err(DrawError::InvalidMagic(magic));
        }
        let major_version = read_u32(bytes, 4);
        if major_version > DRAW_MAJOR_VERSION {
            return Err(DrawError::UnsupportedMajorVersion(major_version));
        }
        let minor_version = read_u32(bytes, 8);
        let creator: [u8; 12] = bytes[12..24].try_into().unwrap();
        let bbox = read_bbox(bytes, 24);

        let objects = parse_object_sequence(bytes, 40, bytes.len(), 0)?;
        Ok(Self {
            major_version,
            minor_version,
            creator,
            bbox,
            objects,
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(256);
        out.extend_from_slice(DRAW_FILE_MAGIC);
        write_u32(&mut out, self.major_version);
        write_u32(&mut out, self.minor_version);
        out.extend_from_slice(&self.creator);
        write_bbox(&mut out, self.bbox);
        for obj in &self.objects {
            write_object(&mut out, obj);
        }
        out
    }

    /// Computes a union bounding box across all drawable objects in Draw units.
    pub fn drawable_bounds(&self) -> Option<Rect> {
        let mut acc: Option<Rect> = None;
        for obj in &self.objects {
            let rect = match obj {
                DrawObject::Path(p) => Some(p.bbox.to_kurbo_rect()),
                DrawObject::Text(t) => Some(t.bbox.to_kurbo_rect()),
                DrawObject::Group(g) => Some(g.bbox.to_kurbo_rect()),
                DrawObject::Raw { bbox: Some(b), .. } => Some(b.to_kurbo_rect()),
                _ => None,
            };
            if let Some(r) = rect {
                acc = Some(match acc {
                    Some(prev) => prev.union(r),
                    None => r,
                });
            }
        }
        acc
    }
}

fn parse_object_sequence(
    bytes: &[u8],
    mut offset: usize,
    end: usize,
    depth: usize,
) -> Result<Vec<DrawObject>, DrawError> {
    let mut objects = Vec::new();
    while offset < end {
        if end - offset < 8 {
            return Err(DrawError::TruncatedObject {
                offset,
                needed: 8,
                available: end - offset,
            });
        }
        let object_type = read_u32(bytes, offset);
        let size = read_u32(bytes, offset + 4) as usize;
        if size < 8 || !size.is_multiple_of(4) {
            return Err(DrawError::InvalidObjectSize { offset, size });
        }
        if end - offset < size {
            return Err(DrawError::TruncatedObject {
                offset,
                needed: size,
                available: end - offset,
            });
        }
        let body = &bytes[offset + 8..offset + size];
        let obj = parse_single_object(object_type, body, offset, depth)?;
        objects.push(obj);
        offset += size;
    }
    Ok(objects)
}

fn parse_single_object(
    object_type: u32,
    body: &[u8],
    obj_offset: usize,
    depth: usize,
) -> Result<DrawObject, DrawError> {
    match object_type {
        // 0: Font Table (no bbox)
        0 => {
            let mut entries = Vec::new();
            let mut i = 0;
            while i < body.len() {
                let id = body[i];
                if id == 0 {
                    break;
                }
                i += 1;
                let start = i;
                while i < body.len() && body[i] != 0 {
                    i += 1;
                }
                let name = decode_latin1(&body[start..i]);
                if i < body.len() {
                    i += 1; // skip NUL terminator
                }
                entries.push(FontEntry { id, name });
            }
            Ok(DrawObject::FontTable(entries))
        }
        // 1: Text object
        1 if body.len() >= 44 => {
            let bbox = read_bbox(body, 0);
            let fill = DrawColor(read_u32(body, 16));
            let background_hint = DrawColor(read_u32(body, 20));
            let font_id = (read_u32(body, 24) & 0xFF) as u8;
            let font_size_x = read_i32(body, 28);
            let font_size_y = read_i32(body, 32);
            let baseline_x = read_i32(body, 36);
            let baseline_y = read_i32(body, 40);
            let raw_str = &body[44..];
            let nul_pos = raw_str
                .iter()
                .position(|&b| b == 0)
                .unwrap_or(raw_str.len());
            let text = decode_latin1(&raw_str[..nul_pos]);
            Ok(DrawObject::Text(TextObject {
                bbox,
                fill,
                background_hint,
                font_id,
                font_size_x,
                font_size_y,
                baseline_x,
                baseline_y,
                text,
            }))
        }
        // 2: Path object
        2 if body.len() >= 32 => {
            let bbox = read_bbox(body, 0);
            let fill = DrawColor(read_u32(body, 16));
            let outline = DrawColor(read_u32(body, 20));
            let outline_width = read_i32(body, 24);
            let style_word = read_u32(body, 28);

            let join = match style_word & 0b11 {
                1 => JoinStyle::Round,
                2 => JoinStyle::Bevelled,
                _ => JoinStyle::Mitred,
            };
            let end_cap = decode_cap((style_word >> 2) & 0b11);
            let start_cap = decode_cap((style_word >> 4) & 0b11);
            let winding = if (style_word & (1 << 6)) != 0 {
                WindingRule::EvenOdd
            } else {
                WindingRule::NonZero
            };
            let has_dash = (style_word & (1 << 7)) != 0;
            let cap_width = (style_word >> 16) as u8;
            let cap_length = (style_word >> 24) as u8;

            let mut cursor = 32;
            let dash = if has_dash {
                if body.len() < cursor + 8 {
                    return Err(DrawError::TruncatedObject {
                        offset: obj_offset,
                        needed: cursor + 16,
                        available: body.len() + 8,
                    });
                }
                let dash_offset = read_i32(body, cursor);
                let dash_count = read_u32(body, cursor + 4) as usize;
                cursor += 8;
                let bytes_needed = dash_count * 4;
                if body.len() < cursor + bytes_needed {
                    return Err(DrawError::TruncatedObject {
                        offset: obj_offset,
                        needed: cursor + bytes_needed + 8,
                        available: body.len() + 8,
                    });
                }
                let mut elements = Vec::with_capacity(dash_count);
                for idx in 0..dash_count {
                    elements.push(read_i32(body, cursor + idx * 4));
                }
                cursor += bytes_needed;
                Some(DashPattern {
                    offset: dash_offset,
                    elements,
                })
            } else {
                None
            };

            let path = parse_bez_path(body, cursor, obj_offset + 8)?;
            Ok(DrawObject::Path(PathObject {
                bbox,
                fill,
                outline,
                outline_width,
                style: PathStyle {
                    join,
                    end_cap,
                    start_cap,
                    winding,
                    cap_width,
                    cap_length,
                    dash,
                },
                path,
            }))
        }
        // 6: Group object
        6 if body.len() >= 28 => {
            let bbox = read_bbox(body, 0);
            let name: [u8; 12] = body[16..28].try_into().unwrap();
            if depth > MAX_GROUP_DEPTH {
                return Err(DrawError::GroupsTooDeep { offset: obj_offset });
            }
            let children = parse_object_sequence(body, 28, body.len(), depth + 1)?;
            Ok(DrawObject::Group(GroupObject {
                bbox,
                name,
                children,
            }))
        }
        // 11: !Draw options
        11 if body.len() == OptionsObject::BODY_LEN => Ok(DrawObject::Options(OptionsObject {
            bbox: read_bbox(body, 0),
            paper_size: read_u32(body, 16),
            paper_options: read_u32(body, 20),
            grid_spacing: read_fpa_double(body, 24),
            grid_divisions: read_u32(body, 32),
            grid_isometric: read_u32(body, 36),
            grid_auto_adjust: read_u32(body, 40),
            grid_shown: read_u32(body, 44),
            grid_locked: read_u32(body, 48),
            grid_centimetres: read_u32(body, 52),
            zoom_multiplier: read_u32(body, 56),
            zoom_divider: read_u32(body, 60),
            zoom_locked: read_u32(body, 64),
            toolbox_shown: read_u32(body, 68),
            entry_mode: read_u32(body, 72),
            undo_buffer_bytes: read_u32(body, 76),
        })),
        // Other objects (e.g. 5 = Sprite): preserve lossless raw payload
        _ => {
            // `!Draw` does not check what is in a tagged object, but deep nesting is as
            // dangerous there as in groups.
            if object_type == TAGGED
                && let Some((inner, body)) = tagged_record(body)
            {
                if depth > MAX_GROUP_DEPTH {
                    return Err(DrawError::GroupsTooDeep { offset: obj_offset });
                }
                let contents = parse_single_object(inner, body, obj_offset, depth + 1);
                if let Err(error @ DrawError::GroupsTooDeep { .. }) = contents {
                    return Err(error);
                }
            }
            let bbox = if object_type != 0 && body.len() >= 16 {
                Some(read_bbox(body, 0))
            } else {
                None
            };
            Ok(DrawObject::Raw {
                object_type,
                bbox,
                payload: body.to_vec(),
            })
        }
    }
}

/// The type of the object in a tagged object, and its contents after the type and size.
///
/// `payload` is the tagged object without its own type and size: a box, the tag, then the object.
/// Anything after that is data for the program that made the tag.
fn tagged_record(payload: &[u8]) -> Option<(u32, &[u8])> {
    let record = payload.get(TAGGED_CONTENTS..)?;
    if record.len() < 8 {
        return None;
    }
    let body = record.get(8..read_u32(record, 4) as usize)?;
    Some((read_u32(record, 0), body))
}

/// The object in a tagged object, or `None` if it is damaged.
pub(crate) fn tagged_contents(payload: &[u8]) -> Option<DrawObject> {
    let (object_type, body) = tagged_record(payload)?;
    parse_single_object(object_type, body, 0, 0).ok()
}

/// Changes the object in a tagged object, and keeps what follows it. A damaged one is left alone.
pub(crate) fn edit_tagged_contents(payload: &mut Vec<u8>, edit: impl FnOnce(&mut DrawObject)) {
    let Some(before) = tagged_contents(payload) else {
        return;
    };
    let mut after = before.clone();
    edit(&mut after);
    if after != before {
        let size = read_u32(payload, TAGGED_CONTENTS + 4) as usize;
        let mut record = Vec::with_capacity(size);
        write_object(&mut record, &after);
        payload.splice(TAGGED_CONTENTS..TAGGED_CONTENTS + size, record);
    }
}

fn parse_bez_path(
    body: &[u8],
    mut cursor: usize,
    base_offset: usize,
) -> Result<BezPath, DrawError> {
    let mut path = BezPath::new();
    while cursor + 4 <= body.len() {
        let tag = read_u32(body, cursor);
        let tag_offset = base_offset + cursor;
        cursor += 4;
        // `!Draw` refuses these files too (`0xc46c`).
        if path.elements().is_empty() && matches!(tag, 5 | 6 | 8) {
            return Err(DrawError::PathWithoutMove { offset: tag_offset });
        }
        match tag {
            // 0: End of path
            0 => break,
            // 2: Move to (x, y)
            2 => {
                ensure_bytes(body, cursor, 8, tag_offset)?;
                let x = read_i32(body, cursor) as f64;
                let y = read_i32(body, cursor + 4) as f64;
                cursor += 8;
                path.move_to(Point::new(x, y));
            }
            // 5: Close subpath
            5 => {
                path.close_path();
            }
            // 6: Cubic Bézier (c1x, c1y, c2x, c2y, x, y)
            6 => {
                ensure_bytes(body, cursor, 24, tag_offset)?;
                let c1 = Point::new(
                    read_i32(body, cursor) as f64,
                    read_i32(body, cursor + 4) as f64,
                );
                let c2 = Point::new(
                    read_i32(body, cursor + 8) as f64,
                    read_i32(body, cursor + 12) as f64,
                );
                let p = Point::new(
                    read_i32(body, cursor + 16) as f64,
                    read_i32(body, cursor + 20) as f64,
                );
                cursor += 24;
                path.curve_to(c1, c2, p);
            }
            // 8: Line to (x, y)
            8 => {
                ensure_bytes(body, cursor, 8, tag_offset)?;
                let x = read_i32(body, cursor) as f64;
                let y = read_i32(body, cursor + 4) as f64;
                cursor += 8;
                path.line_to(Point::new(x, y));
            }
            other => {
                return Err(DrawError::InvalidPathTag {
                    offset: tag_offset,
                    tag: other,
                });
            }
        }
    }
    Ok(path)
}

fn ensure_bytes(body: &[u8], cursor: usize, needed: usize, offset: usize) -> Result<(), DrawError> {
    if body.len() < cursor + needed {
        return Err(DrawError::TruncatedObject {
            offset,
            needed,
            available: body.len().saturating_sub(cursor),
        });
    }
    Ok(())
}

fn decode_cap(bits: u32) -> CapStyle {
    match bits & 0b11 {
        1 => CapStyle::Round,
        2 => CapStyle::Square,
        3 => CapStyle::Triangle,
        _ => CapStyle::Butt,
    }
}

fn encode_cap(cap: CapStyle) -> u32 {
    match cap {
        CapStyle::Butt => 0,
        CapStyle::Round => 1,
        CapStyle::Square => 2,
        CapStyle::Triangle => 3,
    }
}

/// The elements of a path, with quadratic curves as the same cubic ones.
///
/// DrawFiles only have cubic curves, but TrueType fonts have quadratic ones.
pub(crate) fn cubic_elements(path: &BezPath) -> impl Iterator<Item = PathEl> + '_ {
    let (mut start, mut last) = (Point::ORIGIN, Point::ORIGIN);
    path.iter().map(move |element| {
        let cubic = match element {
            PathEl::QuadTo(c, p) => {
                let curve = QuadBez::new(last, c, p).raise();
                PathEl::CurveTo(curve.p1, curve.p2, p)
            }
            other => other,
        };
        if let PathEl::MoveTo(p) = element {
            start = p;
        }
        last = element.end_point().unwrap_or(start);
        cubic
    })
}

pub(crate) fn write_object(out: &mut Vec<u8>, obj: &DrawObject) {
    let start = out.len();
    match obj {
        DrawObject::FontTable(entries) => {
            write_u32(out, 0);
            write_u32(out, 0); // size placeholder
            for entry in entries {
                out.push(entry.id);
                encode_latin1(out, &entry.name);
                out.push(0);
            }
            pad_to_4(out);
        }
        DrawObject::Text(t) => {
            write_u32(out, 1);
            write_u32(out, 0);
            write_bbox(out, t.bbox);
            write_u32(out, t.fill.0);
            write_u32(out, t.background_hint.0);
            write_u32(out, t.font_id as u32);
            write_i32(out, t.font_size_x);
            write_i32(out, t.font_size_y);
            write_i32(out, t.baseline_x);
            write_i32(out, t.baseline_y);
            encode_latin1(out, &t.text);
            out.push(0);
            pad_to_4(out);
        }
        DrawObject::Path(p) => {
            write_u32(out, 2);
            write_u32(out, 0);
            write_bbox(out, p.bbox);
            write_u32(out, p.fill.0);
            write_u32(out, p.outline.0);
            write_i32(out, p.outline_width);

            let join_bits = match p.style.join {
                JoinStyle::Mitred => 0,
                JoinStyle::Round => 1,
                JoinStyle::Bevelled => 2,
            };
            let winding_bit = match p.style.winding {
                WindingRule::NonZero => 0,
                WindingRule::EvenOdd => 1 << 6,
            };
            let dash_bit = if p.style.dash.is_some() { 1 << 7 } else { 0 };
            let style_word = join_bits
                | (encode_cap(p.style.end_cap) << 2)
                | (encode_cap(p.style.start_cap) << 4)
                | winding_bit
                | dash_bit
                | (u32::from(p.style.cap_width) << 16)
                | (u32::from(p.style.cap_length) << 24);
            write_u32(out, style_word);

            if let Some(dash) = &p.style.dash {
                write_i32(out, dash.offset);
                write_u32(out, dash.elements.len() as u32);
                for &el in &dash.elements {
                    write_i32(out, el);
                }
            }

            for el in cubic_elements(&p.path) {
                match el {
                    PathEl::MoveTo(pt) => {
                        write_u32(out, 2);
                        write_i32(out, pt.x.round() as i32);
                        write_i32(out, pt.y.round() as i32);
                    }
                    PathEl::LineTo(pt) => {
                        write_u32(out, 8);
                        write_i32(out, pt.x.round() as i32);
                        write_i32(out, pt.y.round() as i32);
                    }
                    PathEl::CurveTo(c1, c2, pt) => {
                        write_u32(out, 6);
                        write_i32(out, c1.x.round() as i32);
                        write_i32(out, c1.y.round() as i32);
                        write_i32(out, c2.x.round() as i32);
                        write_i32(out, c2.y.round() as i32);
                        write_i32(out, pt.x.round() as i32);
                        write_i32(out, pt.y.round() as i32);
                    }
                    PathEl::QuadTo(..) => unreachable!("cubic_elements has none"),
                    PathEl::ClosePath => {
                        write_u32(out, 5);
                    }
                }
            }
            write_u32(out, 0); // End of path tag
        }
        DrawObject::Group(g) => {
            write_u32(out, 6);
            write_u32(out, 0);
            write_bbox(out, g.bbox);
            out.extend_from_slice(&g.name);
            for child in &g.children {
                write_object(out, child);
            }
        }
        DrawObject::Options(o) => {
            write_u32(out, 11);
            write_u32(out, 0);
            write_bbox(out, o.bbox);
            write_u32(out, o.paper_size);
            write_u32(out, o.paper_options);
            write_fpa_double(out, o.grid_spacing);
            for word in [
                o.grid_divisions,
                o.grid_isometric,
                o.grid_auto_adjust,
                o.grid_shown,
                o.grid_locked,
                o.grid_centimetres,
                o.zoom_multiplier,
                o.zoom_divider,
                o.zoom_locked,
                o.toolbox_shown,
                o.entry_mode,
                o.undo_buffer_bytes,
            ] {
                write_u32(out, word);
            }
        }
        DrawObject::Raw {
            object_type,
            payload,
            ..
        } => {
            write_u32(out, *object_type);
            write_u32(out, 0);
            out.extend_from_slice(payload);
            pad_to_4(out);
        }
    }
    let size = (out.len() - start) as u32;
    out[start + 4..start + 8].copy_from_slice(&size.to_le_bytes());
}

/// Maps each byte to the code point of the same value, so any string round-trips.
///
/// RISC OS puts extra glyphs in 0x80..=0x9F, which come through as C1 controls.
pub(crate) fn decode_latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

/// Characters outside Latin-1 cannot be stored in a DrawFile and become `?`.
pub(crate) fn encode_latin1(out: &mut Vec<u8>, text: &str) {
    out.extend(text.chars().map(|c| u8::try_from(c).unwrap_or(b'?')));
}

pub(crate) fn pad_to_4(out: &mut Vec<u8>) {
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}

pub(crate) fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

pub(crate) fn read_i32(bytes: &[u8], offset: usize) -> i32 {
    i32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

/// ARM FPA doubles store the most significant word first.
pub(crate) fn read_fpa_double(bytes: &[u8], offset: usize) -> f64 {
    let high = u64::from(read_u32(bytes, offset));
    let low = u64::from(read_u32(bytes, offset + 4));
    f64::from_bits(high << 32 | low)
}

fn read_bbox(bytes: &[u8], offset: usize) -> DrawBBox {
    DrawBBox {
        x0: read_i32(bytes, offset),
        y0: read_i32(bytes, offset + 4),
        x1: read_i32(bytes, offset + 8),
        y1: read_i32(bytes, offset + 12),
    }
}

pub(crate) fn write_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn write_i32(out: &mut Vec<u8>, v: i32) {
    out.extend_from_slice(&v.to_le_bytes());
}

pub(crate) fn write_fpa_double(out: &mut Vec<u8>, v: f64) {
    let bits = v.to_bits();
    write_u32(out, (bits >> 32) as u32);
    write_u32(out, bits as u32);
}

fn write_bbox(out: &mut Vec<u8>, bbox: DrawBBox) {
    write_i32(out, bbox.x0);
    write_i32(out, bbox.y0);
    write_i32(out, bbox.x1);
    write_i32(out, bbox.y1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_short_header_and_bad_magic() {
        assert!(matches!(
            DrawDocument::parse(&[0u8; 12]),
            Err(DrawError::HeaderTooShort(12))
        ));

        let mut bad = [0u8; 40];
        bad[0..4].copy_from_slice(b"NotD");
        assert!(matches!(
            DrawDocument::parse(&bad),
            Err(DrawError::InvalidMagic(_))
        ));
    }

    #[test]
    fn bbox_kurbo_rect_round_trip() {
        let bbox = DrawBBox {
            x0: -1280,
            y0: 640,
            x1: 46_080,
            y1: 92_160,
        };
        assert_eq!(DrawBBox::from_kurbo_rect(bbox.to_kurbo_rect()), bbox);
    }
}
