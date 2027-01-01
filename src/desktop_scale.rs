//! The scale of the desktop, for screens with a high resolution.
//!
//! winit takes the scale on X11 from the `Xft/DPI` setting. Xfce keeps its window scaling apart
//! from that, in `Gdk/WindowScalingFactor`, so winit draws at 1× there whatever the user chose.

use std::ffi::OsStr;
use x11rb::protocol::xproto::ConnectionExt;

/// The variable that replaces the scale that winit works out.
pub const SCALE_VARIABLE: &str = "WINIT_X11_SCALE_FACTOR";

/// `Xft/DPI` is in 1024ths, and 96 dpi is 1×.
const DPI_AT_1X: f64 = 96.0 * 1024.0;

/// The most to read of the settings, in words of 32 bits. They are usually under 1000.
const MAX_WORDS: u32 = 0x10000;

/// The value to give to [`SCALE_VARIABLE`], from its present value and the contents of
/// `_XSETTINGS_SETTINGS`. `None` if winit should be left to find the scale: the user chose one,
/// or winit gets it right. It then also follows changes while the program runs.
pub fn scale_to_set(present: Option<&OsStr>, settings: Option<&[u8]>) -> Option<f64> {
    // winit ignores an empty one.
    if present.is_some_and(|value| !value.is_empty()) {
        return None;
    }
    let settings = integer_settings(settings?)?;
    let setting = |name: &[u8]| {
        let found = settings.iter().find(|(found, _)| *found == name);
        found.map(|&(_, value)| value)
    };
    // Desktops with this one, such as GNOME, have already multiplied `Xft/DPI` by the scale.
    if setting(b"Gdk/UnscaledDPI").is_some() {
        return None;
    }
    let windows = setting(b"Gdk/WindowScalingFactor").filter(|&scale| scale > 1)?;
    let fonts = setting(b"Xft/DPI")
        .filter(|&dpi| dpi > 0)
        .map_or(1.0, |dpi| f64::from(dpi) / DPI_AT_1X);
    Some(f64::from(windows) * fonts)
}

/// The contents of `_XSETTINGS_SETTINGS` on the default screen, if a desktop provides them.
pub fn read_settings() -> Option<Vec<u8>> {
    let (connection, screen) = x11rb::connect(None).ok()?;
    let atom = |name: String| {
        let reply = connection.intern_atom(false, name.as_bytes()).ok()?.reply();
        Some(reply.ok()?.atom)
    };
    let selection = atom(format!("_XSETTINGS_S{screen}"))?;
    let property = atom("_XSETTINGS_SETTINGS".to_owned())?;
    let owner = connection
        .get_selection_owner(selection)
        .ok()?
        .reply()
        .ok()?;
    if owner.owner == x11rb::NONE {
        return None;
    }
    let reply = connection
        .get_property(false, owner.owner, property, property, 0, MAX_WORDS)
        .ok()?
        .reply()
        .ok()?;
    Some(reply.value)
}

/// The names and values of the settings that are integers. `None` if the data is not valid.
fn integer_settings(data: &[u8]) -> Option<Vec<(&[u8], i32)>> {
    const INTEGER: u8 = 0;
    const STRING: u8 = 1;
    const COLOUR: u8 = 2;

    let mut reader = Reader {
        big_endian: *data.first()? == 1,
        rest: data,
    };
    // The byte order with padding, and a serial number.
    reader.take(8)?;
    let count = reader.u32()?;
    let mut integers = Vec::new();
    for _ in 0..count {
        let kind = reader.take(2)?[0];
        let length = reader.u16()?;
        let name = reader.padded(length.into())?;
        // A serial number.
        reader.take(4)?;
        match kind {
            INTEGER => integers.push((name, reader.u32()? as i32)),
            STRING => {
                let length = reader.u32()?;
                reader.padded(length as usize)?;
            }
            COLOUR => {
                reader.take(8)?;
            }
            _ => return None,
        }
    }
    Some(integers)
}

struct Reader<'a> {
    big_endian: bool,
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.rest.split_at_checked(length)?;
        self.rest = rest;
        Some(taken)
    }

    /// Text, with padding after it to a whole word.
    fn padded(&mut self, length: usize) -> Option<&'a [u8]> {
        let text = self.take(length)?;
        self.take(length.wrapping_neg() % 4)?;
        Some(text)
    }

    fn u16(&mut self) -> Option<u16> {
        let bytes = self.take(2)?.try_into().ok()?;
        Some(if self.big_endian {
            u16::from_be_bytes(bytes)
        } else {
            u16::from_le_bytes(bytes)
        })
    }

    fn u32(&mut self) -> Option<u32> {
        let bytes = self.take(4)?.try_into().ok()?;
        Some(if self.big_endian {
            u32::from_be_bytes(bytes)
        } else {
            u32::from_le_bytes(bytes)
        })
    }
}
