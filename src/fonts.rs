//! Real fonts for a drawing: finds a font installed on Linux for each RISC OS font, and gives
//! the outlines of its letters.
//!
//! The Font Manager puts each character after the one before, as `!Draw` never asks for
//! kerning in new text (`0xd1cc`). Ordinary text shaping would add kerning and ligatures, so
//! the outlines and widths come straight from the font. Only text with the kerning flag uses
//! the font's pairs.

use crate::drawfile::DrawObject;
use crate::transform::{FontMetrics, TextFlags};
use cosmic_text::fontdb::{Database, Family, Query, Style, Weight};
use cosmic_text::harfrust::{
    Direction, Feature, ShapePlan, ShaperData, Tag, UnicodeBuffer, script,
};
use cosmic_text::skrifa::charmap::Charmap;
use cosmic_text::skrifa::instance::{LocationRef, Size};
use cosmic_text::skrifa::metrics::GlyphMetrics;
use cosmic_text::skrifa::outline::{DrawSettings, OutlinePen};
use cosmic_text::skrifa::{FontRef, GlyphId, MetadataProvider};
use kurbo::{Affine, BezPath, Point, Rect, Shape};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

/// Draw units in an OS unit, which the Font Manager measures whole fonts in.
const OS_UNIT: f64 = 256.0;

/// An underline, in 256ths of the font size from the baseline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Underline {
    /// The top edge, which is negative below the baseline.
    pub position: i8,
    pub thickness: u8,
}

impl Underline {
    /// What `!Draw` uses for the underline flag (`0xdaa8`), except in large text: see
    /// `docs/fixes.md`.
    const DEFAULT: Self = Self {
        position: -25,
        thickness: 15,
    };

    /// The line from `x0` to `x1`, in text with its baseline at 0.
    pub(crate) fn path(self, font_height: f64, x0: f64, x1: f64) -> BezPath {
        let top = f64::from(self.position) * font_height / 256.0;
        let bottom = top - f64::from(self.thickness) * font_height / 256.0;
        let (left, right) = (x0.min(x1), x0.max(x1));
        let mut path = BezPath::new();
        path.move_to((left, bottom));
        path.line_to((right, bottom));
        path.line_to((right, top));
        path.line_to((left, top));
        path.close_path();
        path
    }
}

/// Fonts that stand in for the system font.
const SYSTEM_FONTS: &[&str] = &[
    "DejaVu Sans Mono",
    "Liberation Mono",
    "Nimbus Mono PS",
    "Menlo",
    "Courier New",
];

/// What the characters in a font mean.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Encoding {
    /// RISC OS Latin-1.
    Latin1,
    /// Zapf Dingbats or Symbol, where the codes are the font's own.
    Symbol,
}

/// A RISC OS font family.
struct RiscOsFamily {
    name: &'static str,
    /// Fonts with the same widths, the best match first. The last ones come with Windows, macOS or
    /// Microsoft Office.
    substitutes: &'static [&'static str],
    encoding: Encoding,
    /// The RISC OS fonts have kerning pairs, so those of the substitutes are used.
    kerned: bool,
    /// Bottom and top of the box around every character, for an em of 1: medium, medium
    /// italic, bold and bold italic. From the headers of the `Outlines` files.
    extent: [(f64, f64); 4],
}

