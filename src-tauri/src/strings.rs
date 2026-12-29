// SPDX-License-Identifier: Apache-2.0
//! The text of the desktop menu and the Dock menu (ADR-0041 rule 4), and the
//! quick entry panel's window title, in one table per
//! language; English only in 1.0. The menu is built before the web view, so
//! it cannot use the UI's catalog (`ui/src/strings/en.ts`). The standard items
//! (Copy, Hide, …) keep the texts the menu library gives them.

/// The labels of the menu's own items and submenus.
pub struct MenuText {
    pub file: &'static str,
    pub edit: &'static str,
    /// Edit › Find: find and replace in the open note.
    pub find: &'static str,
    pub find_in_note: &'static str,
    pub find_replace: &'static str,
    pub find_next: &'static str,
    pub find_previous: &'static str,
    /// Edit › Arrange… (ADR-0070 rule 10).
    pub arrange: &'static str,
    /// The View menu: the sidebar and the columns (ADR-0068).
    pub view: &'static str,
    pub hide_sidebar: &'static str,
    pub show_sidebar: &'static str,
    pub go_to_sidebar: &'static str,
    pub go_to_list: &'static str,
    pub go_to_note: &'static str,
    /// View › Outline: the headings of the open note.
    pub outline: &'static str,
    /// View: folding the sections of the open note.
    pub fold: &'static str,
    pub unfold: &'static str,
    pub fold_all: &'static str,
    pub unfold_all: &'static str,
    pub window: &'static str,
    pub help: &'static str,
    pub new_note: &'static str,
    /// Edit › Undo and Edit › Redo, the app's own items on macOS (ADR-0066).
    #[cfg(target_os = "macos")]
    pub undo: &'static str,
    #[cfg(target_os = "macos")]
    pub redo: &'static str,
    /// File › New Note from Clipboard (ADR-0064 rule 5).
    pub new_note_from_clipboard: &'static str,
    /// File › Quick Entry… and the Dock menu's item (ADR-0064 rule 6).
    pub quick_entry: &'static str,
    /// The title of the quick entry panel's window.
    pub quick_entry_window: &'static str,
    pub open_vault: &'static str,
    /// File › Make a Book… (ADR-0070 rule 6).
    pub make_book: &'static str,
    pub import: &'static str,
    pub imports: &'static str,
    pub export: &'static str,
    /// File › Print… (ADR-0059).
    pub print: &'static str,
    pub settings: &'static str,
    /// Help › Manual (ADR-0048 rule 7).
    pub manual: &'static str,
    /// Help › Update the Manual (ADR-0048 rule 8).
    pub update_manual: &'static str,
    /// Help › Third-Party Licences (ADR-0054).
    pub licences: &'static str,
    /// Check for Updates… in the app menu (ADR-0036).
    pub check_updates: &'static str,
    /// "Quit", followed by the app's name on macOS.
    pub quit: &'static str,
}

const EN: MenuText = MenuText {
    file: "File",
    edit: "Edit",
    find: "Find",
    find_in_note: "Find in Note…",
    find_replace: "Find and Replace…",
    find_next: "Find Next",
    find_previous: "Find Previous",
    arrange: "Arrange…",
    view: "View",
    hide_sidebar: "Hide Sidebar",
    show_sidebar: "Show Sidebar",
    go_to_sidebar: "Go to Sidebar",
    go_to_list: "Go to Note List",
    go_to_note: "Go to Note",
    outline: "Outline",
    fold: "Fold Section",
    unfold: "Unfold Section",
    fold_all: "Fold All Sections",
    unfold_all: "Unfold All Sections",
    window: "Window",
    help: "Help",
    new_note: "New Note",
    #[cfg(target_os = "macos")]
    undo: "Undo",
    #[cfg(target_os = "macos")]
    redo: "Redo",
    new_note_from_clipboard: "New Note from Clipboard",
    quick_entry: "Quick Entry…",
    quick_entry_window: "Quick Entry",
    open_vault: "Open Vault…",
    make_book: "Make a Book…",
    import: "Import…",
    imports: "Imports…",
    export: "Export…",
    print: "Print…",
    settings: "Settings…",
    manual: "Manual",
    update_manual: "Update the Manual…",
    licences: "Third-Party Licences",
    check_updates: "Check for Updates…",
    quit: "Quit",
};

/// The menu's text in the user's language; a second table is picked here by
/// the system language once there is one.
pub fn menu() -> &'static MenuText {
    &EN
}
