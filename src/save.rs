//! Saving a drawing, ported from `!Draw` 1.47 (`0x1594c`).

use crate::clipboard::{for_each_font, is_pasted};
use crate::drawfile::{
    DRAW_MAJOR_VERSION, DrawBBox, DrawDocument, DrawObject, FontEntry, OptionsObject,
};
use crate::fonts::DrawingFonts;
use crate::history::Tool;
use crate::object_type::{TAGGED, TEXT_AREA};
use crate::path_entry::PathTool;
use crate::selection::selectable_bbox;
use crate::shape_entry::ShapeTool;
use crate::text_area::uses_font;
use crate::transform::union;
use crate::view::View;
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// What goes in the file: the fonts used, the settings, then the objects (`0x157d0`).
pub fn document(
    objects: &[DrawObject],
    fonts: &DrawingFonts,
    view: &View,
    tool: Tool,
) -> DrawDocument {
    // The app does not use these settings for the toolbox and the undo buffer, so they stay.
    let options = objects.iter().find_map(|object| match object {
        DrawObject::Options(options) => Some(options.clone()),
        _ => None,
    });
    let mut options = options.unwrap_or_default();
    view.store(&mut options);
    options.entry_mode = match tool {
        Tool::Path(PathTool { curved, closed }) => 1 << (u32::from(curved) * 2 + u32::from(closed)),
        Tool::Shape(ShapeTool::Rectangle) => 1 << 4,
        Tool::Shape(ShapeTool::Ellipse) => 1 << 5,
        Tool::Text => 1 << 6,
        Tool::Select => 1 << 7,
    };
    // `!Draw` always saves an empty box here.
    options.bbox = OptionsObject::default().bbox;

    let mut drawn: Vec<_> = objects.iter().filter(is_pasted).cloned().collect();
    let bbox = union(drawn.iter().filter_map(selectable_bbox)).unwrap_or(DrawBBox {
        x0: 0,
        y0: 0,
        x1: 0,
        y1: 0,
    });

    let fonts = fonts_used(&mut drawn, fonts);
    let mut objects = Vec::with_capacity(drawn.len() + 3);
    if !fonts.is_empty() {
        objects.push(DrawObject::FontTable(fonts));
    }
    objects.push(DrawObject::Options(options));
    objects.push(view.grid().view_settings());
    objects.append(&mut drawn);
    DrawDocument {
        major_version: DRAW_MAJOR_VERSION,
        minor_version: 0,
        creator: *b"Draw        ",
        bbox,
        objects,
    }
}

/// The fonts that text uses (`0x156b4`). `!Draw` does not look in tagged objects, so with
/// those all fonts are kept: see `docs/fixes.md`.
pub(crate) fn fonts_used(objects: &mut [DrawObject], fonts: &DrawingFonts) -> Vec<FontEntry> {
    let keep_all = contains(objects, &|object_type, _| object_type == TAGGED);
    let mut used = BTreeSet::new();
    for_each_font(objects, &mut |font_id| {
        used.insert(*font_id);
    });
    let in_area = |name| {
        contains(objects, &|object_type, payload| {
            object_type == TEXT_AREA && uses_font(payload, name)
        })
    };
    let entries = fonts
        .names()
        .filter(|&(id, name)| keep_all || used.contains(&id) || in_area(name));
    entries
        .map(|(id, name)| FontEntry {
            id,
            name: name.to_owned(),
        })
        .collect()
}

/// Whether there is an object like this, by its type and contents, here or in a group.
fn contains(objects: &[DrawObject], matches: &dyn Fn(u32, &[u8]) -> bool) -> bool {
    objects.iter().any(|object| match object {
        DrawObject::Group(group) => contains(&group.children, matches),
        DrawObject::Raw {
            object_type,
            payload,
            ..
        } => matches(*object_type, payload),
        _ => false,
    })
}

/// Which version of a file is on the disc, to find out whether another program changed it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    /// Since 1970.
    modified: Duration,
    length: u64,
    device: u64,
    inode: u64,
}

impl Stamp {
    /// `None` if there is no such file, or if its file system does not say when it was changed.
    pub fn of(path: &Path) -> Option<Self> {
        Self::new(&fs::metadata(path).ok()?)
    }

    fn new(file: &fs::Metadata) -> Option<Self> {
        let modified: SystemTime = file.modified().ok()?;
        Some(Self {
            modified: modified.duration_since(UNIX_EPOCH).unwrap_or_default(),
            length: file.len(),
            device: file.dev(),
            inode: file.ino(),
        })
    }

    /// Numbers that [`Self::from_text`] can read.
    pub(crate) fn to_text(self) -> String {
        let (seconds, nanos) = (self.modified.as_secs(), self.modified.subsec_nanos());
        let (length, device, inode) = (self.length, self.device, self.inode);
        format!("{seconds} {nanos} {length} {device} {inode}")
    }

    pub(crate) fn from_text(text: &str) -> Option<Self> {
        let numbers: Result<Vec<u64>, _> = text.split(' ').map(str::parse).collect();
        let [seconds, nanos, length, device, inode] = numbers.ok()?[..] else {
            return None;
        };
        let nanos = u32::try_from(nanos).ok().filter(|&n| n < 1_000_000_000)?;
        Some(Self {
            modified: Duration::new(seconds, nanos),
            length,
            device,
            inode,
        })
    }
}

/// Writes a file so that, if anything goes wrong, one that was there before is not damaged.
/// Returns what is now on the disc.
pub fn write_file(path: &Path, bytes: &[u8]) -> io::Result<Option<Stamp>> {
    // Replaces what a link points to, not the link.
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    let existing = match fs::metadata(&path) {
        Ok(metadata) if !metadata.is_file() => {
            return Err(io::Error::other("there is something else with that name"));
        }
        // The rename below needs no permission for the file itself.
        Ok(metadata) if metadata.permissions().readonly() => {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "the file is read-only",
            ));
        }
        Ok(metadata) => Some(metadata.permissions()),
        Err(_) => None,
    };
    let mut new = OsString::from(".");
    new.push(name);
    new.push(format!(".{}.new", std::process::id()));
    let new = path.with_file_name(new);

    let mut file = OpenOptions::new().write(true).create_new(true).open(&new)?;
    let written = fill(&mut file, bytes, existing).and_then(|stamp| {
        fs::rename(&new, &path)?;
        Ok(stamp)
    });
    if written.is_err() {
        // The first error is the one to report.
        let _ = fs::remove_file(&new);
    } else if let Some(Ok(directory)) = path.parent().map(File::open) {
        // So that the new name is still there after a power cut. Some file systems cannot do this.
        let _ = directory.sync_all();
    }
    written
}

fn fill(
    file: &mut File,
    bytes: &[u8],
    permissions: Option<fs::Permissions>,
) -> io::Result<Option<Stamp>> {
    file.write_all(bytes)?;
    if let Some(permissions) = permissions {
        file.set_permissions(permissions)?;
    }
    file.sync_all()?;
    // Of this file, as another program could already have replaced it under its new name.
    Ok(Stamp::new(&file.metadata()?))
}
