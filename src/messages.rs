//! `Messages` files: the text of menus, errors and interactive help.
//!
//! Each line is `token:value`. Lookup follows `!Draw`'s own code (`0x2f008`), not the
//! `MessageTrans` module, which it only uses to load the file.

use crate::drawfile::decode_latin1;

/// A menu, error or help text dictionary.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Messages {
    entries: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    /// Alternatives, any of which may contain `?` to match one character.
    tokens: Vec<String>,
    value: String,
}

impl Messages {
    /// Reads a file, in the way `!Draw` splits it into lines (`0x2ee90`).
    ///
    /// Any control character ends a line. Lines that are blank, or start with `#` or a
    /// space, are ignored, as are those with no colon.
    pub fn parse(bytes: &[u8]) -> Self {
        let entries = bytes
            .split(|&b| b < b' ')
            .filter(|line| !matches!(line.first(), None | Some(b'#' | b' ')))
            .filter_map(|line| {
                let line = decode_latin1(line);
                let (tokens, value) = line.split_once(':')?;
                Some(Entry {
                    tokens: tokens.split('/').map(str::to_owned).collect(),
                    value: value.to_owned(),
                })
            })
            .collect();
        Self { entries }
    }

    /// The text for a token. The first line that matches wins.
    pub fn get(&self, token: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|entry| entry.tokens.iter().any(|pattern| matches(pattern, token)))
            .map(|entry| entry.value.as_str())
    }

    /// The text for `token` or `token:default` (`0x2f108`).
    ///
    /// Without a match this is the default, or the token itself if there is none.
    pub fn lookup<'a>(&'a self, query: &'a str) -> &'a str {
        let (token, default) = query.split_once(':').unwrap_or((query, query));
        self.get(token).unwrap_or(default)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn matches(pattern: &str, token: &str) -> bool {
    pattern.chars().count() == token.chars().count()
        && pattern
            .chars()
            .zip(token.chars())
            .all(|(p, t)| p == '?' || p == t)
}

/// Removes the `####` that leaves room for an error number in some errors.
pub fn error_text(value: &str) -> &str {
    value.strip_prefix("####").unwrap_or(value)
}

/// One entry of a menu.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MenuItem {
    /// The name, with the shortcut that follows it in some menus.
    pub text: String,
    pub ticked: bool,
    pub shaded: bool,
    /// Moving right from the entry opens a dialog box.
    pub opens_dialog: bool,
    /// A dotted line follows the entry.
    pub separator_after: bool,
}

impl MenuItem {
    /// Separates the name from the shortcut after it: a last word that has at least
    /// two spaces before it, or starts with `^` for Ctrl or `\u{8b}` for Shift.
    pub fn name_and_shortcut(&self) -> (&str, Option<&str>) {
        match self.text.rsplit_once(' ') {
            Some((name, last)) if name.ends_with(' ') || last.starts_with(['^', '\u{8b}']) => {
                (name.trim_end(), Some(last))
            }
            _ => (&self.text, None),
        }
    }
}

/// Splits up a menu description, such as `>Info,New view|Undo  F8` (`0x35cdc`).
///
/// Entries are separated by commas, or by `|` to draw a line between them. Before the
/// name, `!` ticks an entry, `~` shades it and `>` gives it a dialog box.
pub fn parse_menu(description: &str) -> Vec<MenuItem> {
    let mut items = Vec::new();
    for part in description.split_inclusive([',', '|']) {
        let separator_after = part.ends_with('|');
        let part = part.strip_suffix([',', '|']).unwrap_or(part);
        let text = part.trim_start_matches(['!', '~', '>', '#', ' ']);
        let flags = &part[..part.len() - text.len()];
        items.push(MenuItem {
            text: text.to_owned(),
            ticked: flags.contains('!'),
            shaded: flags.contains('~'),
            opens_dialog: flags.contains('>'),
            separator_after,
        });
    }
    items
}

/// Expands interactive help text, which `!Draw` leaves to the Help application.
///
/// The phrases are from Help's own `Messages` file. Unknown escapes are left alone.
pub fn expand_help(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['\\', '|']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let (len, expansion) = help_escape(rest);
        out.push_str(expansion);
        rest = &rest[len..];
    }
    out + rest
}

/// The length of the escape at the start of `text`, and what it stands for.
fn help_escape(text: &str) -> (usize, &str) {
    const ESCAPES: [(&str, &str); 14] = [
        (r"\S", "Click SELECT to "),
        (r"\R", "Move the pointer right to "),
        (r"\A", "Click ADJUST to "),
        (r"\T", "This is the "),
        (r"\G", "This option is greyed out because "),
        (r"\W", "This window is "),
        (r"\D", "Drag SELECT to "),
        (r"\d", "Drag ADJUST to "),
        (r"\w", "window"),
        (r"\s", "SELECT"),
        (r"\a", "ADJUST"),
        ("|M", "\n"),
        ("|m", "\n"),
        // Character 0x8B, the up arrow that stands for Shift.
        ("|!|K", "\u{8b}"),
    ];
    ESCAPES
        .into_iter()
        .find(|(escape, _)| text.starts_with(escape))
        .map_or((1, &text[..1]), |(escape, phrase)| (escape.len(), phrase))
}
