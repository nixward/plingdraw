//! The keys for each command, in one table that also gives the names shown in menus.
//!
//! Some differ from `!Draw` on purpose, to be those of other programs: see `docs/fixes.md`.

use crate::history::Tool;
use crate::path_menu::MenuEntry;
use crate::save_part::SavedPart;
use crate::view::ViewCommand;
use egui::{Key, Modifiers};

/// Something that a key does. Most are in a menu too.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    New,
    /// Opens an empty window next to this one.
    NewWindow,
    /// Opens another window on the same drawing.
    NewView,
    /// Closes this window on the drawing, or quits if there is no other.
    CloseWindow,
    Open,
    Insert,
    /// Saves to the file that was opened or saved last, or asks if there is none.
    Save,
    SaveAs,
    /// Saves what is selected, or something in it.
    SavePart(SavedPart),
    Print,
    Quit,
    /// Removes the last letter instead while a line of text is being typed, and reverses the last
    /// change to the points while they are edited. `!Draw` does neither: see `docs/fixes.md`.
    Undo,
    Redo,
    Tool(Tool),
    /// The line or curve tool, open or closed as Auto-close says.
    Path {
        curved: bool,
    },
    View(ViewCommand),
    /// Shows or hides the toolbox.
    Toolbox,
    SelectAll,
    ClearSelection,
    /// Zooms to 1:1 instead if nothing is selected, as both have the same key.
    Duplicate,
    Cut,
    Copy,
    Paste,
    Delete,
    /// Edits the points of the selected path, or the selected text.
    Edit,
    Front,
    Back,
    Group,
    Ungroup,
    SnapToGrid,
    /// Lines objects up as the last time.
    Justify,
}

impl Command {
    /// Whether the key belongs to a box in a menu while something is being typed there.
    pub fn is_editing(self) -> bool {
        !matches!(
            self,
            Self::New
                | Self::NewWindow
                | Self::NewView
                | Self::CloseWindow
                | Self::Open
                | Self::Insert
                | Self::Save
                | Self::SaveAs
                | Self::SavePart(_)
                | Self::Print
                | Self::Quit
                | Self::Tool(_)
                | Self::Path { .. }
                | Self::View(_)
                | Self::Toolbox
        )
    }
}

const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;
const CTRL: Modifiers = Modifiers::CTRL;
const CTRL_SHIFT: Modifiers = Modifiers::CTRL.plus(Modifiers::SHIFT);

/// Menus show the first key of each command.
const SHORTCUTS: &[(Modifiers, Key, Command)] = &[
    (CTRL, Key::N, Command::New),
    (CTRL_SHIFT, Key::N, Command::NewWindow),
    (CTRL, Key::O, Command::Open),
    (NONE, Key::F2, Command::Open),
    (SHIFT, Key::F2, Command::Insert),
    (CTRL, Key::S, Command::Save),
    (CTRL_SHIFT, Key::S, Command::SaveAs),
    (NONE, Key::F3, Command::SaveAs),
    (SHIFT, Key::F3, Command::SavePart(SavedPart::Selection)),
    // The menu of `!Draw` has this key for JPEGs as well.
    (CTRL, Key::F3, Command::SavePart(SavedPart::Sprites)),
    (CTRL_SHIFT, Key::F3, Command::SavePart(SavedPart::TextArea)),
    // `!Draw` uses the Print key, which the desktop keeps for pictures of the screen.
    (CTRL, Key::P, Command::Print),
    (CTRL, Key::Q, Command::Quit),
    (CTRL, Key::W, Command::CloseWindow),
    (CTRL, Key::Z, Command::Undo),
    (NONE, Key::F8, Command::Undo),
    (CTRL_SHIFT, Key::Z, Command::Redo),
    (CTRL, Key::Y, Command::Redo),
    (NONE, Key::F9, Command::Redo),
    (NONE, Key::F6, Command::Tool(Tool::Select)),
    (CTRL, Key::F7, Command::Tool(Tool::Text)),
    (CTRL, Key::F8, Command::Path { curved: true }),
    (CTRL, Key::F9, Command::Path { curved: false }),
    // Plus needs Shift on some keyboards, and has a key of its own on others.
    (CTRL, Key::Plus, Command::View(ViewCommand::ZoomIn)),
    (CTRL_SHIFT, Key::Plus, Command::View(ViewCommand::ZoomIn)),
    (CTRL, Key::Equals, Command::View(ViewCommand::ZoomIn)),
    (CTRL_SHIFT, Key::Equals, Command::View(ViewCommand::ZoomIn)),
    (CTRL, Key::Minus, Command::View(ViewCommand::ZoomOut)),
    (CTRL, Key::Num0, Command::View(ViewCommand::ZoomReset)),
    (CTRL, Key::R, Command::View(ViewCommand::ZoomPrevious)),
    (CTRL, Key::L, Command::View(ViewCommand::ToggleZoomLock)),
    (NONE, Key::F1, Command::View(ViewCommand::ToggleGridShown)),
    (SHIFT, Key::F1, Command::View(ViewCommand::ToggleGridLock)),
    (CTRL, Key::F1, Command::Toolbox),
    (CTRL, Key::A, Command::SelectAll),
    (NONE, Key::F5, Command::SelectAll),
    (SHIFT, Key::F6, Command::ClearSelection),
    (CTRL, Key::D, Command::Duplicate),
    // `egui` reports these three as events of their own, which the app turns into commands.
    (CTRL, Key::X, Command::Cut),
    (CTRL, Key::C, Command::Copy),
    (CTRL, Key::V, Command::Paste),
    (NONE, Key::F7, Command::Copy),
    (NONE, Key::Delete, Command::Delete),
    (NONE, Key::Backspace, Command::Delete),
    (CTRL, Key::K, Command::Delete),
    (SHIFT, Key::F8, Command::Delete),
    (CTRL, Key::E, Command::Edit),
    (CTRL, Key::F6, Command::Edit),
    (CTRL, Key::F, Command::Front),
    (CTRL, Key::F4, Command::Front),
    (CTRL, Key::B, Command::Back),
    (CTRL_SHIFT, Key::F4, Command::Back),
    (CTRL, Key::G, Command::Group),
    (NONE, Key::F4, Command::Group),
    (CTRL, Key::U, Command::Ungroup),
    (SHIFT, Key::F4, Command::Ungroup),
    (SHIFT, Key::F5, Command::SnapToGrid),
    (CTRL, Key::J, Command::Justify),
    (CTRL, Key::F5, Command::Justify),
];