const FAMILIES: [RiscOsFamily; 6] = [
    RiscOsFamily {
        name: "Trinity",
        substitutes: &["Nimbus Roman", "Liberation Serif", "Times New Roman"],
        encoding: Encoding::Latin1,
        kerned: true,
        extent: [
            (-0.272, 0.914),
            (-0.278, 0.968),
            (-0.412, 0.938),
            (-0.372, 0.940),
        ],
    },
    RiscOsFamily {
        name: "Homerton",
        substitutes: &["Nimbus Sans", "Liberation Sans", "Arial"],
        encoding: Encoding::Latin1,
        kerned: true,
        // The oblique fonts are the upright ones, slanted.
        extent: [
            (-0.310, 0.944),
            (-0.310, 0.944),
            (-0.326, 0.954),
            (-0.326, 0.954),
        ],
    },
    RiscOsFamily {
        name: "Corpus",
        substitutes: &["Nimbus Mono PS", "Liberation Mono", "Courier New"],
        encoding: Encoding::Latin1,
        kerned: false,
        extent: [
            (-140.0 / 393.0, 308.0 / 393.0),
            (-140.0 / 393.0, 308.0 / 393.0),
            (-131.0 / 393.0, 324.0 / 393.0),
            (-131.0 / 393.0, 324.0 / 393.0),
        ],
    },
    RiscOsFamily {
        name: "NewHall",
        substitutes: &["C059", "Century Schoolbook"],
        encoding: Encoding::Latin1,
        kerned: false,
        extent: [
            (-0.216, 0.978),
            (-0.228, 0.968),
            (-0.222, 1.010),
            (-0.220, 0.992),
        ],
    },
    RiscOsFamily {
        name: "Selwyn",
        substitutes: &["D050000L", "Zapf Dingbats"],
        encoding: Encoding::Symbol,
        kerned: false,
        extent: [(-0.144, 0.820); 4],
    },
    RiscOsFamily {
        name: "Sidney",
        substitutes: &["Standard Symbols PS", "Symbol"],
        encoding: Encoding::Symbol,
        kerned: false,
        extent: [(-0.294, 1.010); 4],
    },
];

/// RISC OS names of the fonts to choose from: those in its ROM that have a match installed.
///
/// Fonts of the same family are together.
pub fn available_fonts() -> &'static [&'static str] {
    const NAMES: [&str; 18] = [
        "Corpus.Medium",
        "Corpus.Medium.Oblique",
        "Corpus.Bold",
        "Corpus.Bold.Oblique",
        "Homerton.Medium",
        "Homerton.Medium.Oblique",
        "Homerton.Bold",
        "Homerton.Bold.Oblique",
        "NewHall.Medium",
        "NewHall.Medium.Italic",
        "NewHall.Bold",
        "NewHall.Bold.Italic",
        "Selwyn",
        "Sidney",
        "Trinity.Medium",
        "Trinity.Medium.Italic",
        "Trinity.Bold",
        "Trinity.Bold.Italic",
    ];
    static AVAILABLE: LazyLock<Vec<&str>> = LazyLock::new(|| {
        let names = NAMES.into_iter();
        names.filter(|name| Font::find(name).is_some()).collect()
    });
    &AVAILABLE
}

/// An installed font.
struct FontFile {
    data: Vec<u8>,
    index: u32,
    units_per_em: f64,
    /// Characters that were used before. Drawings have at most 256 different ones.
    characters: Mutex<HashMap<(Encoding, char), Option<Character>>>,
}

/// A character in the font's own units.
#[derive(Clone)]
struct Character {
    outline: Arc<BezPath>,
    advance: f64,
}

impl FontFile {
    fn font(&self) -> Option<FontRef<'_>> {
        FontRef::from_index(&self.data, self.index).ok()
    }

    /// Finds characters. Those that are not in the font are `None`.
    fn characters(
        &self,
        encoding: Encoding,
        text: impl IntoIterator<Item = char>,
    ) -> Vec<Option<Character>> {
        let mut known = self
            .characters
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut font = None;
        let characters = text.into_iter().map(|c| {
            let character = known.entry((encoding, c)).or_insert_with(|| {
                let font = font.get_or_insert_with(|| self.font()).as_ref()?;
                let glyph = glyph(&font.charmap(), encoding, c)?;
                Some(Character {
                    outline: Arc::new(outline(font, glyph)),
                    advance: metrics(font).advance_width(glyph).unwrap_or(0.0).into(),
                })
            });
            character.clone()
        });
        characters.collect()
    }
}

/// Finding the installed fonts is slow, so it happens once.
static INSTALLED: LazyLock<Database> = LazyLock::new(|| {
    let mut fonts = Database::new();
    fonts.load_system_fonts();
    fonts
});

