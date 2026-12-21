// SPDX-License-Identifier: Apache-2.0
//! Renaming, merging and removing tags (F-11, ADR-0040, ADR-0065) as
//! commands: a plan for the user to confirm, the change in all notes, and its
//! undo while the app runs; and the removal of a tag from the open note, as
//! an edit for the editor.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Mutex;

use schnipsle_core::{
    InvalidRename, RemovalPlan, RetagOutcome, RetagPlan, RetagUndo, SortOrder, TagRemoval,
    TagRename, Vault,
};
use serde::Serialize;
use tauri::State;

use crate::{AppState, CmdResult, CommandError, indexing, reindex, with_vault};

/// The last rename or removal of a tag in all notes, which Undo puts back,
/// with the vault it was made in.
#[derive(Default)]
pub struct LastRetag(Mutex<Option<(PathBuf, RetagUndo)>>);

impl From<InvalidRename> for CommandError {
    fn from(e: InvalidRename) -> Self {
        let message = e.to_string();
        let (kind, value) = match e {
            InvalidRename::NotATag(name) if name.is_empty() => ("emptyTag", None),
            InvalidRename::NotATag(name) => ("notATag", Some(name)),
            InvalidRename::IntoItself => ("tagIntoItself", None),
        };
        Self {
            kind,
            message,
            current_hash: None,
            value,
        }
    }
}

/// The notes under `key` and its subtags, from the index; every note if the
/// index cannot say, so a rename never misses one.
fn notes_under(state: &AppState, vault: &Vault, key: &str) -> CmdResult<Vec<String>> {
    let indexed = state.index.read(vault, |i| {
        i.notes_in(&[key.to_owned()], SortOrder::default())
    });
    let notes = match indexed {
        Some(Ok(notes)) => notes,
        _ => vault.list_notes()?,
    };
    Ok(notes.into_iter().map(|n| n.path).collect())
}

/// Takes in what a rename or removal wrote: the notes are indexed again, and
/// `undo` becomes what Undo puts back.
fn changed(
    state: &AppState,
    vault: &Vault,
    outcome: &RetagOutcome,
    undo: RetagUndo,
) -> CmdResult<()> {
    let keys: Vec<String> = outcome
        .changed
        .iter()
        .map(|p| indexing::note_key(p))
        .collect();
    reindex(state, vault, &keys);
    *state.last_retag.0.lock().map_err(CommandError::other)? =
        (!undo.is_empty()).then(|| (vault.root().to_owned(), undo));
    Ok(())
}

/// What renaming the tag `old` to `new` changes (ADR-0040 rule 5).
#[tauri::command]
pub async fn plan_tag_rename(
    state: State<'_, AppState>,
    old: String,
    new: String,
) -> CmdResult<RetagPlan> {
    let rename = TagRename::new(&old, &new)?;
    with_vault(&state, |v| {
        let paths = notes_under(&state, v, rename.old_key())?;
        let merge = rename.new_key() != rename.old_key() && {
            let own: HashSet<&String> = paths.iter().collect();
            notes_under(&state, v, rename.new_key())?
                .iter()
                .any(|path| !own.contains(path))
        };
        Ok(v.plan_retag(&rename, &paths, merge)?)
    })
}

/// Renames as `plan` says; Undo can put it back until the vault closes.
#[tauri::command]
pub async fn rename_tag(state: State<'_, AppState>, plan: RetagPlan) -> CmdResult<RetagOutcome> {
    with_vault(&state, |v| {
        let (outcome, undo) = v.apply_retag(&plan)?;
        changed(&state, v, &outcome, undo)?;
        Ok(outcome)
    })
}

/// What removing the tag `tag` from all notes changes, and what stays
/// (ADR-0065 rule 7).
#[tauri::command]
pub async fn plan_tag_removal(state: State<'_, AppState>, tag: String) -> CmdResult<RemovalPlan> {
    let removal = TagRemoval::new(&tag)?;
    with_vault(&state, |v| {
        let paths = notes_under(&state, v, removal.key())?;
        Ok(v.plan_tag_removal(&removal, &paths)?)
    })
}

/// Removes a tag from all notes as `plan` says; Undo can put it back until
/// the vault closes.
#[tauri::command]
pub async fn remove_tag(state: State<'_, AppState>, plan: RemovalPlan) -> CmdResult<RetagOutcome> {
    with_vault(&state, |v| {
        let (outcome, undo) = v.apply_tag_removal(&plan)?;
        changed(&state, v, &outcome, undo)?;
        Ok(outcome)
    })
}

/// Undoes the last rename or removal of a tag in the open vault (ADR-0040
/// rule 7, ADR-0065 rule 8).
#[tauri::command]
pub async fn undo_tag_change(state: State<'_, AppState>) -> CmdResult<RetagOutcome> {
    with_vault(&state, |v| {
        let last = state
            .last_retag
            .0
            .lock()
            .map_err(CommandError::other)?
            .take();
        let Some((root, undo)) = last.filter(|(root, _)| root == v.root()) else {
            return Err(CommandError::other("There is no change of a tag to undo"));
        };
        let outcome = v.undo_retag(&undo);
        if outcome.is_err() {
            // Nothing was written; the change can still be undone.
            *state.last_retag.0.lock().map_err(CommandError::other)? = Some((root, undo));
        }
        let outcome = outcome?;
        let keys: Vec<String> = outcome
            .changed
            .iter()
            .map(|p| indexing::note_key(p))
            .collect();
        reindex(&state, v, &keys);
        Ok(outcome)
    })
}

/// A part of the editor's text to delete, in UTF-16 code units as the
/// editor counts them.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Deletion {
    from: usize,
    to: usize,
}

/// What removing the tag `tag` from `markdown`, the open note's text,
/// deletes (ADR-0065 rule 6): the editor makes it one edit, which ⌘Z takes
/// back. Empty if the text does not have the tag.
#[tauri::command]
pub fn tag_removal_edits(markdown: &str, tag: &str) -> CmdResult<Vec<Deletion>> {
    let removal = TagRemoval::new(tag)?;
    Ok(removal
        .removal(markdown)
        .map(|r| utf16_ranges(markdown, &r.deletions))
        .unwrap_or_default())
}

/// `ranges`, byte offsets into `text` in order, as UTF-16 offsets.
fn utf16_ranges(text: &str, ranges: &[std::ops::Range<usize>]) -> Vec<Deletion> {
    let mut out = Vec::with_capacity(ranges.len());
    let mut byte = 0;
    let mut unit = 0;
    let mut at = |to: usize| {
        unit += text[byte..to].encode_utf16().count();
        byte = to;
        unit
    };
    for range in ranges {
        let from = at(range.start);
        let to = at(range.end);
        out.push(Deletion { from, to });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_count_utf16_units() {
        let text = "Grüße 🎵 #inbox\n";
        let edits = tag_removal_edits(text, "inbox").unwrap();
        let start = "Grüße 🎵 ".encode_utf16().count();
        assert_eq!(
            edits,
            [Deletion {
                from: start,
                to: start + 1
            }]
        );
        assert!(tag_removal_edits("no tags", "inbox").unwrap().is_empty());
        assert!(tag_removal_edits("x", "").is_err());
    }
}
