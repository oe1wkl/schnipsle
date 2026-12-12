// SPDX-License-Identifier: Apache-2.0
//! Matching an archive's notes with the vault's (format.md §13.3 rules
//! 2–8): the [`Planner`] behind [`super::plan`].

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use schnipsle_core::attachments::{attachment_hash, sidecar_of};
use schnipsle_core::history::snapshot_text;
use schnipsle_core::smart_folders::SmartFolder;
use schnipsle_core::stamp::is_ulid;
use schnipsle_core::trash::original_path_of;
use schnipsle_core::vault::{sha256_hex, sha256_hex_of, title_of};
use schnipsle_core::{LogAction, LogEntry, SmartFolderError, SmartFolders, Vault, front_matter};

use super::reading::{Contents, HISTORY, NOTES, Opened, SMART_FOLDERS, TRASH, placeholder_exists};
use super::{ArchiveNote, Imported, Kind, NoteWork, TrashWork, VaultNote};
use crate::note::Notice;
use crate::pipeline::{ImportError, PlanItem, PlannedAction, SkipReason};

/// The attachments to copy, their sidecars, and the files of `attachments/`
/// whose content does not match their name (rule 7).
pub(super) struct AttachmentPlan {
    pub(super) copy: Vec<String>,
    pub(super) records: Vec<String>,
    pub(super) mismatched: Vec<String>,
}

/// What [`plan`] keeps track of.
pub(super) struct Planner<'a> {
    pub(super) vault: &'a Vault,
    pub(super) opened: Opened<'a>,
    pub(super) contents: &'a Contents,
    pub(super) imported: Imported,
    /// The vault's notes with an `id` of the archive, oldest first
    /// (ADR-0053).
    pub(super) here: HashMap<String, Vec<VaultNote>>,
    /// The `id`s of all the vault's notes.
    pub(super) ids_here: HashSet<String>,
    /// The archive's notes with each `id`, oldest first: the first is matched
    /// (rule 3).
    pub(super) firsts: HashMap<String, String>,
    /// What became of the first note with each `id`: `true` if it is
    /// written.
    pub(super) first_written: HashMap<String, bool>,
    /// Texts planned so far with each `id`.
    pub(super) planned: HashMap<String, Vec<String>>,
    /// The vault's notes planned to be updated, by path: their text is not
    /// the vault's once the import is done.
    pub(super) updated: HashSet<String>,
    /// Paths (lower case) planned for new notes.
    pub(super) reserved: HashSet<String>,
    pub(super) items: Vec<PlanItem>,
    pub(super) notes: Vec<NoteWork>,
    pub(super) notices: Vec<Notice>,
}

/// The report line of a note left out, for `reason`, with the note here.
#[allow(clippy::unnecessary_wraps)] // the shape of [`Planner::note`]'s result
fn skipped(
    mut item: PlanItem,
    reason: SkipReason,
    path: Option<&str>,
) -> Result<(PlanItem, Option<NoteWork>), ImportError> {
    item.reason = Some(reason);
    item.path = path.map(str::to_owned);
    Ok((item, None))
}

/// The second of a snapshot's name: `20261105T183000Z-1.md.zst` →
/// `20261105T183000Z`.
fn second_of(name: &str) -> &str {
    let stem = name.trim_end_matches(".md.zst");
    stem.split_once('-').map_or(stem, |(second, _)| second)
}

pub(super) fn stem_of(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.get(..name.len().saturating_sub(3)).unwrap_or(name)
}

/// The log entry of a note written to `path` (below `notes/`).
fn entry(source_id: String, id: &str, path: &str, action: LogAction, text: &[u8]) -> LogEntry {
    LogEntry {
        source_id,
        id: id.to_owned(),
        path: format!("{NOTES}{path}"),
        action,
        source_modified: None,
        hash: sha256_hex(text),
        replaced: None,
        kept: false,
    }
}

