//! The keys for each command, in one table that also gives the names shown in menus.

use crate::history::Tool;
use crate::view::ViewCommand;
use egui::{Key, Modifiers};

/// Something that a key does. Most are in a menu too.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    Open,
    Insert,
    SaveAs,
    Undo,
    Redo,
    Tool(Tool),
    View(ViewCommand),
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
            Self::Open
                | Self::Insert
                | Self::SaveAs
                | Self::Undo
                | Self::Redo
                | Self::Tool(_)
                | Self::View(_)
        )
    }
}

const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;
const CTRL: Modifiers = Modifiers::CTRL;
const CTRL_SHIFT: Modifiers = Modifiers::CTRL.plus(Modifiers::SHIFT);

/// Menus show the first key of each command.
const SHORTCUTS: &[(Modifiers, Key, Command)] = &[
    (CTRL, Key::O, Command::Open),
    (NONE, Key::F2, Command::Open),
    (SHIFT, Key::F2, Command::Insert),
    (NONE, Key::F3, Command::SaveAs),
    (NONE, Key::F8, Command::Undo),
    (NONE, Key::F9, Command::Redo),
    (NONE, Key::F6, Command::Tool(Tool::Select)),
    (CTRL, Key::F7, Command::Tool(Tool::Text)),
    (CTRL, Key::W, Command::View(ViewCommand::ZoomIn)),
    (CTRL, Key::Q, Command::View(ViewCommand::ZoomOut)),
    (CTRL, Key::R, Command::View(ViewCommand::ZoomPrevious)),
    (
        CTRL,
        Key::L,
        Command::View(ViewCommand::ToggleZoomLockByKey),
    ),
    (NONE, Key::F1, Command::View(ViewCommand::ToggleGridShown)),
    (SHIFT, Key::F1, Command::View(ViewCommand::ToggleGridLock)),
    (CTRL, Key::A, Command::SelectAll),
    (NONE, Key::F5, Command::SelectAll),
    (CTRL, Key::Z, Command::ClearSelection),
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
    (CTRL, Key::S, Command::SnapToGrid),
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

/// The text of a menu entry, with the key for its command if there is one.
pub fn label(text: &str, command: Command) -> String {
    let shortcut = SHORTCUTS.iter().find(|(_, _, c)| *c == command);
    let Some((modifiers, key, _)) = shortcut else {
        return text.to_owned();
    };
    let ctrl = if modifiers.ctrl { "Ctrl+" } else { "" };
    let shift = if modifiers.shift { "Shift+" } else { "" };
    format!("{text}  {ctrl}{shift}{}", key.name())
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
