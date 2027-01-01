//! Checks the commands in a text file before it becomes a text area (`0x25f04`).
//!
//! The errors are those in `!Draw`'s `Messages` file, from `TextA1` to `TextX1`.

use thiserror::Error;

/// Fonts are numbered from 0 to 99.
const LAST_FONT: i32 = 99;
/// `!Draw` stops when it has no memory left. This is more than would fit on any paper.
const MAX_COLUMNS: i32 = 1000;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AreaError {
    #[error("{0}")]
    Whole(&'static str),
    #[error("Text area: {message} at line {line}")]
    AtLine { message: String, line: usize },
}

/// Returns how many columns the text asks for.
pub fn check(text: &[u8]) -> Result<usize, AreaError> {
    let Some(rest) = text.strip_prefix(b"\\!") else {
        return Err(AreaError::Whole(
            r#"Incorrect text area (must start with "\!")"#,
        ));
    };
    let mut checker = Checker { text, rest };
    if checker.last_number(true) != Some(1) {
        return Err(AreaError::Whole(
            "Text area version number is wrong or missing",
        ));
    }
    if text.last() != Some(&b'\n') {
        return Err(AreaError::Whole(
            "Text area must end with a newline character",
        ));
    }
    let columns = checker.commands()?;
    if columns < 1 {
        return Err(AreaError::Whole("Text area must have at least one column"));
    }
    if columns > MAX_COLUMNS {
        return Err(AreaError::Whole("Text area has too many columns"));
    }
    Ok(columns as usize)
}

struct Checker<'a> {
    text: &'a [u8],
    /// What has not been checked yet.
    rest: &'a [u8],
}

