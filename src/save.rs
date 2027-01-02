//! Saving a drawing, ported from `!Draw` 1.47 (`0x1594c`).

use crate::clipboard::{for_each_font, is_pasted};
use crate::drawfile::{
    DRAW_MAJOR_VERSION, DrawBBox, DrawDocument, DrawObject, FontEntry, OptionsObject,
};
use crate::fonts::DrawingFonts;
use crate::history::Tool;
use crate::object_type::{TAGGED, TEXT_AREA};
use crate::path_entry::PathTool;
use crate::platform;
use crate::selection::selectable_bbox;
use crate::shape_entry::ShapeTool;
use crate::text_area::uses_font;
use crate::transform::union;
use crate::view::View;
use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Seek, Write};
use std::path::{Path, PathBuf};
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
        let (device, inode) = platform::file_identity(file);
        Some(Self {
            modified: modified.duration_since(UNIX_EPOCH).unwrap_or_default(),
            length: file.len(),
            device,
            inode,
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
    let path = without_links(path)?;
    let existing = match fs::metadata(&path) {
        Ok(metadata) if !metadata.is_file() => {
            return Err(io::Error::other("there is something else with that name"));
        }
        // Replacing it needs no permission for the file itself.
        Ok(metadata) if metadata.permissions().readonly() => {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "the file is read-only",
            ));
        }
        Ok(metadata) => Some(metadata.permissions()),
        Err(_) => None,
    };
    let exists = existing.is_some();
    match replace(&path, bytes, existing) {
        // The user can change the file, but not what is in its directory.
        Err(error) if exists && error.kind() == io::ErrorKind::PermissionDenied => {
            overwrite(&path, bytes)
        }
        written => written,
    }
}

/// What a link points to, so that the link stays. There may be nothing there yet.
fn without_links(path: &Path) -> io::Result<PathBuf> {
    /// As many as Linux follows.
    const MAX_LINKS: usize = 40;
    if let Ok(path) = fs::canonicalize(path) {
        return Ok(path);
    }
    let mut path = path.to_path_buf();
    for _ in 0..MAX_LINKS {
        let Ok(to) = fs::read_link(&path) else {
            return Ok(path);
        };
        // Where it points is counted from where it is.
        path = path.with_file_name("").join(to);
    }
    Err(io::Error::other("there are too many links"))
}

/// Writes another file, which then takes the place of the one at `path`.
fn replace(
    path: &Path,
    bytes: &[u8],
    existing: Option<fs::Permissions>,
) -> io::Result<Option<Stamp>> {
    if path.file_name().is_none() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let (new, mut file) = create_beside(path, existing.is_some())?;
    let written = fill(&mut file, bytes, existing).and_then(|stamp| {
        fs::rename(&new, path)?;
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

/// Creates a file with a short name of its own, as that of the drawing can be as long as names can
/// be. One that is there already was left behind by a program that stopped.
fn create_beside(path: &Path, replaces: bool) -> io::Result<(PathBuf, File)> {
    let mut number = 0;
    loop {
        let name = format!(".plingdraw-{}-{number}.new", std::process::id());
        let new = path.with_file_name(name);
        match create(&new, replaces) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists && number < 100 => {
                number += 1;
            }
            file => return Ok((new, file?)),
        }
    }
}

/// Writes over the contents of a file. They are put back if that fails, but not if the computer stops
/// in the middle.
fn overwrite(path: &Path, bytes: &[u8]) -> io::Result<Option<Stamp>> {
    let before = fs::read(path)?;
    let mut file = OpenOptions::new().write(true).open(path)?;
    let mut put = |bytes: &[u8]| {
        file.rewind()?;
        file.write_all(bytes)?;
        file.set_len(bytes.len() as u64)?;
        file.sync_all()?;
        Ok(Stamp::new(&file.metadata()?))
    };
    let written = put(bytes);
    if written.is_err() {
        let _ = put(&before);
    }
    written
}

/// Creates the file that will replace another. Until it has the permissions of that one, nobody else
/// can read it, as the drawing may be private.
fn create(path: &Path, replaces: bool) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    if replaces {
        platform::make_file_private(&mut options);
    }
    options.open(path)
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

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn nobody_else_can_read_a_file_before_it_has_its_permissions() {
        let name = format!("plingdraw-create-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let file = create(&path, true).unwrap();
        let mode = file.metadata().unwrap().permissions().mode();
        fs::remove_file(path).unwrap();
        assert_eq!(mode & 0o077, 0, "{mode:o}");
    }
}
