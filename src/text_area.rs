//! Lays out text areas, ported from `!Draw` 1.47 (`0x25a28`).
//!
//! A text area holds marked-up text that flows through one or more columns. It names its own
//! fonts, which are not in the drawing's font table.

use crate::drawfile::{DrawBBox, DrawColor, decode_latin1, read_u32};
use crate::fonts::{Font, Letter, Underline};
use crate::transform::{columns, read_box, text_area_colours};
use kurbo::{Affine, BezPath, Shape};

/// Draw units in a point.
const POINT: f64 = 640.0;
/// Fonts are numbered from 0 to 99.
const FONTS: usize = 100;
/// More than any real text area has, in case a damaged one goes on for ever.
const MAX_LINES: usize = 10_000;

/// A line of a text area.
#[derive(Debug, Clone, Default)]
pub struct AreaLine {
    /// The characters, with a hyphen where a word was split.
    pub text: String,
    /// Left end of the baseline, in Draw units.
    pub start: (f64, f64),
    /// From the start to the end of the last character.
    pub width: f64,
    /// Outlines of the letters and underlines, in the order they are drawn.
    pub shapes: Vec<(BezPath, DrawColor)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Alignment {
    #[default]
    Left,
    Right,
    Centre,
    /// Both edges are straight.
    Double,
}

/// Settings that take effect after the line they are in.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Setting {
    Leading(f64),
    ParagraphGap(f64),
    Margins(f64, f64),
}

#[derive(Debug, Clone)]
enum Item {
    Letter(char, Letter, f64),
    /// A place where a word can be split, and its hyphen.
    SoftHyphen(Letter, f64),
    Colour(DrawColor),
    /// Moves the text after it up or down.
    Raise(f64),
    Underline(Underline),
    /// The letters have their fonts, but a paragraph with only this is not empty.
    Font,
    Setting(Setting),
}

impl Item {
    fn is_space(&self) -> bool {
        matches!(self, Self::Letter(' ', ..))
    }
}

/// Text up to where a new line must start.
#[derive(Debug, Default)]
struct Paragraph {
    items: Vec<Item>,
    /// A gap follows it, unlike after `\` at the end of a line.
    gap: bool,
}

/// Everything that lasts from one paragraph to the next.
struct State {
    leading: f64,
    gap: f64,
    margins: (f64, f64),
    alignment: Alignment,
    /// Chosen by the last colour command read. This decides if a paragraph is drawn at all.
    colour: DrawColor,
    font: Option<usize>,
    /// Colour, height above the baseline and underline of the next line.
    pen: Pen,
}

#[derive(Debug, Clone, Copy)]
struct Pen {
    colour: DrawColor,
    raise: f64,
    underline: Underline,
}

impl State {
    fn apply(&mut self, setting: Setting) {
        match setting {
            Setting::Leading(leading) => self.leading = leading,
            Setting::ParagraphGap(gap) => self.gap = gap,
            Setting::Margins(left, right) => self.margins = (left, right),
        }
    }
}

/// A font that the text area names, with its width and height.
struct AreaFont {
    font: Font,
    size: (f64, f64),
}

/// The RISC OS names of the fonts that a text area asks for (`0x25f04`).
pub(crate) fn font_names(payload: &[u8]) -> Vec<String> {
    let Some(colours) = text_area_colours(payload) else {
        return Vec::new();
    };
    let text = decode_latin1(&payload[colours + 8..]);
    let mut names = Vec::new();
    let mut rest = text.as_str();
    while let Some((_, command)) = rest.split_once('\\') {
        let mut after = command.chars();
        let kind = after.next();
        rest = after.as_str();
        match kind {
            // `\F`, a number, then the name.
            Some('F') => {
                let name = rest.trim_start_matches([' ', '\t']);
                let name = name.trim_start_matches(|c: char| c.is_ascii_digit());
                names.extend(name.split_ascii_whitespace().next().map(str::to_owned));
            }
            Some(';') => rest = rest.split_once('\n').map_or("", |(_, next)| next),
            _ => {}
        }
    }
    names
}

/// Whether a text area uses a font, by its RISC OS name.
pub(crate) fn uses_font(payload: &[u8], font: &str) -> bool {
    let names = font_names(payload);
    names.iter().any(|name| name.eq_ignore_ascii_case(font))
}

