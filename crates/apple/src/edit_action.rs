// SPDX-License-Identifier: Apache-2.0
//! Undo and Redo handed to the window the user works in (ADR-0066 rule 2).
//!
//! Edit › Undo and Edit › Redo are the app's own menu items. Where the page
//! does not take the step itself, as in a text field, [`send_edit_action`]
//! sends `undo:` or `redo:` along the responder chain, as the standard items
//! did: the key window's web view then undoes in that field.

use objc2::{MainThreadMarker, sel};
use objc2_app_kit::NSApplication;

/// A step back or forward in what was edited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditAction {
    /// `undo:`
    Undo,
    /// `redo:`
    Redo,
}

/// Sends `action` to the first responder of the key window, as a standard
/// Edit menu item does; `false` if nothing there takes it, or if not called
/// on the main thread.
#[must_use]
pub fn send_edit_action(action: EditAction) -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let app = NSApplication::sharedApplication(mtm);
    let selector = match action {
        EditAction::Undo => sel!(undo:),
        EditAction::Redo => sel!(redo:),
    };
    // SAFETY: `undo:` and `redo:` are valid selectors that take a sender; a
    // nil target sends them along the responder chain, and a nil sender is
    // what a menu item without an object would pass.
    unsafe { app.sendAction_to_from(selector, None, None) }
}
