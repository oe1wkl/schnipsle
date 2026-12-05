// SPDX-License-Identifier: Apache-2.0
//! Help › Update the Manual (ADR-0048 rule 8): brings a vault's manual notes
//! up to the version the app carries.
//!
//! For each manual note, found by its `id` (or at its place in
//! `notes/schnipsle-manual/`):
//!
//! - its text is this version's: nothing to do;
//! - its text is an earlier version's (in [`Manual::versions`]): it is
//!   replaced, its old text stored in its history first;
//! - its text is the user's: it is kept. The new text is written beside it,
//!   as a copy with the same `id`, which the app shows as another version to
//!   choose from (format.md §4, ADR-0042), unless such a copy is there, or
//!   the manual has no new text for it: the user changed this version
//!   (ADR-0060). That is so when the manual's text for the note never
//!   changed ([`Manual::never_changed`]), or when the note's history holds
//!   this version's text;
//! - it is missing: it is added, as [`Vault::add_manual`] does. A note in
//!   the trash stays there.
//!
//! The history alone does not tell which version the user changed: it holds
//! the user's saves, and the texts the update and other devices replaced,
//! but not the manual's text the user started from. Of a note whose text
//! changed between versions of the manual, a vault does not record which
//! version it had, so the new text is offered whenever the history does not
//! hold it.
//!
//! Whether a note is pinned (`pinned: true`) does not count as a change, and
//! a replaced note stays pinned. Notes not downloaded on this device yet are
//! left for later.

use serde::Serialize;

use crate::front_matter;
use crate::manual::{FOLDER, Manual, ManualNote};
use crate::vault::{Result, Vault, VaultError, placeholder_of, sha256_hex, title_of};

/// What updating the manual does, or did. Paths are relative to `notes/`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualUpdate {
    /// Notes with the text of an earlier version, replaced by this one; their
    /// old text is in their history.
    pub replaced: Vec<String>,
    /// Notes the user changed, which get this version's text beside them as
    /// another version to choose from.
    pub offered: Vec<String>,
    /// The copies with this version's text written for [`Self::offered`], in
    /// the same order.
    pub copies: Vec<String>,
    /// Notes the user changed whose new text waits beside them already.
    pub waiting: Vec<String>,
    /// Notes the user changed from this version's text: kept, as the manual
    /// has no new text for them.
    pub kept: Vec<String>,
    /// Notes that were missing, added now.
    pub added: Vec<String>,
    /// How many manual notes have this version's text already.
    pub current: usize,
    /// How many manual notes are in the trash and stay there.
    pub in_trash: usize,
    /// Notes not downloaded on this device yet, left as they are.
    pub not_downloaded: Vec<String>,
    /// Notes that changed while they were being updated, left as they are.
    pub changed_meanwhile: Vec<String>,
}

impl ManualUpdate {
    /// Whether updating writes anything.
    #[must_use]
    pub fn has_work(&self) -> bool {
        !(self.replaced.is_empty() && self.offered.is_empty() && self.added.is_empty())
    }

    /// Whether the vault has any of the manual's notes, in the trash included.
    #[must_use]
    pub fn has_manual(&self) -> bool {
        self.current > 0
            || self.in_trash > 0
            || !(self.replaced.is_empty()
                && self.offered.is_empty()
                && self.waiting.is_empty()
                && self.kept.is_empty()
                && self.not_downloaded.is_empty()
                && self.changed_meanwhile.is_empty())
    }
}

/// A copy of a manual note in the vault, as read.
struct Found {
    path: String,
    text: String,
    hash: String,
}

/// What to do with one manual note.
enum Step {
    Current,
    Replace(Found),
    Offer { note: String, copy: String },
    Waiting(String),
    Kept(String),
    Add(String),
    InTrash,
    NotDownloaded(String),
}

/// The hash of `text` with `pinned` taken out of its front matter, so that
/// pinning does not count as a change.
fn unpinned_hash(text: &str) -> String {
    sha256_hex(front_matter::with_pinned(text, false).as_bytes())
}

/// Whether `text` is the manual's `new` text, but for `pinned` and the
/// `modified` time: pinning a note and settling its versions change those.
fn is_text_of(text: &str, new: &str) -> bool {
    let unpinned = front_matter::with_pinned(text, false);
    match front_matter::get(new, "modified") {
        Some(modified) => front_matter::set(&unpinned, "modified", &modified) == new,
        None => unpinned == new,
    }
}