/// Lays out a text area. `payload` is the object without its type and size.
///
/// Text stops where `!Draw` would stop, at the end of the last column or if there is no font.
pub fn layout(payload: &[u8]) -> Vec<AreaLine> {
    let Some(colours) = text_area_colours(payload) else {
        return Vec::new();
    };
    let columns: Vec<_> = columns(payload)
        .into_iter()
        .map(|at| read_box(payload, at))
        .collect();
    let text = &payload[colours + 8..];
    let text = text.split(|&b| b == 0).next().unwrap_or(text);
    let colour = DrawColor(read_u32(payload, colours));
    let mut state = State {
        leading: 10.0 * POINT,
        gap: 10.0 * POINT,
        margins: (POINT, POINT),
        alignment: Alignment::Left,
        colour,
        font: None,
        pen: Pen {
            colour: drawable(colour),
            raise: 0.0,
            underline: Underline::default(),
        },
    };

    // The version number comes first. What ends it is read as part of the text.
    let start = text.iter().position(|b| matches!(b, b'\n' | b'/'));
    let mut reader = Reader {
        text: &text[start.unwrap_or(text.len())..],
        fonts: std::iter::repeat_with(|| None).take(FONTS).collect(),
        has_text: false,
    };
    let mut flow = Flow {
        columns: columns.into_iter(),
        column: None,
        y: 0.0,
        lines: Vec::new(),
    };
    flow.next_column();
    while !reader.text.is_empty() {
        let Some(paragraph) = reader.paragraph(&mut state) else {
            break;
        };
        if !flow.add(&paragraph, &mut state) {
            break;
        }
    }
    flow.lines
}

/// The Font Manager gets transparent as white, because it ignores the top byte.
fn drawable(colour: DrawColor) -> DrawColor {
    if colour.is_transparent() {
        DrawColor::WHITE
    } else {
        colour
    }
}

/// Places lines in the columns.
struct Flow {
    columns: std::vec::IntoIter<DrawBBox>,
    column: Option<DrawBBox>,
    /// Where the last baseline was, or the top of the column.
    y: f64,
    lines: Vec<AreaLine>,
}

impl Flow {
    fn next_column(&mut self) -> bool {
        self.column = self.columns.next();
        self.y = self.column.map_or(0.0, |column| column.y1.into());
        self.column.is_some()
    }

    /// Returns false when there is no room left.
    fn add(&mut self, paragraph: &Paragraph, state: &mut State) -> bool {
        let items = &paragraph.items[..];
        if items.is_empty() {
            self.y -= state.gap;
            return true;
        }
        let mut next = 0;
        while next < items.len() {
            if self.lines.len() >= MAX_LINES {
                return false;
            }
            let Some(column) = self.column else {
                return false;
            };
            let left = f64::from(column.x0) + state.margins.0;
            let right = f64::from(column.x1) - state.margins.1;
            self.y -= state.leading;
            let split = Split::new(items, next, right - left).filter(|split| {
                let bottom = f64::from(column.y0);
                bottom < self.y && bottom <= self.y + split.lowest_ink(items, state.pen)
            });
            let Some(split) = split else {
                if !self.next_column() {
                    return false;
                }
                continue;
            };

            let at_end = split.end == items.len();
            let slack = right - left - split.width;
            let (indent, extra) = match state.alignment {
                Alignment::Left => (0.0, 0.0),
                Alignment::Right => (slack, 0.0),
                Alignment::Centre => (slack / 2.0, 0.0),
                Alignment::Double if at_end => (0.0, 0.0),
                Alignment::Double => (0.0, slack),
            };
            let line = split.draw(items, (left + indent, self.y), extra, state);
            // If not even one character fits, `!Draw` goes on to the next column like this.
            self.lines.push(line);
            next = split.next;
            if at_end && paragraph.gap {
                self.y -= state.gap;
            }
        }
        true
    }
}

/// Which part of a paragraph goes on one line (`0x25448`).
struct Split<'a> {
    start: usize,
    end: usize,
    /// A hyphen to add at the end, and its font height.
    hyphen: Option<(&'a Letter, f64)>,
    width: f64,
    /// Where the next line starts. This is `start` if not even one character fits.
    next: usize,
}

