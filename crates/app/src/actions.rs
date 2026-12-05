//! Every command the keyboard, the menu bar and the context menus can run,
//! and the keys that run them.

use gpui::{Action, App, KeyBinding, Menu, MenuItem, OsAction, SystemMenuType, actions};
use nufiles_core::ColumnKey;

actions!(
    nufiles,
    [
        // App and window.
        Quit,
        Hide,
        HideOthers,
        ShowAll,
        Minimize,
        Zoom,
        OpenSettings,
        CheckForUpdates,
        CloseWindow,
        // Workspace.
        Search,
        ToggleSidebar,
        ToggleHiddenFiles,
        GoToFolder,
        GoBack,
        GoForward,
        GoHome,
        ToggleTerminal,
        ToggleShortcuts,
        // File list.
        SelectPrevious,
        SelectNext,
        ExtendPrevious,
        ExtendNext,
        SelectFirst,
        SelectLast,
        OpenFolder,
        GoUp,
        Rename,
        QuickLook,
        Cancel,
        TypeAheadBackspace,
        MoveToTrash,
        Copy,
        Cut,
        Paste,
        PasteMove,
        Undo,
        ActionsMenu,
        NewFolder,
        OpenSelection,
        // Rename field.
        CancelRename,
        // Dialogs.
        DialogUp,
        DialogDown,
        DialogConfirm,
        DialogConfirmAlternate,
        DialogComplete,
        DialogClose,
        // The update dialog.
        SkipUpdate,
        // Settings window.
        SettingsUp,
        SettingsDown,
        SettingsDecrease,
        SettingsIncrease,
        SettingsActivate,
        SettingsNextPane,
        SettingsPreviousPane,
    ]
);

/// Jumps straight to one pane of the settings window, by its position (⌘1…⌘6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Action)]
#[action(namespace = nufiles, no_json)]
pub struct SettingsPane(pub usize);

/// A command picked from a file's context menu (or the ⌘↵ menu); the target
/// it applies to is remembered by the workspace when the menu opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Action)]
#[action(namespace = nufiles, no_json)]
pub struct FileCommand(pub FileCommandId);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

/// A command from a sidebar row's menu, for the favorite that was clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Action)]
#[action(namespace = nufiles, no_json)]
pub struct FavoriteCommand(pub FavoriteCommandId);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FavoriteCommandId {
    Open,
    Reveal,
    OpenTerminal,
    CopyPath,
    Remove,
    RestoreDefaults,
}

