//! The keys for each command, in one table that also gives the names shown in menus.
//!
//! Some differ from `!Draw` on purpose, to be those of other programs: see `docs/fixes.md`.

use crate::history::Tool;
use crate::view::ViewCommand;
use egui::{Key, Modifiers};

/// Something that a key does. Most are in a menu too.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    New,
    Open,
    Insert,
    /// Saves to the file that was opened or saved last, or asks if there is none.
    Save,
    SaveAs,
    Quit,
    /// Removes the last letter instead while a line of text is being typed.
    Undo,
    /// The same, but like `!Draw` it does nothing while there is a text caret.
    UndoStep,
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
                | Self::Open
                | Self::Insert
                | Self::Save
                | Self::SaveAs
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
    (CTRL, Key::O, Command::Open),
    (NONE, Key::F2, Command::Open),
    (SHIFT, Key::F2, Command::Insert),
    (CTRL, Key::S, Command::Save),
    (CTRL_SHIFT, Key::S, Command::SaveAs),
    (NONE, Key::F3, Command::SaveAs),
    (CTRL, Key::Q, Command::Quit),
    (CTRL, Key::W, Command::Quit),
    (CTRL, Key::Z, Command::Undo),
    (NONE, Key::F8, Command::UndoStep),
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
    (
        CTRL,
        Key::L,
        Command::View(ViewCommand::ToggleZoomLockByKey),
    ),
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

/// The command for a key, with exactly these modifiers.
pub fn command(modifiers: Modifiers, key: Key) -> Option<Command> {
    let held = |m: Modifiers| (m.ctrl, m.shift, m.alt);
    SHORTCUTS
        .iter()
        .find(|(m, k, _)| *k == key && held(*m) == held(modifiers))
        .map(|&(_, _, command)| command)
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
    let (modifiers, key, _) = SHORTCUTS.iter().find(|(_, _, c)| *c == command)?;
    let ctrl = if modifiers.ctrl { "Ctrl+" } else { "" };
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
}