impl Vault {
    /// What [`Vault::update_manual`] would do, without writing anything.
    /// `find` gives the paths (relative to `notes/`) of the notes that have
    /// an `id`, e.g. from the search index.
    ///
    /// # Errors
    /// I/O errors while reading the notes or their history.
    pub fn plan_manual_update(
        &self,
        manual: &Manual,
        find: impl Fn(&str) -> Vec<String>,
    ) -> Result<ManualUpdate> {
        let mut plan = ManualUpdate::default();
        for note in &manual.notes {
            let step = self.manual_step(manual, note, &find)?;
            record(&mut plan, step);
        }
        Ok(plan)
    }

    /// Brings the vault's manual notes up to `manual` (ADR-0048 rule 8) and
    /// adds the pictures they need. `find` as for
    /// [`Vault::plan_manual_update`].
    ///
    /// # Errors
    /// [`VaultError::ReadOnly`], and I/O errors. Notes updated before an
    /// error stay updated; their old text is in their history.
    pub fn update_manual(
        &self,
        manual: &Manual,
        find: impl Fn(&str) -> Vec<String>,
    ) -> Result<ManualUpdate> {
        self.check_writable()?;
        self.add_manual_attachments(manual)?;
        let mut done = ManualUpdate::default();
        for note in &manual.notes {
            let step = self.manual_step(manual, note, &find)?;
            match self.apply_manual_step(note, step) {
                Ok(step) => record(&mut done, step),
                Err((path, VaultError::Conflict { .. } | VaultError::AlreadyExists(_))) => {
                    done.changed_meanwhile.push(path);
                }
                Err((_, e)) => return Err(e),
            }
        }
        Ok(done)
    }