impl Checker<'_> {
    fn commands(&mut self) -> Result<i32, AreaError> {
        let mut columns = None;
        let mut has_font = false;
        while let Some(&c) = self.rest.first() {
            self.skip(1);
            match c {
                b'\n' => {}
                b'\\' => self.command(&mut columns, &mut has_font)?,
                _ if has_font => {}
                _ => return Err(self.error("No font selected at start of text area")),
            }
        }
        Ok(columns.unwrap_or(1))
    }

    fn command(&mut self, columns: &mut Option<i32>, has_font: &mut bool) -> Result<(), AreaError> {
        let command = self.rest.first().copied().unwrap_or(b'\n');
        if command.is_ascii_digit() {
            let font = self.number(false).filter(|&font| font <= LAST_FONT);
            if font.is_none() {
                return Err(self.error("Bad font number"));
            }
            self.skip_slash();
            *has_font = true;
            return Ok(());
        }
        self.skip(1);
        let valid = match command {
            b'\n' | b'-' | b'\\' => true,
            b';' => {
                let end = self.rest.iter().position(|&b| b == b'\n');
                self.skip(end.map_or(self.rest.len(), |end| end + 1));
                true
            }
            b'A' => {
                let to = self.rest.first().copied().unwrap_or(b'\n');
                if !b"LRCD".contains(&to) {
                    let to = char::from(to);
                    let message = format!(r"Bad \A code {to} (must be L, R, C or D)");
                    return Err(self.error(message));
                }
                self.skip(1);
                self.skip_slash();
                true
            }
            b'B' | b'C' => self
                .numbers::<3>(true)
                .is_some_and(|colour| colour.iter().all(|&level| level >= 0) || colour == [-1; 3]),
            b'D' => {
                if columns.is_some() {
                    return Err(self.error(r"More than one \D command"));
                }
                *columns = self.last_number(false);
                columns.is_some()
            }
            b'F' => return self.font(),
            b'L' | b'P' => self.last_number(false).is_some(),
            b'M' => self.numbers::<2>(false).is_some(),
            b'U' if self.rest.first() == Some(&b'.') => {
                self.skip(1);
                self.skip_slash();
                true
            }
            b'U' => self.numbers::<2>(true).is_some(),
            b'V' => {
                if self.number(true).is_none() {
                    return Err(self.error(r"Bad number in \V command"));
                }
                self.skip_slash();
                true
            }
            _ => {
                let command = char::from(command);
                return Err(self.error(format!(r"Bad escape sequence (\{command})")));
            }
        };
        if !valid {
            let command = char::from(command);
            let message = format!(r"Bad number or missing terminator in \{command}");
            return Err(self.error(message));
        }
        Ok(())
    }

    /// The rest of `\F`: number, name, height, and width if it differs.
    fn font(&mut self) -> Result<(), AreaError> {
        if self.number(false).is_none_or(|font| font > LAST_FONT) {
            return Err(self.error(r"Bad font number in \F command"));
        }
        self.skip_spaces();
        let is_end = |b: &u8| matches!(b, b' ' | b'\t' | b'\n');
        self.skip_while(|b| !is_end(b));
        if !matches!(self.rest.first(), Some(b' ' | b'\t')) {
            return Err(self.error(r"Unexpected character in \F command"));
        }
        if !self.size() {
            return Err(self.error(r"Bad or missing font size in \F command"));
        }
        if !self.terminator() && (!self.size() || !self.terminator()) {
            return Err(self.error(r"Bad or missing font width in \F command"));
        }
        Ok(())
    }

    /// A number that can have a decimal point.
    fn size(&mut self) -> bool {
        self.skip_spaces();
        let digits = self.rest.iter();
        let length = digits
            .take_while(|b| b.is_ascii_digit() || **b == b'.')
            .count();
        let number = std::str::from_utf8(&self.rest[..length]);
        let valid = number.is_ok_and(|number| number.parse::<f64>().is_ok());
        if valid {
            self.skip(length);
        }
        valid
    }

    /// Exactly this many numbers.
    fn numbers<const N: usize>(&mut self, signed: bool) -> Option<[i32; N]> {
        let mut numbers = [0; N];
        for number in &mut numbers {
            *number = self.number(signed)?;
        }
        self.terminator().then_some(numbers)
    }

    fn last_number(&mut self, signed: bool) -> Option<i32> {
        self.numbers::<1>(signed).map(|[number]| number)
    }

    /// A whole number, with any spaces before it.
    fn number(&mut self, signed: bool) -> Option<i32> {
        self.skip_spaces();
        let sign = usize::from(signed && self.rest.first() == Some(&b'-'));
        let digits = self.rest[sign..].iter().take_while(|b| b.is_ascii_digit());
        let length = sign + digits.count();
        let number = std::str::from_utf8(&self.rest[..length]).ok()?;
        let number = number.parse().ok()?;
        self.skip(length);
        Some(number)
    }

    /// The new line or `/` after the numbers of a command.
    fn terminator(&mut self) -> bool {
        self.skip_spaces();
        let found = matches!(self.rest.first(), Some(b'\n' | b'/'));
        if found {
            self.skip(1);
        }
        found
    }

    fn skip(&mut self, count: usize) {
        self.rest = &self.rest[count.min(self.rest.len())..];
    }

    fn skip_while(&mut self, skipped: impl Fn(&u8) -> bool) {
        self.skip(self.rest.iter().take_while(|b| skipped(b)).count());
    }

    fn skip_spaces(&mut self) {
        self.skip_while(|b| matches!(b, b' ' | b'\t'));
    }

    fn skip_slash(&mut self) {
        if self.rest.first() == Some(&b'/') {
            self.skip(1);
        }
    }

    fn error(&self, message: impl Into<String>) -> AreaError {
        let read = &self.text[..self.text.len() - self.rest.len()];
        // A new line that was just read ends the line with the mistake.
        let read = read.strip_suffix(b"\n").unwrap_or(read);
        AreaError::AtLine {
            message: message.into(),
            line: 1 + read.iter().filter(|&&b| b == b'\n').count(),
        }
    }
}
