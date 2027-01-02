//! The clipboard that programs on the desktop share, with objects in several formats.
//!
//! `egui` can only put text there. `!Draw` shares a DrawFile with other programs (`0x2b1a8`).

use crate::drawfile::{DrawDocument, DrawObject};
use crate::export::Format;
use crate::fonts::DrawingFonts;
use crate::platform;
use clipboard_rs::{Clipboard, ClipboardContent, ClipboardContext};

/// The type of a DrawFile, as `packaging/plingdraw.xml` tells the desktop.
pub const DRAWFILE: &str = "image/x-drawfile";
/// The X server refuses anything over 16 MB in one piece.
const MAX_BYTES: usize = 8 << 20;

/// Copied objects, in the formats that programs can ask for.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Copied {
    /// Says what was copied. It is different each time.
    pub text: String,
    /// Each with its media type.
    pub files: Vec<(&'static str, Vec<u8>)>,
}

impl Copied {
    /// Programs use the first format that they know.
    pub(crate) fn new(text: String, drawing: &DrawDocument) -> Self {
        let objects: &[DrawObject] = &drawing.objects;
        let fonts = DrawingFonts::new(objects);
        let exported = |format: Format| format.copy(objects, &fonts).ok();
        let files = [
            (DRAWFILE, Some(drawing.to_bytes())),
            ("image/svg+xml", exported(Format::Svg)),
            ("image/png", exported(Format::Png)),
        ];
        let files = files.into_iter().filter_map(|(kind, file)| {
            let file = file.filter(|file| file.len() <= MAX_BYTES)?;
            Some((kind, file))
        });
        Self {
            text,
            files: files.collect(),
        }
    }
}

pub trait DesktopClipboard {
    /// Replaces what is there. Returns whether it worked.
    fn set(&mut self, copied: Copied) -> bool;

    fn text(&mut self) -> Option<String>;

    /// The DrawFile, if there is one.
    fn drawing(&mut self) -> Option<Vec<u8>>;
}

/// The clipboard of the desktop.
pub struct SystemClipboard(ClipboardContext);

impl SystemClipboard {
    /// `None` if there is none, as on Linux without an X server.
    pub fn new() -> Option<Self> {
        ClipboardContext::new().ok().map(Self)
    }
}

impl DesktopClipboard for SystemClipboard {
    fn set(&mut self, copied: Copied) -> bool {
        let files = copied.files.into_iter();
        let files = files.map(|(kind, file)| {
            ClipboardContent::Other(platform::clipboard_name(kind).to_owned(), file)
        });
        let text = ClipboardContent::Text(copied.text);
        self.0
            .set(std::iter::once(text).chain(files).collect())
            .is_ok()
    }

    fn text(&mut self) -> Option<String> {
        self.0.get_text().ok()
    }

    fn drawing(&mut self) -> Option<Vec<u8>> {
        let name = platform::clipboard_name(DRAWFILE);
        // Programs can answer with nothing if they do not have it.
        let has = self.0.available_formats().ok()?;
        if !has.iter().any(|format| format == name) {
            return None;
        }
        let file = self.0.get_buffer(name).ok()?;
        (!file.is_empty()).then_some(file)
    }
}
