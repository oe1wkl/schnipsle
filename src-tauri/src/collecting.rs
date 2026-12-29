// SPDX-License-Identifier: Apache-2.0
//! Collecting the notes the list shows into a book note, and putting its
//! entries in order (ADR-0070), as commands for the Make a Book… and Arrange…
//! dialogs.

use schnipsle_core::arrange::{Row, arranged, entry_count, rows};
use schnipsle_core::collect::NoteToCollect;
use schnipsle_core::names::NewNote;
use tauri::State;

use crate::{AppState, CmdResult, indexing, reindex, with_vault};

/// Writes a new book note named `title` with a link to each of `notes`.
#[tauri::command]
pub async fn make_book(
    state: State<'_, AppState>,
    title: String,
    notes: Vec<NoteToCollect>,
) -> CmdResult<NewNote> {
    with_vault(&state, |vault| {
        let made = vault.make_book(&title, &notes)?;
        reindex(&state, vault, &[indexing::note_key(&made.path)]);
        Ok(made)
    })
}

/// How many of `notes` the book at `path` does not link to yet.
#[tauri::command]
pub async fn missing_in_book(
    state: State<'_, AppState>,
    path: String,
    notes: Vec<NoteToCollect>,
) -> CmdResult<usize> {
    with_vault(&state, |vault| Ok(vault.missing_in_book(&path, &notes)?))
}

/// Adds links to those of `notes` the book at `path` does not link to yet;
/// returns how many that were.
#[tauri::command]
pub async fn add_to_book(
    state: State<'_, AppState>,
    path: String,
    notes: Vec<NoteToCollect>,
) -> CmdResult<usize> {
    with_vault(&state, |vault| {
        let added = vault.add_to_book(&path, &notes)?;
        if added > 0 {
            reindex(&state, vault, &[indexing::note_key(&path)]);
        }
        Ok(added)
    })
}

/// How many entries the note `text` has that can be arranged.
#[tauri::command]
pub async fn count_book_entries(text: String) -> usize {
    entry_count(&text)
}

/// The entries of the note `text`, with its headings between them.
#[tauri::command]
pub async fn book_entries(text: String) -> Vec<Row> {
    rows(&text)
}

/// The note `text` with its entries in the order of `sections`: their ids
/// before the first heading, then under each. `None` if that cannot be done.
/// The page applies it to the open note, as an edit that can be undone.
#[tauri::command]
pub async fn arrange_book_entries(text: String, sections: Vec<Vec<usize>>) -> Option<String> {
    arranged(&text, &sections)
}
