// SPDX-License-Identifier: Apache-2.0
//! The trash (format.md §8, ADR-0011).
//!
//! Deleting moves a note's file unchanged to `.notesapp/trash/<key>.md` and
//! writes `.notesapp/trash/<key>.yaml` with `deleted` and `original_path`. The
//! key is the note's `id`; a note without a valid id gets a new ULID instead,
//! and a key already in use gets `-2`, `-3`, … . The note's history stays where
//! it is. `original_path` is relative to the vault root (`notes/…`). Restoring
//! moves the file back there or, if that is taken or not inside `notes/`, into
//! `notes/` under its file name, with a `-n` suffix on collision. It never
//! replaces anything.

use std::fs;
use std::io;
use std::path::Path;

use serde::Serialize;

use crate::flat_yaml::{quote as yaml_quote, value as record_value};
use crate::front_matter;
use crate::layout::NOTES_DIR;
use crate::stamp::{is_ulid, new_ulid, now_ms, rfc3339_utc};
use crate::vault::{Access, Result, TempFile, Vault, VaultError, accessor_ran_twice, title_of};

/// Folder of the trash, relative to the vault root.
pub const TRASH_DIR: &str = ".notesapp/trash";

const MAX_SUFFIX: u32 = 1000;

/// A note in the trash. Serialized with camelCase names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashedNote {
    /// Name of its files in the trash, without extension; pass it to
    /// [`Vault::restore_note`].
    pub key: String,
    /// Title per format.md §5.2.
    pub title: String,
    /// Where it was, relative to the vault root (`notes/…`); empty if unknown.
    pub original_path: String,
    /// When it was deleted, RFC 3339; empty if unknown.
    pub deleted: String,
}

/// The `original_path` of a trash record (`<key>.yaml`, format.md §8):
/// where the note was, relative to the vault root.
#[must_use]
pub fn original_path_of(record: &str) -> Option<String> {
    record_value(record, "original_path")
}

impl Vault {
    /// Moves a note to the trash, unchanged; returns its trash entry.
    ///
    /// # Errors
    /// [`VaultError::InvalidPath`], or I/O errors (e.g. the note is gone); the
    /// note stays where it is then.
    pub fn trash_note(&self, path: &str) -> Result<TrashedNote> {
        self.check_writable()?;
        let full = self.resolve(path)?;
        let bytes = self.coordinated(Access::Read, &full, |file| Ok(fs::read(file)?))?;
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let valid_id = front_matter::get(&text, "id").filter(|id| is_ulid(id));
        if let Some(id) = &valid_id
            && let Err(e) = self.snapshot_if_new(id, &bytes)
        {
            // The trash keeps the file itself, so this snapshot is a second copy.
            eprintln!("no snapshot of {path} before deleting it: {e}");
        }
        let id = valid_id.map_or_else(new_ulid, |id| Ok(id.to_ascii_uppercase()))?;
        self.file_in_trash(path, &text, &id, &mut |target| self.move_new(&full, target))
    }

    /// Puts `text` into the trash as a note deleted from `path` (relative to
    /// `notes/`), under its `id` or a new one; nothing in `notes/` changes.
    /// For text that has no file any more, such as the editor's text of a
    /// note deleted elsewhere (ADR-0042). Returns its trash entry.
    ///
    /// # Errors
    /// [`VaultError::ReadOnly`], [`VaultError::InvalidPath`], or I/O errors;
    /// nothing is in the trash then.
    pub fn trash_text(&self, path: &str, text: &str) -> Result<TrashedNote> {
        self.check_writable()?;
        self.resolve(path)?;
        let id = front_matter::get(text, "id")
            .filter(|id| is_ulid(id))
            .map_or_else(new_ulid, |id| Ok(id.to_ascii_uppercase()))?;
        self.file_in_trash(path, text, &id, &mut |target| {
            let mut tmp = Some(TempFile::write(target, text.as_bytes())?);
            self.coordinated(Access::Write, target, |file| {
                Ok(tmp.take().ok_or_else(accessor_ran_twice)?.place_new(file)?)
            })
        })
    }