    /// Decides what to do with the manual note `note`.
    fn manual_step(
        &self,
        manual: &Manual,
        note: &ManualNote,
        find: &impl Fn(&str) -> Vec<String>,
    ) -> Result<Step> {
        let home = format!("{FOLDER}/{}", note.name);
        let mut paths = vec![home.clone()];
        for path in find(&note.id) {
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
        let mut found = Vec::new();
        let mut not_downloaded = None;
        for path in paths {
            match self.read_note_text(&path) {
                Ok(read) => {
                    let id = front_matter::get(&read.text, "id");
                    if id.is_some_and(|id| id.eq_ignore_ascii_case(&note.id)) {
                        found.push(Found {
                            path,
                            text: read.text,
                            hash: read.hash,
                        });
                    }
                }
                Err(VaultError::NotDownloaded(_)) => {
                    not_downloaded.get_or_insert(path);
                }
                Err(VaultError::Io(_) | VaultError::InvalidPath(_)) => {} // gone meanwhile
                Err(e) => return Err(e),
            }
        }

        // The note at its place comes first, if it is there.
        let Some(note_there) = found.first() else {
            if let Some(path) = not_downloaded {
                return Ok(Step::NotDownloaded(path));
            }
            if self.find_trashed(&note.id).is_some() {
                return Ok(Step::InTrash);
            }
            let full = self.notes_dir().join(FOLDER).join(&note.name);
            let path = if full.exists() || placeholder_of(&full).exists() {
                // Another note has the manual note's name.
                self.free_note_path(FOLDER, &title_of(&note.text, "note"), |_| false)?
            } else {
                home
            };
            return Ok(Step::Add(path));
        };
        if is_text_of(&note_there.text, &note.text) {
            return Ok(Step::Current);
        }
        // A copy elsewhere, or beside the note as the editor finds it.
        let waits = found[1..]
            .iter()
            .any(|copy| is_text_of(&copy.text, &note.text))
            || self
                .conflicts(&note_there.path)
                .is_ok_and(|versions| versions.iter().any(|v| is_text_of(&v.text, &note.text)));
        if waits {
            return Ok(Step::Waiting(note_there.path.clone()));
        }
        if manual.is_version(&note.id, &unpinned_hash(&note_there.text)) {
            return Ok(Step::Replace(found.swap_remove(0)));
        }
        // The user changed this version: nothing new to offer.
        if manual.never_changed(note) || self.had_version(&note.id, &note.text)? {
            return Ok(Step::Kept(note_there.path.clone()));
        }
        let folder = note_there.path.rsplit_once('/').map_or("", |(dir, _)| dir);
        let copy = self.free_note_path(folder, &title_of(&note.text, "note"), |_| false)?;
        Ok(Step::Offer {
            note: note_there.path.clone(),
            copy,
        })
    }

    /// Whether the history of the note with `id` holds the manual's `new`
    /// text, as [`is_text_of`] compares it.
    fn had_version(&self, id: &str, new: &str) -> Result<bool> {
        for name in self.snapshots(id)? {
            if let Ok(text) = self.read_snapshot(id, &name)
                && is_text_of(&text, new)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Writes what `step` says for `note`. On an error, gives the path of the
    /// note it concerns.
    fn apply_manual_step(
        &self,
        note: &ManualNote,
        step: Step,
    ) -> std::result::Result<Step, (String, VaultError)> {
        match &step {
            Step::Replace(there) => {
                let failed = |e| (there.path.clone(), e);
                self.snapshot_note(&there.path, Some(&there.text))
                    .map_err(failed)?;
                let text = if front_matter::is_pinned(&there.text) {
                    front_matter::with_pinned(&note.text, true)
                } else {
                    note.text.clone()
                };
                self.replace_note_as_is(&there.path, &text, &there.hash)
                    .map_err(failed)?;
            }
            Step::Offer { note: path, copy } => {
                self.create_note_as_is(copy, &note.text)
                    .map_err(|e| (path.clone(), e))?;
            }
            Step::Add(path) => {
                self.create_note_as_is(path, &note.text)
                    .map_err(|e| (path.clone(), e))?;
            }
            Step::Current
            | Step::Waiting(_)
            | Step::Kept(_)
            | Step::InTrash
            | Step::NotDownloaded(_) => {}
        }
        Ok(step)
    }
}

/// Adds `step` to the report.
fn record(report: &mut ManualUpdate, step: Step) {
    match step {
        Step::Current => report.current += 1,
        Step::Replace(there) => report.replaced.push(there.path),
        Step::Offer { note, copy } => {
            report.offered.push(note);
            report.copies.push(copy);
        }
        Step::Waiting(path) => report.waiting.push(path),
        Step::Kept(path) => report.kept.push(path),
        Step::Add(path) => report.added.push(path),
        Step::InTrash => report.in_trash += 1,
        Step::NotDownloaded(path) => report.not_downloaded.push(path),
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use std::fs;

    use super::*;
    use crate::manual::{BOOK_FILE, BOOK_ID, TAG, VERSIONS_FILE};

    const TAGS_ID: &str = "01M8EAJZW0YHHR4A1F3AJBD94V";
    const EDITED_ID: &str = "01M8EAJZW075NMA896ANR8RF8C";

    fn vault() -> (tempfile::TempDir, Vault) {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::create(dir.path()).unwrap();
        (dir, vault)
    }

    fn note(id: &str, title: &str, words: &str) -> String {
        format!(
            "---\nid: {id}\ncreated: 2026-11-27T12:00:00+01:00\nmodified: 2026-11-27T12:00:00+01:00\n---\n\n# {title}\n\n{words}\n\n#{TAG}\n"
        )
    }

    /// A manual of three notes in a given version; every version up to it
    /// is listed.
    fn manual(version: u32) -> Manual {
        manual_where(version, "")
    }

    /// As [`manual`], but the note named `same` has its first text in every
    /// version, so the list has one version of it.
    fn manual_where(version: u32, same: &str) -> Manual {
        let texts = |v: u32| {
            [
                (BOOK_FILE, BOOK_ID, "Schnipsle manual", "Book"),
                ("tags.md", TAGS_ID, "Tags", "Tags"),
                ("edited.md", EDITED_ID, "Edited", "Edited"),
            ]
            .map(|(name, id, title, word)| {
                let v = if name == same { 1 } else { v };
                (name, note(id, title, &format!("{word} {v}.")))
            })
        };
        let mut versions = String::from("# test\n");
        for v in 1..=version {
            for (name, text) in texts(v) {
                let id = front_matter::get(&text, "id").unwrap();
                writeln!(versions, "{id} {} {name}", sha256_hex(text.as_bytes())).unwrap();
            }
        }
        let mut files: Vec<(String, Vec<u8>)> = texts(version)
            .into_iter()
            .map(|(name, text)| (format!("notes/{FOLDER}/{name}"), text.into_bytes()))
            .collect();
        files.push((VERSIONS_FILE.into(), versions.into_bytes()));
        files.push(("attachments/ab/abcd.png".into(), b"invented".to_vec()));
        Manual::from_files(files.iter().map(|(p, b)| (p.as_str(), b.as_slice()))).unwrap()
    }

    fn text_of(vault: &Vault, path: &str) -> String {
        vault.read_note_text(path).unwrap().text
    }

    fn no_index(_: &str) -> Vec<String> {
        Vec::new()
    }

    fn path(name: &str) -> String {
        format!("{FOLDER}/{name}")
    }

    fn edit(vault: &Vault, path: &str, from: &str, to: &str) {
        let read = vault.read_note_text(path).unwrap();
        vault
            .write_note(path, &read.text.replace(from, to), &read.hash)
            .unwrap();
    }

    #[test]
    fn an_unchanged_manual_is_replaced_and_its_old_text_kept() {
        let (_dir, vault) = vault();
        vault.add_manual(&manual(1), |_| false).unwrap();
        let new = manual(2);

        let plan = vault.plan_manual_update(&new, no_index).unwrap();
        assert_eq!(plan.replaced.len(), 3);
        assert!(plan.has_work() && plan.has_manual());
        assert_eq!(
            text_of(&vault, &path("tags.md")),
            note(TAGS_ID, "Tags", "Tags 1.")
        );

        let done = vault.update_manual(&new, no_index).unwrap();
        assert_eq!(done, plan);
        for n in &new.notes {
            assert_eq!(text_of(&vault, &path(&n.name)), n.text, "{}", n.name);
        }
        let history = vault.snapshots(TAGS_ID).unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(
            vault.read_snapshot(TAGS_ID, &history[0]).unwrap(),
            note(TAGS_ID, "Tags", "Tags 1.")
        );

        let again = vault.update_manual(&new, no_index).unwrap();
        assert_eq!(again.current, 3);
        assert!(!again.has_work());
    }

    #[test]
    fn a_changed_note_is_kept_and_gets_the_new_text_beside_it() {
        let (_dir, vault) = vault();
        vault.add_manual(&manual(1), |_| false).unwrap();
        let edited = path("edited.md");
        edit(&vault, &edited, "Edited 1.", "Mine.");
        let mine = text_of(&vault, &edited);

        let done = vault.update_manual(&manual(2), no_index).unwrap();
        assert_eq!(done.offered, std::slice::from_ref(&edited));
        assert_eq!(done.replaced.len(), 2);
        assert_eq!(text_of(&vault, &edited), mine, "the user's text stays");
        let copy = path("edited-2.md");
        assert_eq!(
            text_of(&vault, &copy),
            note(EDITED_ID, "Edited", "Edited 2.")
        );
        // The app shows the copy as another version of the note.
        let conflicts = vault.conflicts(&edited).unwrap();
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].copy_path.as_deref(), Some(copy.as_str()));

        // Asked again, the copy is there already.
        let again = vault.plan_manual_update(&manual(2), no_index).unwrap();
        assert_eq!(again.waiting, [edited]);
        assert!(!again.has_work());
    }

    /// The manual's text of a note the user changed is the same in both
    /// versions: there is nothing new to offer, though the note's history
    /// holds only the user's own saves, not the text they started from.
    #[test]
    fn a_changed_note_whose_manual_text_did_not_change_is_kept() {
        let (_dir, vault) = vault();
        vault
            .add_manual(&manual_where(1, "edited.md"), |_| false)
            .unwrap();
        let edited = path("edited.md");
        edit(&vault, &edited, "Edited 1.", "Mine.");
        // After a pause in typing the editor stores the saved text.
        vault.snapshot_note(&edited, None).unwrap();
        let mine = text_of(&vault, &edited);
        let new = manual_where(2, "edited.md");

        let plan = vault.plan_manual_update(&new, no_index).unwrap();
        assert_eq!(plan.kept, std::slice::from_ref(&edited));
        assert!(plan.offered.is_empty() && plan.copies.is_empty());
        assert_eq!(plan.replaced.len(), 2);

        let done = vault.update_manual(&new, no_index).unwrap();
        assert_eq!(done, plan);
        assert_eq!(text_of(&vault, &edited), mine, "the user's text stays");
        assert!(vault.read_note_text(&path("edited-2.md")).is_err());
        assert!(vault.conflicts(&edited).unwrap().is_empty());

        let again = vault.plan_manual_update(&new, no_index).unwrap();
        assert_eq!(again.kept, [edited]);
        assert!(!again.has_work());
    }

    /// Of two notes the user changed, only the one whose manual text changed
    /// gets the new text beside it.
    #[test]
    fn only_a_changed_note_whose_manual_text_changed_gets_a_copy() {
        let (_dir, vault) = vault();
        vault
            .add_manual(&manual_where(1, "tags.md"), |_| false)
            .unwrap();
        let (tags, edited) = (path("tags.md"), path("edited.md"));
        edit(&vault, &tags, "Tags 1.", "My tags.");
        edit(&vault, &edited, "Edited 1.", "Mine.");

        let done = vault
            .update_manual(&manual_where(2, "tags.md"), no_index)
            .unwrap();
        assert_eq!(done.kept, [tags]);
        assert_eq!(done.offered, [edited]);
        assert_eq!(done.copies, [path("edited-2.md")]);
        assert_eq!(done.replaced, [path(BOOK_FILE)]);
        assert_eq!(
            text_of(&vault, &path("edited-2.md")),
            note(EDITED_ID, "Edited", "Edited 2.")
        );
        assert!(vault.read_note_text(&path("tags-2.md")).is_err());
    }

    /// The copy opened and its text kept: the note stays in the manual's file,
    /// which links lead to, and the update finds nothing more to do
    /// (ADR-0053).
    #[test]
    fn the_new_text_kept_at_the_copy_stays_in_the_manual_s_file() {
        let (_dir, vault) = vault();
        vault.add_manual(&manual(1), |_| false).unwrap();
        let edited = path("edited.md");
        edit(&vault, &edited, "Edited 1.", "Mine.");
        let new = manual(2);
        vault.update_manual(&new, no_index).unwrap();

        let copy = path("edited-2.md");
        let at_copy = vault.read_note(&copy).unwrap();
        let settled = vault
            .resolve_conflict(&copy, &at_copy.text, &at_copy.hash)
            .unwrap();
        assert_eq!(settled.path, edited);
        assert_eq!(
            front_matter::body(&settled.text),
            front_matter::body(&note(EDITED_ID, "Edited", "Edited 2."))
        );
        assert!(vault.read_note_text(&copy).is_err(), "the copy is gone");

        let again = vault.plan_manual_update(&new, no_index).unwrap();
        assert_eq!(again.current, 3);
        assert!(!again.has_work());
    }

    /// Settling the versions of a note stamps a new `modified`; a note that
    /// has the new text otherwise is current and gets no copy.
    #[test]
    fn a_note_with_the_new_text_and_another_time_is_current() {
        let (_dir, vault) = vault();
        vault.add_manual(&manual(1), |_| false).unwrap();
        let edited = path("edited.md");
        let new = manual(2);
        let new_text = &new.notes.iter().find(|n| n.id == EDITED_ID).unwrap().text;
        let read = vault.read_note_text(&edited).unwrap();
        vault.write_note(&edited, new_text, &read.hash).unwrap();
        assert_ne!(
            &text_of(&vault, &edited),
            new_text,
            "saving stamps the time"
        );

        let done = vault.update_manual(&new, no_index).unwrap();
        assert_eq!(done.current, 1);
        assert_eq!(done.replaced.len(), 2);
        assert!(done.offered.is_empty() && done.copies.is_empty());
        assert!(vault.read_note_text(&path("edited-2.md")).is_err());
    }

    #[test]
    fn a_note_changed_after_this_version_stays_as_it_is() {
        let (_dir, vault) = vault();
        vault.add_manual(&manual(2), |_| false).unwrap();
        let edited = path("edited.md");
        // Saving stores the text as added in the history first.
        let read = vault.read_note_text(&edited).unwrap();
        vault.snapshot_note(&edited, None).unwrap();
        vault
            .write_note(
                &edited,
                &read.text.replace("Edited 2.", "Mine."),
                &read.hash,
            )
            .unwrap();

        let done = vault.update_manual(&manual(2), no_index).unwrap();
        assert_eq!(done.kept, [edited]);
        assert_eq!(done.current, 2);
        assert!(!done.has_work());
        assert!(!vault.notes_dir().join(FOLDER).join("edited-2.md").exists());
    }

    #[test]
    fn pinning_is_not_a_change_and_stays() {
        let (_dir, vault) = vault();
        vault.add_manual(&manual(1), |_| false).unwrap();
        let book = path(BOOK_FILE);
        let read = vault.read_note_text(&book).unwrap();
        vault.set_pinned(&book, true, &read.hash).unwrap();

        let done = vault.update_manual(&manual(2), no_index).unwrap();
        assert!(done.replaced.contains(&book));
        let now = text_of(&vault, &book);
        assert!(front_matter::is_pinned(&now));
        assert!(now.contains("Book 2."));
        assert_eq!(
            vault
                .plan_manual_update(&manual(2), no_index)
                .unwrap()
                .current,
            3
        );
    }

    #[test]
    fn moved_missing_and_trashed_notes() {
        let (_dir, vault) = vault();
        vault.add_manual(&manual(1), |_| false).unwrap();
        // The book moved out of the manual's folder; the index knows where.
        fs::rename(
            vault.notes_dir().join(FOLDER).join(BOOK_FILE),
            vault.notes_dir().join("Start.md"),
        )
        .unwrap();
        vault.trash_note(&path("tags.md")).unwrap();
        fs::remove_file(vault.notes_dir().join(FOLDER).join("edited.md")).unwrap();
        let find = |id: &str| {
            if id == BOOK_ID {
                vec!["Start.md".to_owned()]
            } else {
                Vec::new()
            }
        };

        let done = vault.update_manual(&manual(2), find).unwrap();
        assert_eq!(done.replaced, ["Start.md"]);
        assert_eq!(done.added, [path("edited.md")]);
        assert_eq!(done.in_trash, 1);
        assert!(text_of(&vault, "Start.md").contains("Book 2."));
        assert!(!vault.notes_dir().join(FOLDER).join(BOOK_FILE).exists());
        assert!(!vault.notes_dir().join(FOLDER).join("tags.md").exists());
    }

    #[test]
    fn a_vault_without_the_manual_has_none() {
        let (_dir, vault) = vault();
        let plan = vault.plan_manual_update(&manual(1), no_index).unwrap();
        assert!(!plan.has_manual());
        assert_eq!(plan.added.len(), 3);
    }

    #[test]
    fn a_note_not_downloaded_is_left_for_later() {
        let (_dir, vault) = vault();
        vault.add_manual(&manual(1), |_| false).unwrap();
        let dir = vault.notes_dir().join(FOLDER);
        fs::remove_file(dir.join("tags.md")).unwrap();
        fs::write(dir.join(".tags.md.icloud"), "").unwrap();

        let done = vault.update_manual(&manual(2), no_index).unwrap();
        assert_eq!(done.not_downloaded, [path("tags.md")]);
        assert_eq!(done.replaced.len(), 2);
        assert!(done.has_manual());
    }

    #[test]
    fn another_note_with_the_name_gets_the_manual_note_beside_it() {
        let (_dir, vault) = vault();
        vault.add_manual(&manual(1), |_| false).unwrap();
        let tags = path("tags.md");
        let read = vault.read_note_text(&tags).unwrap();
        // The user's own note, without the manual's id, under its name.
        vault
            .replace_note_as_is(&tags, "# Tags\n\nMy own.\n", &read.hash)
            .unwrap();

        let done = vault.update_manual(&manual(2), no_index).unwrap();
        assert_eq!(done.added, [path("tags-2.md")]);
        assert_eq!(text_of(&vault, &tags), "# Tags\n\nMy own.\n");
    }

    #[test]
    fn a_read_only_vault_is_not_updated() {
        let dir = tempfile::tempdir().unwrap();
        Vault::create(dir.path()).unwrap();
        fs::write(
            dir.path().join(".notesapp/vault.yaml"),
            "format: 99\nid: 01M8EAJZW04V621V80ZVE3XFTB\n",
        )
        .unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        assert!(matches!(
            vault.update_manual(&manual(1), no_index),
            Err(VaultError::ReadOnly(_))
        ));
    }
}