impl<'a> Split<'a> {
    /// `None` if the column has no width.
    fn new(items: &'a [Item], start: usize, room: f64) -> Option<Self> {
        if room <= 0.0 {
            return None;
        }
        let width = |range: std::ops::Range<usize>| -> f64 {
            let letters = items[range].iter().map(|item| match item {
                Item::Letter(_, letter, _) => letter.advance,
                _ => 0.0,
            });
            letters.sum()
        };
        // The first character that does not fit, and the last space up to there.
        let mut x = 0.0;
        let mut full = items.len();
        let mut space = None;
        for (index, item) in items.iter().enumerate().skip(start) {
            if item.is_space() {
                space = Some(index);
            }
            if let Item::Letter(_, letter, _) = item {
                x += letter.advance;
                // The allowance is for rounding.
                if x > room + 1e-6 {
                    full = index;
                    break;
                }
            }
        }

        let mut end = full;
        if full < items.len() && space != Some(full) {
            let from = space.unwrap_or(start);
            let soft = (from..full).rev().find_map(|index| match &items[index] {
                Item::SoftHyphen(letter, height) => Some((index, (letter, *height))),
                _ => None,
            });
            if let Some((index, hyphen)) = soft {
                // `!Draw` does not check that the hyphen fits.
                return Some(Self {
                    start,
                    end: index,
                    hyphen: Some(hyphen),
                    width: width(start..index) + hyphen.0.advance,
                    next: index + 1,
                });
            }
            end = space.unwrap_or(full);
        }
        let mut next = end;
        // Spaces where a line is split are left out, but not those at the end of the text:
        // see `docs/quirks.md`.
        if items.get(end).is_some_and(Item::is_space) {
            while end > start && items[end - 1].is_space() {
                end -= 1;
            }
            while items.get(next).is_some_and(Item::is_space) {
                next += 1;
            }
        }
        Some(Self {
            start,
            end,
            hyphen: None,
            width: width(start..end),
            next,
        })
    }

    /// Bottom of the ink, measured from the baseline (`0x2576c`).
    fn lowest_ink(&self, items: &[Item], pen: Pen) -> f64 {
        let mut raise = pen.raise;
        let mut lowest: Option<f64> = None;
        let mut add = |letter: &Letter, raise: f64| {
            if !letter.outline.is_empty() {
                let bottom = letter.outline.bounding_box().y0 + raise;
                lowest = Some(lowest.map_or(bottom, |lowest| lowest.min(bottom)));
            }
        };
        for item in &items[self.start..self.end] {
            match item {
                Item::Letter(_, letter, _) => add(letter, raise),
                Item::Raise(by) => raise += by,
                _ => {}
            }
        }
        if let Some((letter, _)) = self.hyphen {
            add(letter, raise);
        }
        lowest.unwrap_or(0.0)
    }

    /// Makes the line, and changes `state` to what it is after it (`0x257f4`, `0x25944`).
    ///
    /// `extra` is shared between the spaces.
    fn draw(&self, items: &[Item], start: (f64, f64), extra: f64, state: &mut State) -> AreaLine {
        let visible = !state.colour.is_transparent();
        let items = &items[self.start..self.end];
        let spaces = items.iter().filter(|item| item.is_space()).count();
        let extra = if spaces == 0 {
            0.0
        } else {
            extra / spaces as f64
        };

        let mut line = AreaLine {
            start,
            ..AreaLine::default()
        };
        let mut pen = state.pen;
        let mut rule: Option<Rule> = None;
        let hyphen = self
            .hyphen
            .map(|(letter, height)| Item::Letter('-', letter.clone(), height));
        for item in items.iter().chain(&hyphen) {
            match item {
                Item::Letter(c, letter, height) => {
                    line.text.push(*c);
                    let from = line.width;
                    line.width += letter.advance + if *c == ' ' { extra } else { 0.0 };
                    // One line for each run, so that there are no seams.
                    let next = Rule::new(pen, *height, from, line.width);
                    match &mut rule {
                        Some(rule) if rule.continues(&next) => rule.to = next.to,
                        _ => {
                            line.shapes.extend(rule.and_then(|rule| rule.shape(start)));
                            rule = Some(next);
                        }
                    }
                    let at = Affine::translate((start.0 + from, start.1 + pen.raise));
                    if !letter.outline.is_empty() {
                        line.shapes.push((at * &letter.outline, pen.colour));
                    }
                }
                Item::SoftHyphen(..) | Item::Font => {}
                Item::Colour(colour) => pen.colour = *colour,
                Item::Raise(by) => pen.raise += by,
                Item::Underline(underline) => pen.underline = *underline,
                Item::Setting(setting) => state.apply(*setting),
            }
        }
        line.shapes.extend(rule.and_then(|rule| rule.shape(start)));
        if !visible {
            line.shapes.clear();
        }
        state.pen = pen;
        line
    }
}

/// An underline that is the same along its length.
#[derive(Debug, Clone, Copy)]
struct Rule {
    pen: Pen,
    font_height: f64,
    from: f64,
    to: f64,
}

impl Rule {
    fn new(pen: Pen, font_height: f64, from: f64, to: f64) -> Self {
        Self {
            pen,
            font_height,
            from,
            to,
        }
    }