    /// Puts a note from the trash of another vault, such as an archive
    /// (format.md §13.3 rule 5), into this trash byte for byte: `note` is its
    /// `.md` file and `record` its `.yaml`. It is filed under its `id`, with
    /// `-n` added if that key is taken (format.md §8). Returns its trash entry.
    ///
    /// # Errors
    /// [`VaultError::ReadOnly`], [`VaultError::InvalidId`] if `id` is not a
    /// ULID, or I/O errors; nothing is in the trash then.
    pub fn add_trashed(&self, id: &str, note: &[u8], record: &[u8]) -> Result<TrashedNote> {
        self.check_writable()?;
        if !is_ulid(id) {
            return Err(VaultError::InvalidId(id.to_owned()));
        }
        let text = String::from_utf8_lossy(note);
        let record_text = String::from_utf8_lossy(record);
        let original_path = record_value(&record_text, "original_path").unwrap_or_default();
        let key = self.file_record(&id.to_ascii_uppercase(), record, &mut |target| {
            let mut tmp = Some(TempFile::write(target, note)?);
            self.coordinated(Access::Write, target, |file| {
                Ok(tmp.take().ok_or_else(accessor_ran_twice)?.place_new(file)?)
            })
        })?;
        Ok(TrashedNote {
            title: title_of(&text, file_stem(&original_path)),
            key,
            original_path,
            deleted: record_value(&record_text, "deleted").unwrap_or_default(),
        })
    }

    /// Files a note deleted from `path` in the trash under the first free
    /// key from `id`: writes its record, then calls `put` with where the
    /// note goes, which fails with `AlreadyExists` if that is taken.
    fn file_in_trash(
        &self,
        path: &str,
        text: &str,
        id: &str,
        put: &mut dyn FnMut(&Path) -> Result<()>,
    ) -> Result<TrashedNote> {
        let deleted = rfc3339_utc(now_ms());
        let original_path = format!("{NOTES_DIR}/{path}");
        let record = format!(
            "deleted: {deleted}\noriginal_path: {}\n",
            yaml_quote(&original_path)
        );
        let key = self.file_record(id, record.as_bytes(), put)?;
        Ok(TrashedNote {
            title: title_of(text, file_stem(path)),
            key,
            original_path,
            deleted,
        })
    }

    /// Writes `record` as `<key>.yaml` under the first free key from `id`,
    /// then calls `put` with where the note goes, which fails with
    /// `AlreadyExists` if that is taken. Returns the key.
    fn file_record(
        &self,
        id: &str,
        record: &[u8],
        put: &mut dyn FnMut(&Path) -> Result<()>,
    ) -> Result<String> {
        let dir = self.root().join(TRASH_DIR);
        fs::create_dir_all(&dir)?;
        for n in 1..=MAX_SUFFIX {
            let key = if n == 1 {
                id.to_owned()
            } else {
                format!("{id}-{n}")
            };
            let yaml = dir.join(format!("{key}.yaml"));
            // The record first: a crash before the move leaves only a stray
            // record, never a trashed note that forgot where it came from.
            let mut tmp = Some(TempFile::write(&yaml, record)?);
            let placed = self.coordinated(Access::Write, &yaml, |file| {
                Ok(tmp.take().ok_or_else(accessor_ran_twice)?.place_new(file)?)
            });
            match placed {
                Err(VaultError::Io(e)) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                other => other?,
            }
            return match put(&dir.join(format!("{key}.md"))) {
                Ok(()) => Ok(key),
                Err(e) => {
                    let _ = fs::remove_file(&yaml);
                    if matches!(&e, VaultError::Io(io) if io.kind() == io::ErrorKind::AlreadyExists)
                    {
                        continue; // a stray `<key>.md` without record
                    }
                    Err(e)
                }
            };
        }
        Err(io::Error::other("no free name in the trash").into())
    }