impl Planner<'_> {
    /// Plans every note of the archive (rules 2–4), first the first note
    /// with each `id`, so the others know its fate; then lists them in the
    /// order of their paths in the archive, with those that cannot be read.
    pub(super) fn decide(
        &mut self,
        notes: &[ArchiveNote],
        unreadable: Vec<(String, String)>,
    ) -> Result<(), ImportError> {
        let (first, others): (Vec<_>, Vec<_>) = notes.iter().partition(|n| {
            n.id.as_ref()
                .is_none_or(|id| self.firsts.get(id) == Some(&n.path))
        });
        let mut decided: BTreeMap<String, (PlanItem, Option<NoteWork>)> = BTreeMap::new();
        for note in first.into_iter().chain(others) {
            let decision = self.note(note)?;
            decided.insert(note.path.clone(), decision);
        }
        for (path, why) in unreadable {
            let item = PlanItem {
                source_id: format!("path:{path}"),
                title: stem_of(&path).to_owned(),
                action: PlannedAction::Skip,
                reason: Some(SkipReason::Failed),
                path: None,
                problems: vec![why],
                trashed: false,
            };
            decided.insert(path, (item, None));
        }
        for (_, (item, work)) in decided {
            if let Some(mut work) = work {
                work.item = self.items.len();
                self.notes.push(work);
            }
            self.items.push(item);
        }
        Ok(())
    }

    /// The texts of the snapshots of `id` in the archive.
    fn archive_history(&mut self, id: &str) -> Vec<String> {
        let names = self.contents.history.get(id).cloned().unwrap_or_default();
        names
            .iter()
            .filter_map(|name| {
                let bytes = self.opened.read(&format!("{HISTORY}{id}/{name}")).ok()?;
                snapshot_text(&bytes).ok()
            })
            .collect()
    }

    /// The texts of the snapshots of `id` in the vault.
    fn vault_history(&self, id: &str) -> Result<Vec<String>, ImportError> {
        Ok(self
            .vault
            .snapshots(id)?
            .iter()
            .filter_map(|name| self.vault.read_snapshot(id, name).ok())
            .collect())
    }

    /// The note here with `id` that has `text` but for `modified` and
    /// `pinned` (rules 2.2 and 2.6), if there is one. A note this import
    /// updates does not count: its text is gone once the import is done.
    fn same_here(&self, id: &str, text: &str) -> Option<String> {
        self.here
            .get(id)
            .into_iter()
            .flatten()
            .filter(|n| !self.updated.contains(&n.path))
            .find(|n| front_matter::same_text(&n.text, text))
            .map(|n| n.path.clone())
    }

    /// Whether a note with `id` and `text` (but for `modified` and `pinned`)
    /// is planned already.
    fn same_planned(&self, id: &str, text: &str) -> bool {
        self.planned
            .get(id)
            .is_some_and(|texts| texts.iter().any(|t| front_matter::same_text(t, text)))
    }

    /// A free path for a new note at `path` (below `notes/`), or beside it.
    fn reserve(&mut self, path: &str) -> Result<String, ImportError> {
        let reserved = &self.reserved;
        let free = self
            .vault
            .free_path_beside(path, |p| reserved.contains(p))?;
        self.reserved.insert(free.to_lowercase());
        Ok(free)
    }

    /// The report line for `note`, and what to write unless it is skipped
    /// (rules 2–4).
    fn note(&mut self, note: &ArchiveNote) -> Result<(PlanItem, Option<NoteWork>), ImportError> {
        let mut item = PlanItem {
            source_id: note
                .id
                .clone()
                .unwrap_or_else(|| format!("path:{}", note.path)),
            title: title_of(&note.text, stem_of(&note.path)),
            action: PlannedAction::Skip,
            reason: None,
            path: None,
            problems: Vec::new(),
            trashed: false,
        };
        let Some(id) = note.id.clone() else {
            return self.without_id(note, item);
        };
        let first = self.firsts.get(&id) == Some(&note.path);
        let main = self
            .here
            .get(&id)
            .and_then(|notes| notes.first())
            .map(|n| (n.path.clone(), n.text.clone(), n.hash.clone()));

        if let Some(path) = self.same_here(&id, &note.text) {
            return skipped(item, SkipReason::Same, Some(&path));
        }
        if self.same_planned(&id, &note.text) {
            return skipped(item, SkipReason::Same, None);
        }

        let (kind, path) = match main {
            None if !first && self.first_written.get(&id) == Some(&false) => {
                // The first is not written (in the trash here): nor are the others.
                return skipped(item, SkipReason::InTrash, None);
            }
            None if first && self.vault.find_trashed(&id).is_some() => {
                self.first_written.insert(id, false);
                return skipped(item, SkipReason::InTrash, None);
            }
            None if first => {
                item.action = PlannedAction::Add;
                item.path = Some(self.reserve(&note.path)?);
                (Kind::Add, note.path.clone())
            }
            None => {
                item.action = PlannedAction::Copy;
                item.path = Some(self.reserve(&note.path)?);
                (Kind::Copy, note.path.clone())
            }
            Some((beside, _, _)) if !first => {
                item.action = PlannedAction::Copy;
                item.path = Some(self.reserve(&beside)?);
                (Kind::Copy, beside)
            }
            Some((main_path, main_text, main_hash)) => {
                let theirs = self.archive_history(&id);
                let ours = self.vault_history(&id)?;
                let in_theirs = theirs
                    .iter()
                    .any(|t| front_matter::same_text(t, &main_text));
                let by_import = self
                    .imported
                    .by_id
                    .get(&id)
                    .is_some_and(|e| e.hash == main_hash);
                let in_ours = ours.iter().any(|t| front_matter::same_text(t, &note.text));
                if (in_theirs || by_import) && !in_ours {
                    item.action = PlannedAction::Update;
                    item.path = Some(main_path.clone());
                    self.updated.insert(main_path.clone());
                    (Kind::Update(main_hash), main_path)
                } else if in_ours && !in_theirs {
                    return skipped(item, SkipReason::NewerHere, Some(&main_path));
                } else {
                    item.action = PlannedAction::Copy;
                    item.path = Some(self.reserve(&main_path)?);
                    (Kind::Copy, main_path)
                }
            }
        };
        if first {
            self.first_written.insert(id.clone(), true);
        }
        self.planned
            .entry(id.clone())
            .or_default()
            .push(note.text.clone());
        let action = if matches!(kind, Kind::Update(_)) {
            LogAction::Updated
        } else {
            LogAction::Added
        };
        let logged = item.path.clone().unwrap_or_default();
        let work = NoteWork {
            item: 0,
            kind,
            path,
            entry: entry(id.clone(), &id, &logged, action, note.text.as_bytes()),
            text: note.text.clone(),
        };
        Ok((item, Some(work)))
    }

    /// A note without a valid `id` (rule 4): added with front matter, unless
    /// the note an earlier archive import made of it is still here.
    fn without_id(
        &mut self,
        note: &ArchiveNote,
        mut item: PlanItem,
    ) -> Result<(PlanItem, Option<NoteWork>), ImportError> {
        if let Some(before) = self.imported.by_source_id.get(&item.source_id) {
            let here = self
                .vault
                .find_note(&before.id, before.path.strip_prefix(NOTES));
            if here.is_some() || self.vault.find_trashed(&before.id).is_some() {
                item.reason = Some(SkipReason::ImportedBefore);
                item.path = here;
                return Ok((item, None));
            }
        }
        item.action = PlannedAction::Add;
        let path = self.reserve(&note.path)?;
        item.path = Some(path.clone());
        let work = NoteWork {
            item: 0,
            kind: Kind::AddWithoutId,
            path: note.path.clone(),
            // `id` and `hash` are set when the note gets its front matter.
            entry: entry(item.source_id.clone(), "", &path, LogAction::Added, b""),
            text: note.text.clone(),
        };
        Ok((item, Some(work)))
    }

    /// The notes of the archive's trash that go into the vault's (rule 5),
    /// how many it knows already, and the ids of them all.
    pub(super) fn trash(&mut self) -> (Vec<TrashWork>, usize, Vec<String>) {
        let mut work = Vec::new();
        let mut known = 0;
        let mut ids = Vec::new();
        let mut taken: HashSet<String> = self.planned.keys().cloned().collect();
        for key in &self.contents.trash {
            let (Ok(note), Ok(record)) = (
                self.opened.read(&format!("{TRASH}{key}.md")),
                self.opened.read(&format!("{TRASH}{key}.yaml")),
            ) else {
                self.notices.push(Notice::general(format!(
                    "The note {key} in the archive's trash cannot be read; it is not imported."
                )));
                continue;
            };
            let text = String::from_utf8_lossy(&note).into_owned();
            let id = front_matter::get(&text, "id")
                .filter(|id| is_ulid(id))
                .or_else(|| {
                    let id = key.split_once('-').map_or(key.as_str(), |(id, _)| id);
                    is_ulid(id).then(|| id.to_owned())
                })
                .map(|id| id.to_ascii_uppercase());
            let Some(id) = id else {
                self.notices.push(Notice::general(format!(
                    "The note {key} in the archive's trash has no id; it is not imported."
                )));
                continue;
            };
            ids.push(id.clone());
            let here = self.ids_here.contains(&id) || self.vault.find_trashed(&id).is_some();
            if here || !taken.insert(id.clone()) {
                known += 1;
                continue;
            }
            let record_text = String::from_utf8_lossy(&record);
            let original = original_path_of(&record_text)
                .filter(|p| p.starts_with(NOTES))
                .unwrap_or_else(|| format!("{NOTES}{key}.md"));
            let below = original.strip_prefix(NOTES).unwrap_or(&original).to_owned();
            self.items.push(PlanItem {
                source_id: id.clone(),
                title: title_of(&text, stem_of(&below)),
                action: PlannedAction::Add,
                reason: None,
                path: Some(below),
                problems: Vec::new(),
                trashed: true,
            });
            let mut logged = entry(id.clone(), &id, "", LogAction::Added, &note);
            logged.path = original;
            work.push(TrashWork {
                item: self.items.len() - 1,
                id,
                note,
                record,
                entry: logged,
            });
        }
        (work, known, ids)
    }

    /// The snapshots to copy (rule 6): of every note of the archive and of
    /// its trash with a valid `id`, those the vault lacks.
    pub(super) fn snapshots(
        &mut self,
        ids: BTreeSet<String>,
    ) -> Result<Vec<(String, String)>, ImportError> {
        let mut copy = Vec::new();
        for id in ids {
            let Some(names) = self.contents.history.get(&id) else {
                continue;
            };
            let here = self.vault.snapshots(&id)?;
            for name in names {
                let same_second: Vec<&String> = here
                    .iter()
                    .filter(|n| second_of(n) == second_of(name))
                    .collect();
                if !same_second.is_empty() {
                    let Ok(text) = self
                        .opened
                        .read(&format!("{HISTORY}{id}/{name}"))
                        .map_err(|e| e.to_string())
                        .and_then(|bytes| snapshot_text(&bytes).map_err(|e| e.to_string()))
                    else {
                        continue;
                    };
                    let lacks = same_second
                        .iter()
                        .all(|n| self.vault.read_snapshot(&id, n).is_ok_and(|t| t != text));
                    if !lacks {
                        continue;
                    }
                }
                copy.push((id.clone(), name.to_owned()));
            }
        }
        Ok(copy)
    }

    /// The attachments to copy and their sidecars, and those whose content
    /// does not match their name (rule 7).
    pub(super) fn attachments(&mut self) -> Result<AttachmentPlan, ImportError> {
        let mut copy = Vec::new();
        let mut valid = HashSet::new();
        let mut mismatched = self.contents.misnamed.clone();
        for path in &self.contents.attachments {
            let full = self.vault.full_path(path);
            if full.exists() || placeholder_exists(&full) {
                valid.insert(path.as_str());
                continue;
            }
            let hash = self
                .opened
                .with(path, |source| Ok(sha256_hex_of(source)?))
                .map_err(|e| {
                    ImportError::Source(format!("The attachment {path} cannot be read: {e}"))
                })?;
            if attachment_hash(path) == Some(hash.as_str()) {
                valid.insert(path.as_str());
                copy.push(path.clone());
            } else {
                mismatched.push(path.clone());
            }
        }
        let records = self
            .contents
            .records
            .iter()
            .filter(|r| {
                sidecar_of(r).is_some_and(|a| valid.contains(a))
                    && !self.vault.full_path(r).exists()
            })
            .cloned()
            .collect();
        mismatched.sort();
        Ok(AttachmentPlan {
            copy,
            records,
            mismatched,
        })
    }

    /// The archive's smart folders the vault does not have, with the names
    /// they get (rule 8).
    pub(super) fn smart_folders(&mut self) -> Vec<SmartFolder> {
        if !self.contents.smart_folders {
            return Vec::new();
        }
        let theirs = self
            .opened
            .read(SMART_FOLDERS)
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .and_then(|text| SmartFolders::parse(&text).ok());
        let Some(theirs) = theirs else {
            self.notices.push(Notice::general(
                "The archive's smart folders cannot be read; none are added.",
            ));
            return Vec::new();
        };
        let ours = match self.vault.smart_folders() {
            Ok(ours) => ours,
            Err(e) => {
                self.notices.push(Notice::general(format!(
                    "This vault's smart folders cannot be read ({e}); none are added."
                )));
                return Vec::new();
            }
        };
        let known: HashSet<String> = ours.list().into_iter().map(|f| f.id).collect();
        theirs
            .list()
            .into_iter()
            .filter(|f| !known.contains(&f.id))
            .collect()
    }

    /// The names `folders` get when they are added (rule 8).
    pub(super) fn smart_folder_names(&self, folders: &[SmartFolder]) -> Vec<String> {
        let mut ours = self.vault.smart_folders().unwrap_or_default();
        merge(&mut ours, folders).unwrap_or_default()
    }
}

/// Adds the folders of `theirs` that `ours` does not have, in order, each
/// named with ` 2`, ` 3`, … if its name is taken, below its parent if `ours`
/// has that by then, else at the top level (rule 8). Returns their names.
pub(super) fn merge(
    ours: &mut SmartFolders,
    theirs: &[SmartFolder],
) -> Result<Vec<String>, SmartFolderError> {
    let list = ours.list();
    let mut ids: HashSet<String> = list.iter().map(|f| f.id.clone()).collect();
    let mut names: HashSet<String> = list.iter().map(|f| f.name.to_lowercase()).collect();
    let mut added = Vec::new();
    for folder in theirs {
        if !ids.insert(folder.id.clone()) {
            continue;
        }
        let mut name = folder.name.clone();
        let mut n = 2;
        while names.contains(&name.to_lowercase()) {
            name = format!("{} {n}", folder.name);
            n += 1;
        }
        names.insert(name.to_lowercase());
        let parent = folder.parent.as_deref().filter(|p| ids.contains(*p));
        ours.add_with_id(&folder.id, &name, &folder.query, parent, folder.sort)?;
        added.push(name);
    }
    Ok(added)
}
