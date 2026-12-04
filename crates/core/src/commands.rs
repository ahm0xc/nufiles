//! The commands the file list and sidebar offer in their context menus and
//! command palette, as plain data. Running them is the UI's job.

/// One menu item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CommandDefinition<Id> {
    pub id: Id,
    pub label: &'static str,
    /// The shortcut shown beside the label, such as `Cmd+X`.
    pub accelerator: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileCommandId {
    Open,
    OpenTerminal,
    Reveal,
    Cut,
    Copy,
    Duplicate,
    Rename,
    CopyPath,
    Trash,
    NewFolder,
    Paste,
    PasteMove,
}

impl FileCommandId {
    /// The id the Electron app used, such as `open-terminal`.
    pub fn as_str(self) -> &'static str {
        match self {
            FileCommandId::Open => "open",
            FileCommandId::OpenTerminal => "open-terminal",
            FileCommandId::Reveal => "reveal",
            FileCommandId::Cut => "cut",
            FileCommandId::Copy => "copy",
            FileCommandId::Duplicate => "duplicate",
            FileCommandId::Rename => "rename",
            FileCommandId::CopyPath => "copy-path",
            FileCommandId::Trash => "trash",
            FileCommandId::NewFolder => "new-folder",
            FileCommandId::Paste => "paste",
            FileCommandId::PasteMove => "paste-move",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FavoriteCommandId {
    Open,
    Reveal,
    OpenTerminal,
    CopyPath,
    Remove,
    RestoreDefaults,
}

impl FavoriteCommandId {
    /// The id the Electron app used, such as `restore-defaults`.
    pub fn as_str(self) -> &'static str {
        match self {
            FavoriteCommandId::Open => "open",
            FavoriteCommandId::Reveal => "reveal",
            FavoriteCommandId::OpenTerminal => "open-terminal",
            FavoriteCommandId::CopyPath => "copy-path",
            FavoriteCommandId::Remove => "remove",
            FavoriteCommandId::RestoreDefaults => "restore-defaults",
        }
    }
}

const fn command<Id>(
    id: Id,
    label: &'static str,
    accelerator: Option<&'static str>,
) -> CommandDefinition<Id> {
    CommandDefinition {
        id,
        label,
        accelerator,
    }
}

/// The menu for selected entries, in separator-delimited groups.
pub const ENTRY_COMMAND_GROUPS: &[&[CommandDefinition<FileCommandId>]] = &[
    &[
        command(FileCommandId::Open, "Open", None),
        command(FileCommandId::OpenTerminal, "Open in Terminal", None),
        command(FileCommandId::Reveal, "Reveal in Finder", None),
    ],
    &[
        command(FileCommandId::Cut, "Cut", Some("Cmd+X")),
        command(FileCommandId::Copy, "Copy", Some("Cmd+C")),
        command(FileCommandId::Duplicate, "Duplicate", None),
        // No accelerator: a native menu treats every accelerator as a key
        // equivalent while it is open, so "Enter" here would fire Rename instead
        // of choosing the highlighted item. Enter already renames in the list.
        command(FileCommandId::Rename, "Rename", None),
    ],
    &[command(FileCommandId::CopyPath, "Copy Path", None)],
    &[command(
        FileCommandId::Trash,
        "Move to Trash",
        Some("Cmd+Backspace"),
    )],
];

/// The menu for the empty space in a folder.
pub const BACKGROUND_COMMAND_GROUPS: &[&[CommandDefinition<FileCommandId>]] = &[
    &[
        command(FileCommandId::NewFolder, "New Folder", None),
        command(FileCommandId::Paste, "Paste", Some("Cmd+V")),
        command(
            FileCommandId::PasteMove,
            "Move Item Here",
            Some("Cmd+Alt+V"),
        ),
    ],
    &[
        command(FileCommandId::Reveal, "Reveal in Finder", None),
        command(FileCommandId::OpenTerminal, "Open in Terminal", None),
    ],
];

/// The menu for a sidebar favorite.
pub const FAVORITE_COMMAND_GROUPS: &[&[CommandDefinition<FavoriteCommandId>]] = &[
    &[
        command(FavoriteCommandId::Open, "Open", None),
        command(FavoriteCommandId::Reveal, "Reveal in Finder", None),
        command(FavoriteCommandId::OpenTerminal, "Open in Terminal", None),
    ],
    &[command(FavoriteCommandId::CopyPath, "Copy Path", None)],
    &[command(
        FavoriteCommandId::Remove,
        "Remove from Sidebar",
        None,
    )],
];

/// The menu for the empty space under the favorites.
pub const SIDEBAR_COMMAND_GROUPS: &[&[CommandDefinition<FavoriteCommandId>]] = &[&[command(
    FavoriteCommandId::RestoreDefaults,
    "Restore Default Items",
    None,
)]];

/// Greyed-out commands stay in the menu but cannot be picked: Rename needs
/// exactly one selected entry.
pub fn is_file_command_disabled(id: FileCommandId, selection_count: usize) -> bool {
    id == FileCommandId::Rename && selection_count != 1
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn no_command_is_bound_to_enter_and_none_is_listed_twice() {
        for groups in [ENTRY_COMMAND_GROUPS, BACKGROUND_COMMAND_GROUPS] {
            let commands: Vec<_> = groups.iter().flat_map(|group| group.iter()).collect();
            let ids: HashSet<_> = commands.iter().map(|command| command.id).collect();

            assert_eq!(ids.len(), commands.len());

            for command in commands {
                let accelerator = command.accelerator.unwrap_or("").to_lowercase();
                let key = accelerator.rsplit('+').next().unwrap_or("");

                assert!(key != "enter" && key != "return", "{command:?}");
            }
        }
    }

    #[test]
    fn rename_needs_exactly_one_entry() {
        assert!(is_file_command_disabled(FileCommandId::Rename, 0));
        assert!(!is_file_command_disabled(FileCommandId::Rename, 1));
        assert!(is_file_command_disabled(FileCommandId::Rename, 2));
        assert!(!is_file_command_disabled(FileCommandId::Trash, 2));
    }

    #[test]
    fn ids_match_the_electron_app() {
        assert_eq!(FileCommandId::PasteMove.as_str(), "paste-move");
        assert_eq!(
            FavoriteCommandId::RestoreDefaults.as_str(),
            "restore-defaults"
        );
    }
}