    /// The notes in the trash, most recently deleted first.
    ///
    /// # Errors
    /// I/O errors reading the trash folder; an empty or missing trash is fine.
    pub fn list_trash(&self) -> Result<Vec<TrashedNote>> {
        let dir = self.root().join(TRASH_DIR);
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let mut notes = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(key) = name.strip_suffix(".md").filter(|k| is_key(k)) else {
                continue;
            };
            let text = fs::read(entry.path())
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .unwrap_or_default();
            let record = fs::read_to_string(dir.join(format!("{key}.yaml"))).unwrap_or_default();
            notes.push(TrashedNote {
                key: key.to_owned(),
                title: title_of(&text, key),
                original_path: record_value(&record, "original_path").unwrap_or_default(),
                deleted: record_value(&record, "deleted").unwrap_or_default(),
            });
        }
        notes.sort_by(|a, b| b.deleted.cmp(&a.deleted).then_with(|| a.key.cmp(&b.key)));
        Ok(notes)
    }

    /// The text of the note in the trash under `key`, to read it before
    /// restoring it.
    ///
    /// # Errors
    /// [`VaultError::InvalidPath`] for a bad key, or I/O errors (e.g. it was
    /// restored meanwhile).
    pub fn read_trashed(&self, key: &str) -> Result<String> {
        if !is_key(key) {
            return Err(VaultError::InvalidPath(key.to_owned()));
        }
        let file = self.root().join(TRASH_DIR).join(format!("{key}.md"));
        let bytes = self.coordinated(Access::Read, &file, |f| Ok(fs::read(f)?))?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// The key of a note in the trash whose `id` is `id`: `id` itself, or
    /// `id-n` if several notes with it were deleted (format.md §8). `None` if
    /// there is none or the trash cannot be read.
    #[must_use]
    pub fn find_trashed(&self, id: &str) -> Option<String> {
        if !is_ulid(id) {
            return None;
        }
        let key = id.to_ascii_uppercase();
        if self
            .root()
            .join(TRASH_DIR)
            .join(format!("{key}.md"))
            .is_file()
        {
            return Some(key);
        }
        self.trashed_keys(id).into_iter().next()
    }

    /// [`Vault::find_trashed`], passing over the notes whose
    /// `original_path` (`notes/…`) `skip` is true for: other notes with the
    /// same `id`.
    #[must_use]
    pub fn find_trashed_skipping(&self, id: &str, skip: impl Fn(&str) -> bool) -> Option<String> {
        let dir = self.root().join(TRASH_DIR);
        self.trashed_keys(id).into_iter().find(|key| {
            let record = fs::read_to_string(dir.join(format!("{key}.yaml"))).unwrap_or_default();
            record_value(&record, "original_path").is_none_or(|path| !skip(&path))
        })
    }

    /// The keys of the notes in the trash whose `id` is `id`, by name: `id`
    /// first, then `id-n`. Empty if there are none or the trash cannot be
    /// read.
    fn trashed_keys(&self, id: &str) -> Vec<String> {
        if !is_ulid(id) {
            return Vec::new();
        }
        let id = id.to_ascii_uppercase();
        let numbered = format!("{id}-");
        let Ok(entries) = fs::read_dir(self.root().join(TRASH_DIR)) else {
            return Vec::new();
        };
        let mut keys: Vec<String> = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                let key = name.strip_suffix(".md")?;
                (key == id || key.starts_with(&numbered) && is_key(key)).then(|| key.to_owned())
            })
            .collect();
        keys.sort();
        keys
    }

    /// Moves a note out of the trash, back to its original path or, if that
    /// is taken, unknown or not inside `notes/`, into `notes/` under its file
    /// name, with a `-n` suffix on collision. If it lands in another folder,
    /// its relative links are rewritten to keep working (ADR-0016). Returns
    /// its path relative to `notes/`.
    ///
    /// # Errors
    /// [`VaultError::InvalidPath`] for a bad key, or I/O errors.
    pub fn restore_note(&self, key: &str) -> Result<String> {
        self.check_writable()?;
        if !is_key(key) {
            return Err(VaultError::InvalidPath(key.to_owned()));
        }
        let dir = self.root().join(TRASH_DIR);
        let trashed = dir.join(format!("{key}.md"));
        let yaml = dir.join(format!("{key}.yaml"));
        let record = fs::read_to_string(&yaml).unwrap_or_default();
        let recorded = record_value(&record, "original_path").unwrap_or_default();
        let original = recorded
            .strip_prefix(NOTES_DIR)
            .and_then(|p| p.strip_prefix('/'))
            .filter(|p| self.resolve(p).is_ok())
            .map(str::to_owned);
        let stem = Some(file_stem(&recorded))
            .filter(|stem| self.resolve(&format!("{stem}.md")).is_ok())
            .unwrap_or(key);
        let fallback = (1..=MAX_SUFFIX).map(|n| {
            if n == 1 {
                format!("{stem}.md")
            } else {
                format!("{stem}-{n}.md")
            }
        });
        // The folder its links were written for (ADR-0016); unknown for
        // records of earlier builds.
        let old_dir: Option<Vec<String>> = recorded
            .strip_prefix(NOTES_DIR)
            .filter(|p| p.starts_with('/'))
            .map(|_| {
                let mut parts: Vec<String> = recorded.split('/').map(str::to_owned).collect();
                parts.pop();
                parts
            });
        for target in original.into_iter().chain(fallback) {
            match self.move_new(&trashed, &self.resolve(&target)?) {
                Ok(()) => {
                    let _ = fs::remove_file(&yaml);
                    if let Some(old_dir) = old_dir.filter(|d| *d != notes_dir_of(&target)) {
                        // The note is back either way; broken links are reported, not fatal.
                        if let Err(e) = self.relink_after_move(&target, &old_dir, &|p| p.to_vec()) {
                            eprintln!("links in {target} not updated: {e}");
                        }
                    }
                    return Ok(target);
                }
                Err(VaultError::Io(e)) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::other("no free name to restore to").into())
    }
}