type FontKey = (&'static str, bool, bool);

/// Loads the first of `families` that is installed. Each font is only read once.
fn installed(families: &[&'static str], bold: bool, italic: bool) -> Option<Arc<FontFile>> {
    static LOADED: LazyLock<Mutex<HashMap<FontKey, Option<Arc<FontFile>>>>> =
        LazyLock::new(Mutex::default);
    let mut loaded = LOADED.lock().ok()?;
    families.iter().find_map(|&family| {
        loaded
            .entry((family, bold, italic))
            .or_insert_with(|| {
                let id = INSTALLED.query(&Query {
                    families: &[Family::Name(family)],
                    weight: if bold { Weight::BOLD } else { Weight::NORMAL },
                    style: if italic { Style::Italic } else { Style::Normal },
                    ..Query::default()
                })?;
                let (data, index) =
                    INSTALLED.with_face_data(id, |data, index| (data.to_vec(), index))?;
                let font = FontRef::from_index(&data, index).ok()?;
                let metrics = font.metrics(Size::unscaled(), LocationRef::default());
                let units_per_em = metrics.units_per_em.into();
                Some(Arc::new(FontFile {
                    data,
                    index,
                    units_per_em,
                    characters: Mutex::default(),
                }))
            })
            .clone()
    })
}

/// A font that a drawing uses and that there is a match for.
#[derive(Clone)]
pub(crate) struct Font {
    file: Arc<FontFile>,
    encoding: Encoding,
    kerned: bool,
    extent: (f64, f64),
}

/// A character in some font and size, in Draw units.
#[derive(Debug, Clone, Default)]
pub(crate) struct Letter {
    /// Its origin is at 0, and it is empty if the character has no ink.
    pub outline: BezPath,
    pub advance: f64,
}

impl Font {
    /// Finds a font by its RISC OS name, such as `Trinity.Medium.Italic`.
    pub(crate) fn find(name: &str) -> Option<Self> {
        // A name can have an encoding or a matrix after it: `\FTrinity.Medium\ELatin1`.
        let name = name.strip_prefix("\\F").unwrap_or(name);
        let name = name.split('\\').next().unwrap_or(name);
        let mut parts = name.split('.');
        let family = parts.next()?;
        let family = FAMILIES
            .iter()
            .find(|known| known.name.eq_ignore_ascii_case(family))?;
        let (mut bold, mut italic) = (false, false);
        for part in parts {
            bold |= part.eq_ignore_ascii_case("Bold");
            italic |= part.eq_ignore_ascii_case("Italic") || part.eq_ignore_ascii_case("Oblique");
        }
        let file = installed(family.substitutes, bold, italic)?;
        // Some versions of these fonts only have Unicode characters. Text would be invisible.
        let codes = |file: &FontFile| file.characters(Encoding::Symbol, ['a'])[0].is_some();
        if family.encoding == Encoding::Symbol && !codes(&file) {
            return None;
        }
        Some(Self {
            file,
            encoding: family.encoding,
            kerned: family.kerned,
            extent: family.extent[usize::from(bold) * 2 + usize::from(italic)],
        })
    }

    /// Each character of some text. `size` is the font width and height.
    pub(crate) fn letters(
        &self,
        size: (f64, f64),
        text: impl IntoIterator<Item = char>,
    ) -> Vec<Letter> {
        let em = self.file.units_per_em;
        let scale = Affine::scale_non_uniform(size.0 / em, size.1 / em);
        let characters = self.file.characters(self.encoding, text).into_iter();
        // As in RISC OS, a character that is not in the font takes no space.
        let letters = characters.map(|character| {
            character.map_or_else(Letter::default, |character| Letter {
                outline: scale * &*character.outline,
                advance: character.advance * size.0 / em,
            })
        });
        letters.collect()
    }

    /// Where text that starts at the origin ends, without kerning.
    fn width(&self, size: f64, text: &str) -> f64 {
        let characters = self.file.characters(self.encoding, text.chars());
        let advances = characters
            .iter()
            .flatten()
            .map(|character| character.advance);
        advances.fold(0.0, |x, advance| {
            x + advance * size / self.file.units_per_em
        })
    }

    /// Changes to the spaces after each character, for a font size of 1.
    fn kerning(&self, text: &str) -> Vec<f64> {
        let characters: Vec<char> = text.chars().map(riscos_latin1).collect();
        let mut kerning = vec![0.0; characters.len()];
        if !self.kerned {
            return kerning;
        }
        let Some(font) = self.file.font() else {
            return kerning;
        };
        let metrics = metrics(&font);
        let data = ShaperData::new(&font);
        let shaper = data.shaper(&font).build();
        let off = |tag| Feature::new(Tag::new(tag), 0, ..);
        let features = [off(b"liga"), off(b"clig"), off(b"calt"), off(b"ccmp")];
        let (direction, script) = (Direction::LeftToRight, script::LATIN);
        let plan = ShapePlan::new(&shaper, direction, Some(script), None, &features);
        let em = self.file.units_per_em;
        let mut buffer = UnicodeBuffer::new();
        for (pair, kerning) in characters.windows(2).zip(&mut kerning) {
            pair.iter().for_each(|&c| buffer.add(c, 0));
            buffer.set_direction(direction);
            buffer.set_script(script);
            let shaped = shaper.shape_with_plan(&plan, buffer, &features);
            if let ([first, _], [glyph, _]) = (shaped.glyph_positions(), shaped.glyph_infos()) {
                let advance = metrics.advance_width(GlyphId::new(glyph.glyph_id));
                let advance = f64::from(advance.unwrap_or(0.0));
                *kerning = (f64::from(first.x_advance) - advance) / em;
            }
            buffer = shaped.clear();
        }
        kerning
    }

    /// The outlines of some text that starts at the origin, and where it ends.
    fn set(&self, size: (i32, i32), flags: TextFlags, text: &str) -> (Vec<BezPath>, f64) {
        let size = (f64::from(size.0), f64::from(size.1));
        let letters = self.letters(size, text.chars());
        let kerning = if flags.kerned {
            self.kerning(text)
        } else {
            vec![0.0; letters.len()]
        };
        let mut x = 0.0;
        let outlines = letters.into_iter().zip(kerning).map(|(letter, kerning)| {
            if flags.reversed {
                x -= letter.advance;
            }
            let outline = Affine::translate((x, 0.0)) * letter.outline;
            if flags.reversed {
                x -= kerning * size.0;
            } else {
                x += letter.advance + kerning * size.0;
            }
            outline
        });
        let outlines = outlines.collect();
        (outlines, x)
    }
}

/// The fonts in a drawing's font table.
#[derive(Clone, Default)]
pub struct DrawingFonts {
    fonts: BTreeMap<u8, (String, Option<Font>)>,
}

impl DrawingFonts {
    pub fn new(objects: &[DrawObject]) -> Self {
        let tables = objects.iter().filter_map(|object| match object {
            DrawObject::FontTable(entries) => Some(entries),
            _ => None,
        });
        let fonts = tables
            .flatten()
            .map(|entry| (entry.id, (entry.name.clone(), Font::find(&entry.name))));
        Self {
            fonts: fonts.collect(),
        }
    }

    /// The RISC OS name of a font, if it is in the font table.
    pub fn name(&self, font_id: u8) -> Option<&str> {
        self.fonts.get(&font_id).map(|(name, _)| name.as_str())
    }

    /// The numbers and RISC OS names of the fonts.
    pub fn names(&self) -> impl Iterator<Item = (u8, &str)> {
        self.fonts
            .iter()
            .map(|(&id, (name, _))| (id, name.as_str()))
    }

    /// The number of a font, which is added if it is new (`0x19c6c`).
    ///
    /// As in `!Draw`, the fonts are kept apart from the objects, so undo does not remove
    /// them. Returns 0, the system font, when all 255 numbers are taken.
    pub fn number(&mut self, name: &str) -> u8 {
        let mut known = self.fonts.iter();
        if let Some((&id, _)) = known.find(|(_, (known, _))| known.eq_ignore_ascii_case(name)) {
            return id;
        }
        let Some(id) = (1..=u8::MAX).find(|id| !self.fonts.contains_key(id)) else {
            return 0;
        };
        self.fonts.insert(id, (name.to_owned(), Font::find(name)));
        id
    }

    fn font(&self, font_id: u8) -> Option<&Font> {
        self.fonts.get(&font_id)?.1.as_ref()
    }

    /// An area that holds all the ink of some text, and is usually larger. Finding it is much
    /// faster than making the outlines. `None` means the font is missing.
    pub(crate) fn rough_area(
        &self,
        font_id: u8,
        size: (i32, i32),
        transform: Affine,
        text: &str,
    ) -> Option<Rect> {
        let width = self.font(font_id)?.width(size.0.into(), text);
        Some(transform.transform_rect_bbox(rough_area(size, width)))
    }

    /// Bottom and top of the box around any character, in whole OS units.
    fn extent(&self, font_id: u8, size: (i32, i32)) -> Option<(f64, f64)> {
        let (bottom, top) = self.font(font_id)?.extent;
        let os_units = |edge: f64| (edge * f64::from(size.1) / OS_UNIT).round();
        Some((os_units(bottom), os_units(top)))
    }
}

impl FontMetrics for DrawingFonts {
    fn text_box(
        &self,
        font_id: u8,
        size: (i32, i32),
        transform: Affine,
        flags: TextFlags,
        text: &str,
    ) -> Option<Rect> {
        let (letters, _) = self.font(font_id)?.set(size, flags, text);
        // Each letter's box is transformed, not its outline: see `docs/quirks.md`.
        let ink = letters
            .iter()
            .filter(|letter| !letter.is_empty())
            .map(|letter| transform.transform_rect_bbox(letter.bounding_box()))
            .reduce(|a, b| a.union(b));
        // Text with no ink, such as spaces, has an empty box at its start.
        let start = transform * Point::ORIGIN;
        Some(ink.unwrap_or(Rect::from_points(start, start)))
    }

    fn line_height(&self, font_id: u8, size: (i32, i32)) -> Option<i32> {
        let (bottom, top) = self.extent(font_id, size)?;
        Some(((top - bottom) * OS_UNIT) as i32)
    }

    fn line_bottom(&self, font_id: u8, size: (i32, i32)) -> Option<i32> {
        let (bottom, _) = self.extent(font_id, size)?;
        Some((bottom * OS_UNIT) as i32)
    }

    fn outlines(
        &self,
        font_id: u8,
        size: (i32, i32),
        transform: Affine,
        flags: TextFlags,
        text: &str,
    ) -> Option<Vec<BezPath>> {
        let (mut letters, _) = self.font(font_id)?.set(size, flags, text);
        for letter in &mut letters {
            letter.apply_affine(transform);
        }
        Some(letters)
    }

    fn underline(
        &self,
        font_id: u8,
        size: (i32, i32),
        transform: Affine,
        flags: TextFlags,
        text: &str,
    ) -> Option<BezPath> {
        if !flags.underlined {
            return None;
        }
        let (_, end) = self.font(font_id)?.set(size, flags, text);
        Some(transform * Underline::DEFAULT.path(size.1.into(), 0.0, end))
    }

    fn text_width(&self, font_id: u8, size: (i32, i32), text: &str) -> Option<f64> {
        Some(self.font(font_id)?.width(size.0.into(), text))
    }
}

/// Outlines of text in the system font, which `!Draw` also uses for upright text in a missing
/// font (`0xd0ec`). `baseline` is the left end.
///
/// The real one is a bitmap in the ROM. Each character fills a cell of the font size, with
/// an eighth of it below the baseline, so the letters of a Linux font are stretched to fit.
pub fn system_outlines(size: (i32, i32), baseline: Point, text: &str) -> Vec<BezPath> {
    let Some(file) = installed(SYSTEM_FONTS, true, false) else {
        return Vec::new();
    };
    let known = file.characters(Encoding::Latin1, ['d', 'p']);
    let [Some(tall), Some(deep)] = &known[..] else {
        return Vec::new();
    };
    let advance = if tall.advance > 0.0 {
        tall.advance
    } else {
        1.0
    };
    let (tall, deep) = (tall.outline.bounding_box(), deep.outline.bounding_box());
    let (width, height) = (f64::from(size.0), f64::from(size.1));
    let scale_x = width / advance;
    let above = Affine::scale_non_uniform(scale_x, height * 7.0 / 8.0 / tall.y1);
    let below = Affine::scale_non_uniform(scale_x, height / 8.0 / -deep.y0);
    let characters = file.characters(Encoding::Latin1, text.chars());
    let letters = (0..).zip(characters).map(|(column, character)| {
        let Some(character) = character else {
            return BezPath::new();
        };
        let cell = baseline.to_vec2() + kurbo::Vec2::new(f64::from(column) * width, 0.0);
        map_points(&character.outline, |p| {
            (if p.y < 0.0 { below } else { above }) * p + cell
        })
    });
    letters.collect()
}

/// The same as [`DrawingFonts::rough_area`] for [`system_outlines`].
pub(crate) fn rough_system_area(size: (i32, i32), baseline: Point, text: &str) -> Rect {
    let width = f64::from(size.0) * text.chars().count() as f64;
    rough_area(size, width) + baseline.to_vec2()
}

/// Text can go either way from the origin. No letter goes further outside its own space than twice
/// the font size, which also leaves room for an underline and for kerning.
fn rough_area(size: (i32, i32), width: f64) -> Rect {
    let (x, y) = (f64::from(size.0).abs() * 2.0, f64::from(size.1).abs() * 2.0);
    let x = width.abs() * 1.25 + x;
    Rect::new(-x, -y, x, y)
}

fn map_points(path: &BezPath, map: impl Fn(Point) -> Point) -> BezPath {
    use kurbo::PathEl::{ClosePath, CurveTo, LineTo, MoveTo, QuadTo};
    path.iter()
        .map(|element| match element {
            MoveTo(p) => MoveTo(map(p)),
            LineTo(p) => LineTo(map(p)),
            QuadTo(c, p) => QuadTo(map(c), map(p)),
            CurveTo(c1, c2, p) => CurveTo(map(c1), map(c2), map(p)),
            ClosePath => ClosePath,
        })
        .collect()
}

/// The widths of characters, in the font's own units.
fn metrics<'a>(font: &FontRef<'a>) -> GlyphMetrics<'a> {
    font.glyph_metrics(Size::unscaled(), LocationRef::default())
}

