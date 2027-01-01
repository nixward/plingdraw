//! The scale of the desktop, for screens with a high resolution.
//!
//! winit takes the scale on X11 from the `Xft/DPI` setting. Xfce keeps its window scaling apart
//! from that, in `Gdk/WindowScalingFactor`, so winit draws at 1× there whatever the user chose.

use std::ffi::OsStr;
use x11rb::connection::Connection;
use x11rb::errors::ReplyOrIdError;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{Atom, ChangeWindowAttributesAux, ConnectionExt, EventMask};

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
    if is_chosen(present) {
        return None;
    }
    let scale = Scale::of(settings?)?;
    (scale.windows > 1.0).then_some(scale.windows * scale.fonts)
}

/// Whether the user chose the scale with [`SCALE_VARIABLE`].
pub fn is_chosen(present: Option<&OsStr>) -> bool {
    // winit ignores an empty one.
    present.is_some_and(|value| !value.is_empty())
}

/// How much larger than winit makes it everything should be, after the settings have changed.
///
/// `set` is what [`scale_to_set`] returned at the start. winit keeps to that for as long as the
/// program runs. Without it, winit follows the size of the fonts, but not the window scaling.
/// `None` if the settings cannot be read, and then nothing should change.
pub fn zoom_after_change(set: Option<f64>, settings: &[u8]) -> Option<f32> {
    let scale = Scale::of(settings)?;
    let by_winit = set.unwrap_or(scale.fonts);
    Some((scale.windows * scale.fonts / by_winit) as f32)
}

/// What the desktop says about its scale.
struct Scale {
    /// Xfce's window scaling, or 1 if winit does not need to be told.
    windows: f64,
    /// From `Xft/DPI`.
    fonts: f64,
}

impl Scale {
    fn of(settings: &[u8]) -> Option<Self> {
        let settings = integer_settings(settings)?;
        let setting = |name: &[u8]| {
            let found = settings.iter().find(|(found, _)| *found == name);
            found.map(|&(_, value)| value)
        };
        // Desktops with this one, such as GNOME, have already multiplied `Xft/DPI` by the scale.
        let has_both = setting(b"Gdk/UnscaledDPI").is_some();
        let windows = setting(b"Gdk/WindowScalingFactor").filter(|&scale| scale > 1 && !has_both);
        let fonts = setting(b"Xft/DPI").filter(|&dpi| dpi > 0);
        Some(Self {
            windows: windows.map_or(1.0, f64::from),
            fonts: fonts.map_or(1.0, |dpi| f64::from(dpi) / DPI_AT_1X),
        })
    }
}

/// The contents of `_XSETTINGS_SETTINGS` on the default screen, if a desktop provides them.
pub fn read_settings() -> Option<Vec<u8>> {
    Settings::connect(SELECTION).ok()?.read().ok()?
}

/// Calls `changed` with the new settings each time they change. Returns only if the connection to
/// the X server is lost, so it needs a thread to itself.
pub fn watch_settings(changed: impl FnMut(&[u8])) -> Result<(), ReplyOrIdError> {
    watch(SELECTION, changed)
}

/// The start of the name of the selection that the program with the settings owns. The number of
/// the screen follows.
const SELECTION: &str = "_XSETTINGS_S";

fn watch(selection: &str, mut changed: impl FnMut(&[u8])) -> Result<(), ReplyOrIdError> {
    let settings = Settings::connect(selection)?;
    // It says so here when it starts.
    let events = ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY);
    let connection = &settings.connection;
    connection.change_window_attributes(settings.root, &events)?;
    let mut last = settings.follow()?;
    loop {
        let now = match connection.wait_for_event()? {
            Event::PropertyNotify(event) if event.atom == settings.property => settings.read()?,
            // The program with the settings has started again.
            Event::ClientMessage(event) if event.type_ == settings.manager => settings.follow()?,
            _ => continue,
        };
        // Without the settings, the last ones are still the best guess.
        if let Some(now) = now
            && last.as_ref() != Some(&now)
        {
            changed(&now);
            last = Some(now);
        }
    }
}

/// A connection to the program that has the settings of the desktop.
struct Settings {
    connection: x11rb::rust_connection::RustConnection,
    root: u32,
    selection: Atom,
    property: Atom,
    manager: Atom,
}

impl Settings {
    fn connect(selection: &str) -> Result<Self, ReplyOrIdError> {
        let (connection, screen) =
            x11rb::connect(None).map_err(|_| x11rb::errors::ConnectionError::UnknownError)?;
        let root = connection.setup().roots[screen].root;
        let atom = |name: &str| -> Result<Atom, ReplyOrIdError> {
            Ok(connection
                .intern_atom(false, name.as_bytes())?
                .reply()?
                .atom)
        };
        Ok(Self {
            selection: atom(&format!("{selection}{screen}"))?,
            property: atom("_XSETTINGS_SETTINGS")?,
            manager: atom("MANAGER")?,
            root,
            connection,
        })
    }

    fn owner(&self) -> Result<u32, ReplyOrIdError> {
        let owner = self.connection.get_selection_owner(self.selection)?;
        Ok(owner.reply()?.owner)
    }

    /// The settings now. `None` if no program has them, or it has just stopped.
    fn read(&self) -> Result<Option<Vec<u8>>, ReplyOrIdError> {
        let owner = self.owner()?;
        if owner == x11rb::NONE {
            return Ok(None);
        }
        let property = self.property;
        let reply = self
            .connection
            .get_property(false, owner, property, property, 0, MAX_WORDS)?;
        match reply.reply() {
            Ok(reply) => Ok(Some(reply.value)),
            Err(x11rb::errors::ReplyError::X11Error(_)) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// Asks to be told when the settings change, then reads them.
    fn follow(&self) -> Result<Option<Vec<u8>>, ReplyOrIdError> {
        let owner = self.owner()?;
        if owner != x11rb::NONE {
            let events = ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE);
            // The window may have just been closed. The error is then an event, which is ignored.
            self.connection.change_window_attributes(owner, &events)?;
        }
        self.read()
    }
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