/// The keys that do something else while the points of a path are edited (`0x1c554`).
const POINT_SHORTCUTS: &[(Modifiers, Key, MenuEntry)] = &[
    (CTRL, Key::F8, MenuEntry::ChangeToCurve),
    (CTRL, Key::F9, MenuEntry::ChangeToLine),
    (NONE, Key::F7, MenuEntry::AddPoint),
    // `egui` reports this as an event of its own.
    (CTRL, Key::C, MenuEntry::AddPoint),
    (NONE, Key::Delete, MenuEntry::DeleteSegment),
    (NONE, Key::Backspace, MenuEntry::DeleteSegment),
    (CTRL, Key::K, MenuEntry::DeleteSegment),
    (SHIFT, Key::F8, MenuEntry::DeleteSegment),
    (NONE, Key::F5, MenuEntry::EnterCoordinate),
    (SHIFT, Key::F5, MenuEntry::SnapToGrid),
];

/// Whether Ctrl is held, or Cmd on macOS. Ctrl works there too, for the function keys.
pub(crate) fn has_ctrl(modifiers: Modifiers) -> bool {
    modifiers.ctrl || modifiers.mac_cmd
}

/// The command for a key, with exactly these modifiers.
pub fn command(modifiers: Modifiers, key: Key) -> Option<Command> {
    find(SHORTCUTS, modifiers, key)
}

/// What a key does to the point that is picked, while the points of a path are edited.
pub fn point_entry(modifiers: Modifiers, key: Key) -> Option<MenuEntry> {
    find(POINT_SHORTCUTS, modifiers, key)
}

fn find<T: Copy>(table: &[(Modifiers, Key, T)], modifiers: Modifiers, key: Key) -> Option<T> {
    // macOS has shortcuts of its own with both, such as Ctrl+Cmd+F.
    if modifiers.ctrl && modifiers.mac_cmd {
        return None;
    }
    let held = |m: Modifiers| (has_ctrl(m), m.shift, m.alt);
    table
        .iter()
        .find(|(m, k, _)| *k == key && held(*m) == held(modifiers))
        .map(|&(_, _, found)| found)
}

/// A name with the key for its command, if there is one.
pub fn label(text: &str, command: Command) -> String {
    match key_name(command) {
        Some(key) => format!("{text}  {key}"),
        None => text.to_owned(),
    }
}

/// The first key for a command, as it is shown in menus.
pub fn key_name(command: Command) -> Option<String> {
    first_key(SHORTCUTS, command)
}

/// The same for the menu about a point.
pub fn point_key_name(entry: MenuEntry) -> Option<String> {
    first_key(POINT_SHORTCUTS, entry)
}

fn first_key<T: PartialEq>(table: &[(Modifiers, Key, T)], wanted: T) -> Option<String> {
    let (modifiers, key, _) = table.iter().find(|(_, _, found)| *found == wanted)?;
    let ctrl = match modifiers.ctrl {
        true if cfg!(target_os = "macos") => "Cmd+",
        true => "Ctrl+",
        false => "",
    };
    let shift = if modifiers.shift { "Shift+" } else { "" };
    Some(format!("{ctrl}{shift}{}", key.name()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_key_has_one_command() {
        for (index, (modifiers, key, _)) in SHORTCUTS.iter().enumerate() {
            let mut rest = SHORTCUTS[index + 1..].iter();
            assert!(
                rest.all(|(m, k, _)| (m, k) != (modifiers, key)),
                "{modifiers:?} {key:?}"
            );
        }
    }

    #[test]
    fn cmd_is_ctrl_on_macos() {
        // As `egui` reports it there.
        let cmd = Modifiers::MAC_CMD | Modifiers::COMMAND;
        assert_eq!(command(cmd, Key::S), Some(Command::Save));
        assert_eq!(command(cmd | SHIFT, Key::Z), Some(Command::Redo));
        assert_eq!(command(CTRL, Key::F4), Some(Command::Front));
        assert_eq!(command(cmd | CTRL, Key::F), None);
        assert_eq!(command(NONE, Key::S), None);
    }
}