fn glyph(characters: &Charmap<'_>, encoding: Encoding, c: char) -> Option<GlyphId> {
    match encoding {
        Encoding::Latin1 => characters.map(riscos_latin1(c)),
        // Symbol fonts can have their codes in a private area.
        Encoding::Symbol => characters
            .map(c)
            .or_else(|| characters.map(0xf000 + u32::from(c))),
    }
}

/// RISC OS has more characters where Latin-1 has control codes, from 0x80. The ones with no
/// Unicode equivalent are left as they are.
const EXTRA: [char; 32] = [
    '€', 'Ŵ', 'ŵ', '\u{83}', '\u{84}', 'Ŷ', 'ŷ', '\u{87}', '⇦', '⇨', '⇩', '⇧', '…', '™', '‰', '•',
    '‘', '’', '‹', '›', '“', '”', '„', '–', '—', '−', 'Œ', 'œ', '†', '‡', 'ﬁ', 'ﬂ',
];

/// The character that RISC OS shows. Strings in a drawing keep the codes, so that they are
/// saved unchanged.
fn riscos_latin1(c: char) -> char {
    match c {
        '\u{80}'..='\u{9f}' => EXTRA[c as usize - 0x80],
        _ => c,
    }
}

/// The code for a character in RISC OS, if it has one.
pub(crate) fn riscos_byte(c: char) -> Option<u8> {
    let extra = EXTRA.iter().position(|&extra| extra == c);
    extra.map_or_else(|| u8::try_from(c).ok(), |at| Some(0x80 + at as u8))
}

/// The outline of a character, in the font's own units.
fn outline(font: &FontRef<'_>, glyph: GlyphId) -> BezPath {
    struct Builder(BezPath);
    impl OutlinePen for Builder {
        fn move_to(&mut self, x: f32, y: f32) {
            self.0.move_to((x, y));
        }
        fn line_to(&mut self, x: f32, y: f32) {
            self.0.line_to((x, y));
        }
        fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
            self.0.quad_to((x1, y1), (x, y));
        }
        fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
            self.0.curve_to((x1, y1), (x2, y2), (x, y));
        }
        fn close(&mut self) {
            self.0.close_path();
        }
    }
    let mut builder = Builder(BezPath::new());
    if let Some(outline) = font.outline_glyphs().get(glyph) {
        let settings = DrawSettings::unhinted(Size::unscaled(), LocationRef::default());
        // A damaged one is drawn as far as it goes.
        let _ = outline.draw(settings, &mut builder);
    }
    builder.0
}