/// A trash key: a ULID, optionally with `-n`.
fn is_key(key: &str) -> bool {
    let (id, n) = key.split_once('-').unwrap_or((key, "2"));
    is_ulid(id) && n.parse::<u32>().is_ok_and(|n| n >= 2)
}

/// The folder of a note path, below the vault root: `a/b.md` → `notes/a`.
fn notes_dir_of(path: &str) -> Vec<String> {
    let mut parts: Vec<String> = std::iter::once(NOTES_DIR)
        .chain(path.split('/'))
        .map(str::to_owned)
        .collect();
    parts.pop();
    parts
}

fn file_stem(path: &str) -> &str {
    let name = path.rsplit_once('/').map_or(path, |(_, name)| name);
    name.strip_suffix(".md").unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::HISTORY_DIR;

    const ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";

    fn vault() -> (tempfile::TempDir, Vault) {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::create(dir.path()).unwrap();
        (dir, vault)
    }

    #[test]
    fn a_trashed_note_of_another_vault_comes_in_byte_for_byte() {
        let (dir, vault) = vault();
        let note = format!("---\r\nid: {ID}\r\n---\r\n# Old rig\r\n").into_bytes();
        let record = b"deleted: 2026-11-20T10:00:00Z\noriginal_path: notes/radio/old-rig.md\n";
        let trashed = vault.add_trashed(ID, &note, record).unwrap();
        assert_eq!(trashed.key, ID);
        assert_eq!(trashed.title, "Old rig");
        assert_eq!(trashed.original_path, "notes/radio/old-rig.md");
        assert_eq!(trashed.deleted, "2026-11-20T10:00:00Z");
        let trash = dir.path().join(TRASH_DIR);
        assert_eq!(fs::read(trash.join(format!("{ID}.md"))).unwrap(), note);
        assert_eq!(fs::read(trash.join(format!("{ID}.yaml"))).unwrap(), record);
        // The key is taken now: the next one with the id is numbered.
        let second = vault.add_trashed(ID, b"other", record).unwrap();
        assert_eq!(second.key, format!("{ID}-2"));
        assert!(matches!(
            vault.add_trashed("not-an-id", b"x", record),
            Err(VaultError::InvalidId(_))
        ));
    }

    #[test]
    fn deleting_moves_the_file_unchanged_under_its_id() {
        let (dir, vault) = vault();
        let note = format!("---\nid: {ID}\n---\n# Antenna\n");
        fs::create_dir(dir.path().join("notes/projects")).unwrap();
        fs::write(dir.path().join("notes/projects/antenna.md"), &note).unwrap();
        vault.snapshot(ID, "older text").unwrap();

        let trashed = vault.trash_note("projects/antenna.md").unwrap();
        assert_eq!(trashed.key, ID);
        assert_eq!(trashed.title, "Antenna");
        assert!(!dir.path().join("notes/projects/antenna.md").exists());
        let trash = dir.path().join(TRASH_DIR);
        assert_eq!(
            fs::read_to_string(trash.join(format!("{ID}.md"))).unwrap(),
            note
        );
        let record = fs::read_to_string(trash.join(format!("{ID}.yaml"))).unwrap();
        assert!(
            record.contains("original_path: \"notes/projects/antenna.md\""),
            "{record}"
        );
        assert!(record.starts_with("deleted: 20"), "{record}");
        // History stays, with the deleted text added last (ADR-0011); the
        // note is no longer listed.
        let snapshots = vault.snapshots(ID).unwrap();
        assert_eq!(snapshots.len(), 2);
        assert_eq!(vault.read_snapshot(ID, &snapshots[1]).unwrap(), note);
        assert!(dir.path().join(HISTORY_DIR).join(ID).exists());
        assert!(vault.list_notes().unwrap().is_empty());
        assert_eq!(vault.list_trash().unwrap(), [trashed]);
    }

    #[test]
    fn a_note_without_id_gets_a_new_key_and_stays_unchanged() {
        let (dir, vault) = vault();
        fs::write(dir.path().join("notes/plain.md"), "no front matter").unwrap();
        let trashed = vault.trash_note("plain.md").unwrap();
        assert!(is_ulid(&trashed.key));
        let moved = dir
            .path()
            .join(TRASH_DIR)
            .join(format!("{}.md", trashed.key));
        assert_eq!(fs::read_to_string(moved).unwrap(), "no front matter");
    }

    #[test]
    fn a_trashed_note_can_be_read() {
        let (dir, vault) = vault();
        let note = format!("---\nid: {ID}\n---\n# Antenna\n");
        fs::write(dir.path().join("notes/antenna.md"), &note).unwrap();
        let trashed = vault.trash_note("antenna.md").unwrap();
        assert_eq!(vault.read_trashed(&trashed.key).unwrap(), note);
        assert!(matches!(
            vault.read_trashed("../notes/antenna"),
            Err(VaultError::InvalidPath(_))
        ));
        vault.restore_note(&trashed.key).unwrap();
        assert!(vault.read_trashed(&trashed.key).is_err());
    }

    #[test]
    fn same_ids_get_numbered_keys() {
        let (dir, vault) = vault();
        let note = format!("---\nid: {ID}\n---\nx");
        fs::write(dir.path().join("notes/a.md"), &note).unwrap();
        fs::write(dir.path().join("notes/a 2.md"), &note).unwrap();
        assert_eq!(vault.trash_note("a.md").unwrap().key, ID);
        assert_eq!(vault.trash_note("a 2.md").unwrap().key, format!("{ID}-2"));
        assert_eq!(vault.list_trash().unwrap().len(), 2);
    }

    #[test]
    fn trashed_notes_are_found_by_id() {
        let (dir, vault) = vault();
        assert_eq!(vault.find_trashed(ID), None);
        let note = format!("---\nid: {ID}\n---\nx");
        fs::write(dir.path().join("notes/a.md"), &note).unwrap();
        fs::write(dir.path().join("notes/a 2.md"), &note).unwrap();
        vault.trash_note("a.md").unwrap();
        vault.trash_note("a 2.md").unwrap();
        assert_eq!(
            vault.find_trashed(&ID.to_ascii_lowercase()).as_deref(),
            Some(ID)
        );
        vault.restore_note(ID).unwrap();
        assert_eq!(vault.find_trashed(ID), Some(format!("{ID}-2")));
        assert_eq!(vault.find_trashed("not-an-id"), None);
    }

    #[test]
    fn trashed_notes_with_one_id_are_told_apart_by_their_paths() {
        let (dir, vault) = vault();
        let note = format!("---\nid: {ID}\n---\nx");
        fs::write(dir.path().join("notes/a.md"), &note).unwrap();
        fs::write(dir.path().join("notes/b.md"), &note).unwrap();
        fs::write(dir.path().join("notes/c.md"), &note).unwrap();
        for name in ["a.md", "b.md", "c.md"] {
            vault.trash_note(name).unwrap();
        }
        let not = |path: &'static str| move |p: &str| p != path;
        assert_eq!(
            vault.find_trashed_skipping(ID, |p| p == "notes/a.md"),
            Some(format!("{ID}-2"))
        );
        assert_eq!(
            vault.find_trashed_skipping(ID, not("notes/c.md")),
            Some(format!("{ID}-3"))
        );
        assert_eq!(vault.find_trashed_skipping(ID, |_| true), None);
        assert_eq!(vault.find_trashed_skipping("not-an-id", |_| false), None);
    }

    #[test]
    fn restore_goes_back_or_next_to_a_taken_path() {
        let (dir, vault) = vault();
        let note = format!("---\nid: {ID}\n---\n# Antenna\n");
        fs::write(dir.path().join("notes/antenna.md"), &note).unwrap();
        let trashed = vault.trash_note("antenna.md").unwrap();
        fs::write(
            dir.path().join("notes/antenna.md"),
            "# A new note meanwhile\n",
        )
        .unwrap();

        assert_eq!(vault.restore_note(&trashed.key).unwrap(), "antenna-2.md");
        assert_eq!(
            fs::read_to_string(dir.path().join("notes/antenna-2.md")).unwrap(),
            note
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("notes/antenna.md")).unwrap(),
            "# A new note meanwhile\n"
        );
        assert!(vault.list_trash().unwrap().is_empty());
        assert_eq!(fs::read_dir(dir.path().join(TRASH_DIR)).unwrap().count(), 0);
    }

    #[test]
    fn restore_falls_back_to_the_notes_folder() {
        let (dir, vault) = vault();
        fs::create_dir(dir.path().join("notes/projects")).unwrap();
        fs::write(dir.path().join("notes/projects/antenna.md"), "mine").unwrap();
        let trashed = vault.trash_note("projects/antenna.md").unwrap();
        fs::write(dir.path().join("notes/projects/antenna.md"), "new").unwrap();
        assert_eq!(vault.restore_note(&trashed.key).unwrap(), "antenna.md");
        assert_eq!(
            fs::read_to_string(dir.path().join("notes/antenna.md")).unwrap(),
            "mine"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("notes/projects/antenna.md")).unwrap(),
            "new"
        );
    }

    #[test]
    fn restore_into_a_folder_that_is_gone() {
        let (dir, vault) = vault();
        fs::create_dir(dir.path().join("notes/old")).unwrap();
        fs::write(dir.path().join("notes/old/n.md"), "x").unwrap();
        let trashed = vault.trash_note("old/n.md").unwrap();
        fs::remove_dir(dir.path().join("notes/old")).unwrap();
        assert_eq!(vault.restore_note(&trashed.key).unwrap(), "old/n.md");
        assert_eq!(
            fs::read_to_string(dir.path().join("notes/old/n.md")).unwrap(),
            "x"
        );
    }

    #[test]
    fn keys_and_records_are_checked() {
        let (_dir, vault) = vault();
        for bad in [
            "../x",
            "",
            "not-a-key",
            &format!("{ID}-1"),
            &format!("{ID}/x"),
        ] {
            assert!(
                matches!(vault.restore_note(bad), Err(VaultError::InvalidPath(_))),
                "{bad}"
            );
        }
        let odd = "dir/Notiz \"mit\" Zeichen\\.md";
        let record = format!("original_path: {}\n", yaml_quote(odd));
        assert_eq!(record_value(&record, "original_path").as_deref(), Some(odd));
        assert_eq!(
            record_value("deleted: 2026-10-16T10:00:00Z", "deleted").as_deref(),
            Some("2026-10-16T10:00:00Z")
        );
    }

    #[test]
    fn restore_ignores_paths_outside_notes() {
        let (dir, vault) = vault();
        let trash = dir.path().join(TRASH_DIR);
        fs::create_dir_all(&trash).unwrap();
        let other = "01ARZ3NDEKTSV4RRFFQ69G5FAW";
        for (key, original) in [
            // Written by the M1 builds before the notes/ folder existed.
            (ID, "projekte/antenne.md"),
            (other, "../outside.md"),
        ] {
            fs::write(trash.join(format!("{key}.md")), key).unwrap();
            fs::write(
                trash.join(format!("{key}.yaml")),
                format!("original_path: {}\n", yaml_quote(original)),
            )
            .unwrap();
        }
        assert_eq!(vault.restore_note(ID).unwrap(), "antenne.md");
        assert_eq!(vault.restore_note(other).unwrap(), "outside.md");
        assert_eq!(
            fs::read_to_string(dir.path().join("notes/outside.md")).unwrap(),
            other
        );
        assert!(!dir.path().join("outside.md").exists());
        assert!(!dir.path().join("projekte").exists());
    }

    #[test]
    fn a_restore_into_another_folder_keeps_links_working() {
        let (dir, vault) = vault();
        let root = dir.path();
        let png = vault
            .add_attachment("projects/antenna.md", "plan.png", b"png")
            .unwrap();
        fs::create_dir_all(root.join("notes/projects")).unwrap();
        fs::write(root.join("notes/projects/photo.png"), "next to it").unwrap();
        let note = format!(
            "---\nid: {ID}\n---\n# Antenna\n{}\n![p](photo.png) ![gone](missing.png) \
             [web](https://example.org)\n",
            png.markdown
        );
        fs::write(root.join("notes/projects/antenna.md"), &note).unwrap();
        let trashed = vault.trash_note("projects/antenna.md").unwrap();
        fs::write(root.join("notes/projects/antenna.md"), "taken").unwrap();

        assert_eq!(vault.restore_note(&trashed.key).unwrap(), "antenna.md");
        let restored = fs::read_to_string(root.join("notes/antenna.md")).unwrap();
        assert!(
            restored.contains(&format!("](../{})", png.path)),
            "{restored}"
        );
        assert!(restored.contains("![p](projects/photo.png)"), "{restored}");
        assert!(restored.contains("![gone](missing.png)"), "{restored}");
        assert!(
            restored.contains("[web](https://example.org)"),
            "{restored}"
        );
        assert!(restored.contains(&format!("id: {ID}")), "{restored}");
        // The text as deleted is in the history.
        let snapshots = vault.snapshots(ID).unwrap();
        let last = snapshots.last().unwrap();
        assert_eq!(vault.read_snapshot(ID, last).unwrap(), note);
        // Both images resolve from the restored note.
        for link in [
            png.path.replacen("attachments", "../attachments", 1),
            "projects/photo.png".into(),
        ] {
            assert!(
                vault.read_linked_file("antenna.md", &link).is_ok(),
                "{link}"
            );
        }
    }

    #[test]
    fn a_restore_to_the_same_folder_changes_nothing() {
        let (dir, vault) = vault();
        let note = format!("---\nid: {ID}\n---\n![p](photo.png)\n");
        fs::create_dir_all(dir.path().join("notes/p")).unwrap();
        fs::write(dir.path().join("notes/p/photo.png"), "x").unwrap();
        fs::write(dir.path().join("notes/p/n.md"), &note).unwrap();
        let trashed = vault.trash_note("p/n.md").unwrap();
        fs::write(dir.path().join("notes/p/n.md"), "taken").unwrap();
        fs::write(dir.path().join("notes/n.md"), "taken too").unwrap();
        assert_eq!(vault.restore_note(&trashed.key).unwrap(), "n-2.md");
        // Restored one level up: the link is rewritten …
        assert!(
            fs::read_to_string(dir.path().join("notes/n-2.md"))
                .unwrap()
                .contains("![p](p/photo.png)")
        );
        // … but a restore to its own path leaves the text alone.
        let back = vault.trash_note("n-2.md").unwrap();
        let before =
            fs::read_to_string(dir.path().join(TRASH_DIR).join(format!("{}.md", back.key)))
                .unwrap();
        assert_eq!(vault.restore_note(&back.key).unwrap(), "n-2.md");
        assert_eq!(
            fs::read_to_string(dir.path().join("notes/n-2.md")).unwrap(),
            before
        );
    }
}