/// Flips one column of the list on or off, from the header's menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Action)]
#[action(namespace = nufiles, no_json)]
pub struct ToggleColumn(pub ColumnKey);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        // App.
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-m", Minimize, None),
        KeyBinding::new("cmd-,", OpenSettings, None),
        // Workspace: these work wherever focus is inside the window.
        KeyBinding::new("cmd-f", Search, Some("Workspace")),
        KeyBinding::new("cmd-s", ToggleSidebar, Some("Workspace")),
        KeyBinding::new("cmd-shift-.", ToggleHiddenFiles, Some("Workspace")),
        KeyBinding::new("cmd->", ToggleHiddenFiles, Some("Workspace")),
        KeyBinding::new("cmd-shift-g", GoToFolder, Some("Workspace")),
        KeyBinding::new("cmd-[", GoBack, Some("Workspace")),
        KeyBinding::new("cmd-]", GoForward, Some("Workspace")),
        KeyBinding::new("cmd-shift-h", GoHome, Some("Workspace")),
        KeyBinding::new("cmd-j", ToggleTerminal, Some("Workspace")),
        KeyBinding::new("cmd-/", ToggleShortcuts, Some("Workspace")),
        // File list.
        KeyBinding::new("up", SelectPrevious, Some("FileList")),
        KeyBinding::new("down", SelectNext, Some("FileList")),
        KeyBinding::new("shift-up", ExtendPrevious, Some("FileList")),
        KeyBinding::new("shift-down", ExtendNext, Some("FileList")),
        KeyBinding::new("alt-up", SelectFirst, Some("FileList")),
        KeyBinding::new("alt-down", SelectLast, Some("FileList")),
        KeyBinding::new("home", SelectFirst, Some("FileList")),
        KeyBinding::new("end", SelectLast, Some("FileList")),
        KeyBinding::new("right", OpenFolder, Some("FileList")),
        KeyBinding::new("left", GoUp, Some("FileList")),
        KeyBinding::new("enter", OpenSelection, Some("FileList")),
        KeyBinding::new("f2", Rename, Some("FileList")),
        KeyBinding::new("space", QuickLook, Some("FileList")),
        KeyBinding::new("escape", Cancel, Some("FileList")),
        KeyBinding::new("backspace", TypeAheadBackspace, Some("FileList")),
        KeyBinding::new("cmd-backspace", MoveToTrash, Some("FileList")),
        KeyBinding::new("cmd-c", Copy, Some("FileList")),
        KeyBinding::new("cmd-x", Cut, Some("FileList")),
        KeyBinding::new("cmd-v", Paste, Some("FileList")),
        KeyBinding::new("alt-cmd-v", PasteMove, Some("FileList")),
        KeyBinding::new("cmd-z", Undo, Some("FileList")),
        KeyBinding::new("cmd-enter", ActionsMenu, Some("FileList")),
        KeyBinding::new("cmd-shift-n", NewFolder, Some("FileList")),
        KeyBinding::new("cmd-down", OpenSelection, Some("FileList")),
        KeyBinding::new("cmd-o", OpenSelection, Some("FileList")),
        KeyBinding::new("cmd-up", GoUp, Some("FileList")),
        // The rename field: Escape leaves the name as it was.
        KeyBinding::new("escape", CancelRename, Some("RenameField > Input")),
        // Dialogs own the arrows, Tab and Enter even while their input has focus.
        KeyBinding::new("up", DialogUp, Some("Dialog > Input")),
        KeyBinding::new("down", DialogDown, Some("Dialog > Input")),
        KeyBinding::new("enter", DialogConfirm, Some("Dialog > Input")),
        KeyBinding::new("cmd-enter", DialogConfirmAlternate, Some("Dialog > Input")),
        KeyBinding::new("tab", DialogComplete, Some("Dialog > Input")),
        KeyBinding::new("escape", DialogClose, Some("Dialog > Input")),
        KeyBinding::new("escape", DialogClose, Some("Dialog")),
        // With the cheatsheet up the list stands down, so Escape lands here.
        KeyBinding::new("escape", DialogClose, Some("Workspace")),
        KeyBinding::new("up", DialogUp, Some("Dialog")),
        KeyBinding::new("down", DialogDown, Some("Dialog")),
        KeyBinding::new("enter", DialogConfirm, Some("Dialog")),
        // The update dialog has no input, so it owns plain letters.
        KeyBinding::new("enter", DialogConfirm, Some("UpdateDialog")),
        KeyBinding::new("escape", DialogClose, Some("UpdateDialog")),
        KeyBinding::new("s", SkipUpdate, Some("UpdateDialog")),
        // Settings window.
        KeyBinding::new("up", SettingsUp, Some("SettingsWindow")),
        KeyBinding::new("down", SettingsDown, Some("SettingsWindow")),
        KeyBinding::new("left", SettingsDecrease, Some("SettingsWindow")),
        KeyBinding::new("right", SettingsIncrease, Some("SettingsWindow")),
        KeyBinding::new("-", SettingsDecrease, Some("SettingsWindow")),
        KeyBinding::new("=", SettingsIncrease, Some("SettingsWindow")),
        KeyBinding::new("space", SettingsActivate, Some("SettingsWindow")),
        KeyBinding::new("enter", SettingsActivate, Some("SettingsWindow")),
        KeyBinding::new("tab", SettingsNextPane, Some("SettingsWindow")),
        KeyBinding::new("shift-tab", SettingsPreviousPane, Some("SettingsWindow")),
        KeyBinding::new("ctrl-tab", SettingsNextPane, Some("SettingsWindow")),
        KeyBinding::new(
            "ctrl-shift-tab",
            SettingsPreviousPane,
            Some("SettingsWindow"),
        ),
        KeyBinding::new("cmd-1", SettingsPane(0), Some("SettingsWindow")),
        KeyBinding::new("cmd-2", SettingsPane(1), Some("SettingsWindow")),
        KeyBinding::new("cmd-3", SettingsPane(2), Some("SettingsWindow")),
        KeyBinding::new("cmd-4", SettingsPane(3), Some("SettingsWindow")),
        KeyBinding::new("cmd-5", SettingsPane(4), Some("SettingsWindow")),
        KeyBinding::new("cmd-6", SettingsPane(5), Some("SettingsWindow")),
        KeyBinding::new("escape", CloseWindow, Some("SettingsWindow")),
        KeyBinding::new("cmd-w", CloseWindow, Some("SettingsWindow")),
        // Terminal.
        KeyBinding::new("cmd-c", crate::terminal::Copy, Some("Terminal")),
        KeyBinding::new("cmd-v", crate::terminal::Paste, Some("Terminal")),
        KeyBinding::new("cmd-k", crate::terminal::Clear, Some("Terminal")),
    ]);
}

pub fn menus() -> Vec<Menu> {
    vec![
        Menu::new("NuFiles").items([
            MenuItem::action("Settings…", OpenSettings),
            MenuItem::action("Check for Updates…", CheckForUpdates),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Hide NuFiles", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action("Quit NuFiles", Quit),
        ]),
        Menu::new("File").items([
            MenuItem::action("New Folder", NewFolder),
            MenuItem::action("Open", OpenSelection),
            MenuItem::separator(),
            MenuItem::action("Move to Trash", MoveToTrash),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", Undo, OsAction::Undo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", Cut, OsAction::Cut),
            MenuItem::os_action("Copy", Copy, OsAction::Copy),
            MenuItem::os_action("Paste", Paste, OsAction::Paste),
            MenuItem::action("Move Item Here", PasteMove),
            MenuItem::separator(),
            MenuItem::action("Find", Search),
        ]),
        Menu::new("View").items([
            MenuItem::action("Toggle Sidebar", ToggleSidebar),
            MenuItem::action("Show Hidden Files", ToggleHiddenFiles),
            MenuItem::action("Toggle Terminal", ToggleTerminal),
            MenuItem::separator(),
            MenuItem::action("Quick Look", QuickLook),
        ]),
        Menu::new("Go").items([
            MenuItem::action("Back", GoBack),
            MenuItem::action("Forward", GoForward),
            MenuItem::action("Enclosing Folder", GoUp),
            MenuItem::action("Home", GoHome),
            MenuItem::separator(),
            MenuItem::action("Go to Folder…", GoToFolder),
        ]),
        Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::action("Zoom", Zoom),
        ]),
        Menu::new("Help").items([MenuItem::action("Keyboard Shortcuts", ToggleShortcuts)]),
    ]
}