    fn continues(&self, next: &Self) -> bool {
        self.pen.underline == next.pen.underline
            && self.pen.colour == next.pen.colour
            && self.pen.raise == next.pen.raise
            && self.font_height == next.font_height
    }

    fn shape(&self, (x, y): (f64, f64)) -> Option<(BezPath, DrawColor)> {
        let underline = self.pen.underline;
        (underline.thickness > 0).then(|| {
            let path = underline.path(self.font_height, self.from, self.to);
            let at = Affine::translate((x, y + self.pen.raise));
            (at * path, self.pen.colour)
        })
    }
}

/// Reads marked-up text (`0x24d4c`).
struct Reader<'a> {
    /// What is left of the text.
    text: &'a [u8],
    fonts: Vec<Option<AreaFont>>,
    /// New lines before the first text are ignored.
    has_text: bool,
}

impl Reader<'_> {
    /// Reads up to where a new line must start. `None` if there is text with no font.
    fn paragraph(&mut self, state: &mut State) -> Option<Paragraph> {
        let mut paragraph = Paragraph::default();
        // Alignment and settings wait until there is text in the paragraph.
        let mut started = false;
        while let Some(&c) = self.text.first() {
            match c {
                b'\n' => {
                    self.skip(1);
                    if state.font.is_none() || !self.has_text {
                        continue;
                    }
                    let next = self.text.first().copied();
                    if !started || matches!(next, Some(b'\n' | b' ' | b'\t')) {
                        if next == Some(b'\n') {
                            self.skip(1);
                        }
                        paragraph.gap = true;
                        return Some(paragraph);
                    }
                    // The end of a line in the text is only a space.
                    if !paragraph.items.last().is_some_and(Item::is_space) {
                        self.push(&mut paragraph, state, ' ');
                    }
                }
                b'\\' => {
                    if self.command(&mut paragraph, &mut started, state) {
                        return Some(paragraph);
                    }
                }
                b'\t' | b' '.. => {
                    state.font?;
                    self.skip(1);
                    let c = if c == b'\t' { ' ' } else { char::from(c) };
                    self.push(&mut paragraph, state, c);
                    started = true;
                }
                _ => self.skip(1),
            }
        }
        Some(paragraph)
    }

    fn push(&mut self, paragraph: &mut Paragraph, state: &State, c: char) {
        self.has_text = true;
        if let Some((letter, height)) = self.letter(state, c) {
            paragraph.items.push(Item::Letter(c, letter, height));
        }
    }

    fn letter(&self, state: &State, c: char) -> Option<(Letter, f64)> {
        let font = self.fonts.get(state.font?)?.as_ref()?;
        let letter = font.font.letters(font.size, [c])?.pop()?;
        Some((letter, font.size.1))
    }

    /// Reads a command. Returns true if the paragraph ends there, with no gap after it.
    fn command(
        &mut self,
        paragraph: &mut Paragraph,
        started: &mut bool,
        state: &mut State,
    ) -> bool {
        let items = &mut paragraph.items;
        let command = self.text.get(1).copied().unwrap_or(0);
        if command == b'A' && *started {
            // It is read again, at the start of the next paragraph.
            return true;
        }
        self.skip(1);
        match command {
            b'A' => {
                self.skip(1);
                match self.text.first() {
                    Some(b'L') => state.alignment = Alignment::Left,
                    Some(b'R') => state.alignment = Alignment::Right,
                    Some(b'C') => state.alignment = Alignment::Centre,
                    Some(b'D') => state.alignment = Alignment::Double,
                    _ => {}
                }
                self.skip(1);
                self.skip_slash();
            }
            b'B' | b'C' => {
                self.skip(1);
                let colour = match self.arguments().as_slice() {
                    [red, ..] if *red == -1.0 => DrawColor::TRANSPARENT,
                    [red, green, blue, ..] => {
                        let [r, g, b] = [red, green, blue].map(|v| v.clamp(0.0, 255.0) as u32);
                        DrawColor(b << 24 | g << 16 | r << 8)
                    }
                    _ => DrawColor::BLACK,
                };
                // The background only affects how `!Draw` smooths the edges.
                if command == b'C' {
                    state.colour = colour;
                }
                items.push(Item::Colour(drawable(state.colour)));
            }
            b'D' => {
                // The number of columns, which the object has anyway.
                self.skip(1);
                self.arguments();
            }
            b'F' => {
                self.skip(1);
                self.define_font();
            }
            b'L' | b'M' | b'P' => {
                self.skip(1);
                let setting = match (command, self.arguments().as_slice()) {
                    (b'L', [leading, ..]) => Setting::Leading(leading * POINT),
                    (b'P', [gap, ..]) => Setting::ParagraphGap(gap * POINT),
                    (b'M', [left, right, ..]) => Setting::Margins(left * POINT, right * POINT),
                    _ => return false,
                };
                if *started {
                    items.push(Item::Setting(setting));
                } else {
                    state.apply(setting);
                }
            }
            b'U' => {
                self.skip(1);
                let underline = if self.text.first() == Some(&b'.') {
                    self.skip(1);
                    self.skip_slash();
                    Underline::default()
                } else {
                    match self.arguments().as_slice() {
                        [position, thickness, ..] => Underline {
                            position: *position as i8,
                            thickness: *thickness as u8,
                        },
                        _ => Underline::default(),
                    }
                };
                items.push(Item::Underline(underline));
            }
            b'V' => {
                self.skip(1);
                let by = self.number().unwrap_or(0.0);
                self.skip_slash();
                items.push(Item::Raise(by * POINT));
            }
            b'-' => {
                self.skip(1);
                self.skip_slash();
                if let Some((letter, height)) = self.letter(state, '-') {
                    items.push(Item::SoftHyphen(letter, height));
                }
            }
            b'\n' => {
                self.skip(1);
                self.skip_slash();
                return true;
            }
            b'\\' => {
                self.skip(1);
                self.skip_slash();
                // `!Draw` does not check for a font here, but the file is not valid without.
                *started = true;
                self.push(paragraph, state, '\\');
            }
            b';' => {
                let end = self.text.iter().position(|&b| b == b'\n');
                self.skip(end.map_or(self.text.len(), |end| end + 1));
            }
            b'0'..=b'9' => {
                let number = self.number().unwrap_or(0.0) as usize;
                self.skip_slash();
                // A font that is missing is replaced by the first that is not.
                let found = |number: &usize| self.fonts.get(*number).is_some_and(Option::is_some);
                if number < FONTS
                    && let Some(font) = std::iter::once(number).chain(0..FONTS).find(found)
                {
                    state.font = Some(font);
                    items.push(Item::Font);
                }
            }
            // What follows is read as text.
            _ => {}
        }
        false
    }

    /// Reads the rest of `\F` (`0x24670`): number, name, height, and width if it differs.
    fn define_font(&mut self) {
        let Some(number) = self.number() else {
            return;
        };
        let line = self.until_terminator();
        let line = String::from_utf8_lossy(line).into_owned();
        let mut words = line.split([' ', '\t']).filter(|word| !word.is_empty());
        let name = words.next().unwrap_or_default();
        let mut sizes = words.map_while(|word| word.parse::<f64>().ok());
        let Some(height) = sizes.next() else {
            return;
        };
        let width = sizes.next().unwrap_or(height);
        // The Font Manager takes whole sixteenths of a point.
        let units = |size: f64| (size * 16.0).trunc() * POINT / 16.0;
        if let Some(slot) = self.fonts.get_mut(number as usize) {
            *slot = Font::find(name).map(|font| AreaFont {
                font,
                size: (units(width), units(height)),
            });
        }
    }

    fn skip(&mut self, count: usize) {
        self.text = &self.text[count.min(self.text.len())..];
    }

    /// The `/` that can end a command.
    fn skip_slash(&mut self) {
        if self.text.first() == Some(&b'/') {
            self.skip(1);
        }
    }

    /// Takes the text up to a new line or `/`, and skips that too.
    fn until_terminator(&mut self) -> &[u8] {
        let end = self.text.iter().position(|b| matches!(b, b'\n' | b'/'));
        let end = end.unwrap_or(self.text.len());
        let taken = &self.text[..end];
        self.text = &self.text[(end + 1).min(self.text.len())..];
        taken
    }

    /// The numbers up to a new line or `/`.
    fn arguments(&mut self) -> Vec<f64> {
        let arguments = String::from_utf8_lossy(self.until_terminator());
        let words = arguments.split([' ', '\t']).filter(|word| !word.is_empty());
        words
            .map_while(|word| word.parse::<i32>().ok().map(f64::from))
            .collect()
    }

    /// A whole number, with any spaces before it.
    fn number(&mut self) -> Option<f64> {
        let spaces = self.text.iter().take_while(|b| matches!(b, b' ' | b'\t'));
        self.skip(spaces.count());
        let sign = usize::from(self.text.first() == Some(&b'-'));
        let digits = self.text[sign..].iter().take_while(|b| b.is_ascii_digit());
        let length = sign + digits.count();
        let number = std::str::from_utf8(&self.text[..length])
            .ok()?
            .parse::<i32>();
        self.skip(length);
        number.ok().map(f64::from)
    }
}
