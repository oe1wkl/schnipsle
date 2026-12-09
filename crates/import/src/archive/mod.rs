// SPDX-License-Identifier: Apache-2.0
//! Importing a Schnipsle archive (ADR-0061, format.md §13.3): a zip file
//! holding one folder that is a vault with the manifest
//! `.notesapp/archive.yaml`, or that folder unpacked.
//!
//! An archive has no adapter and no [`Batch`](crate::Batch): its notes are
//! written byte for byte and keep their `id`, `created` and `modified`.
//! [`plan`] is the dry run. It returns the same [`Plan`] as the other
//! sources, so the report, [`apply`](crate::apply), the import log and undo
//! are shared. Each note is matched by its `id` (§13.3 rule 2):
//!
//! - **added** if the vault has no note and no trashed note with it, at its
//!   path in the archive (numbered if the name is taken);
//! - **skipped** if the vault's note is the same but for `modified` and
//!   `pinned`, or only the vault's trash has the `id`;
//! - **updated** if the vault's note is an earlier version of the archive's:
//!   in the archive's history, or as the last archive import wrote it; the
//!   vault's version goes into the history first;
//! - **skipped** as newer here if the archive's text is in the vault's
//!   history;
//! - otherwise **kept as both**: the archive's text goes beside the vault's
//!   note as a copy with the same `id`.
//!
//! History snapshots, attachments, smart folders and the archive's trash are
//! added, never replaced (rules 5–8). Entries that leave the archive's folder
//! or are symbolic links stop the import before anything is read; other
//! files outside `notes/`, `attachments/` and `.notesapp/` are left out and
//! named (rule 11). Files are read straight from the zip, so an archive of
//! 2 GB needs no unpacked copy.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

use schnipsle_core::archive::{ARCHIVE_FILE, Manifest, ManifestError};
use schnipsle_core::smart_folders::SmartFolder;
use schnipsle_core::stamp::is_ulid;
use schnipsle_core::{LogEntry, Vault, front_matter};
use serde::Serialize;

use crate::note::{Notice, Source};
use crate::pipeline::{ImportError, Plan};
use matching::Planner;
use reading::{Location, NOTES, Opened, contents, display_name, locate, not_an_archive};

mod matching;
mod reading;
mod writing;

pub(crate) use writing::apply;

/// What the report says about an archive beyond its notes. Serialized with
/// camelCase names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveSummary {
    /// The name of the vault the notes come from (manifest `vault.name`).
    pub vault_name: Option<String>,
    /// When the archive was written (manifest `created`).
    pub created: String,
    /// What was chosen for it: `vault`, `notes`, `tag`, … (manifest `chosen`).
    pub chosen: Option<String>,
    /// The tag, smart folder or search it holds (manifest `name`).
    pub name: Option<String>,
    /// History snapshots to copy; after the import, those copied.
    pub snapshots: usize,
    /// Attachments to copy; after the import, those copied.
    pub attachments: usize,
    /// Smart folders to add, by the names they get.
    pub smart_folders: Vec<String>,
    /// Notes in the archive's trash whose `id` this vault knows: they stay
    /// as they are here.
    pub trash_known: usize,
    /// Files not imported (§13.3 rule 11): files and folders outside
    /// `notes/`, `attachments/` and `.notesapp/`, with `/` after a folder,
    /// and files in `notes/` that are not notes.
    pub left_out: Vec<String>,
    /// Attachments whose content does not match their name (rule 7): not
    /// copied.
    pub mismatched: Vec<String>,
}

/// A note of the archive.
struct ArchiveNote {
    /// Its path below `notes/`.
    path: String,
    text: String,
    /// Its valid `id`, upper case.
    id: Option<String>,
}

/// A note of the vault with an `id` the archive has.
struct VaultNote {
    path: String,
    text: String,
    hash: String,
}

/// How a note is written.
#[derive(Debug, Clone)]
enum Kind {
    /// At its path in the archive, or numbered beside it.
    Add,
    /// A note without a valid `id`: front matter is added when it is written
    /// (rule 4).
    AddWithoutId,
    /// Beside the note at `path`, as a copy with the same `id` (rule 2.6).
    Copy,
    /// Replacing the note at `path`, if it still has this hash (rule 2.4).
    Update(String),
}

/// A note ready to be written.
#[derive(Debug, Clone)]
struct NoteWork {
    /// Position in [`Plan::items`].
    item: usize,
    kind: Kind,
    /// For an add its path in the archive; for a copy or an update the
    /// vault's note.
    path: String,
    text: String,
    entry: LogEntry,
}

/// A note of the archive's trash ready to go into the vault's.
#[derive(Debug, Clone)]
struct TrashWork {
    item: usize,
    id: String,
    note: Vec<u8>,
    record: Vec<u8>,
    entry: LogEntry,
}

/// What [`apply`] writes besides the report: kept in the [`Plan`].
#[derive(Debug, Clone)]
pub(crate) struct ArchiveWork {
    location: Location,
    attachments: Vec<String>,
    records: Vec<String>,
    /// `(id, name)` of each snapshot to copy.
    snapshots: Vec<(String, String)>,
    notes: Vec<NoteWork>,
    trash: Vec<TrashWork>,
    smart_folders: Vec<SmartFolder>,
}

/// The latest entries of the archive imports that are not undone: by the
/// `id` of the note, and by `source_id` (rules 2.4 and 4).
#[derive(Default)]
struct Imported {
    by_id: HashMap<String, LogEntry>,
    by_source_id: HashMap<String, LogEntry>,
}

fn imported(vault: &Vault, notices: &mut Vec<Notice>) -> Result<Imported, ImportError> {
    let mut found = Imported::default();
    for (name, log) in vault.import_logs()? {
        let log = match log {
            Ok(log) => log,
            Err(e) => {
                notices.push(Notice::general(format!(
                    "The import log {name} cannot be read ({e}); the notes it lists count as \
                     not imported."
                )));
                continue;
            }
        };
        if log.source() != Source::SchnipsleArchive.id() || log.undone().is_some() {
            continue;
        }
        for entry in log.entries() {
            found
                .by_id
                .insert(entry.id.to_ascii_uppercase(), entry.clone());
            found.by_source_id.insert(entry.source_id.clone(), entry);
        }
    }
    Ok(found)
}

/// The dry run of importing the archive at `input` (a zip file or a folder
/// unpacked from one) into `vault`. Nothing is written; the [`Plan`] is the
/// report, and [`apply`](crate::apply) writes it.
///
/// # Errors
/// [`ImportError::Source`] if `input` is not an archive, one of a newer
/// format, or has an entry that leaves its folder or is a symbolic link
/// (rule 11); [`ImportError::Vault`] if the vault cannot be read.
pub fn plan(vault: &Vault, input: &Path) -> Result<Plan, ImportError> {
    let (location, files, macosx) = locate(input)?;
    let contents = contents(&files, macosx);
    let mut opened = Opened::open(&location)?;
    let manifest = read_manifest(input, &mut opened)?;
    let mut notices = Vec::new();
    let imported = imported(vault, &mut notices)?;
    let (notes, unreadable) = read_notes(&mut opened, &contents.notes);
    let ids: HashSet<&str> = notes.iter().filter_map(|n| n.id.as_deref()).collect();
    let here = notes_here(vault, &ids, &mut notices)?;

    let mut planner = Planner {
        vault,
        opened,
        contents: &contents,
        imported,
        here: here.notes,
        ids_here: here.ids,
        firsts: firsts(&notes),
        first_written: HashMap::new(),
        planned: HashMap::new(),
        updated: HashSet::new(),
        reserved: HashSet::new(),
        items: Vec::new(),
        notes: Vec::new(),
        notices,
    };
    planner.decide(&notes, unreadable)?;
    let (trash, trash_known, trash_ids) = planner.trash();
    let mut ids: BTreeSet<String> = notes.iter().filter_map(|n| n.id.clone()).collect();
    ids.extend(trash_ids);
    let snapshots = planner.snapshots(ids)?;
    let attachments = planner.attachments()?;
    let smart_folders = planner.smart_folders();

    let summary = ArchiveSummary {
        vault_name: manifest.vault_name,
        created: manifest.created,
        chosen: manifest.chosen.map(|c| c.as_str().to_owned()),
        name: manifest.name,
        snapshots: snapshots.len(),
        attachments: attachments.copy.len(),
        smart_folders: planner.smart_folder_names(&smart_folders),
        trash_known,
        left_out: contents.left_out.clone(),
        mismatched: attachments.mismatched,
    };
    let work = ArchiveWork {
        location: location.clone(),
        attachments: attachments.copy,
        records: attachments.records,
        snapshots,
        notes: planner.notes,
        trash,
        smart_folders,
    };
    Ok(Plan::for_archive(
        display_name(input),
        planner.items,
        planner.notices,
        summary,
        work,
    ))
}

/// The notes of the archive at `paths` (below `notes/`), and those that
/// cannot be read, with why.
fn read_notes(
    opened: &mut Opened<'_>,
    paths: &[String],
) -> (Vec<ArchiveNote>, Vec<(String, String)>) {
    let mut notes = Vec::new();
    let mut unreadable = Vec::new();
    for path in paths {
        match opened
            .read(&format!("{NOTES}{path}"))
            .map(String::from_utf8)
        {
            Ok(Ok(text)) => {
                let id = front_matter::get(&text, "id")
                    .filter(|id| is_ulid(id))
                    .map(|id| id.to_ascii_uppercase());
                notes.push(ArchiveNote {
                    path: path.clone(),
                    text,
                    id,
                });
            }
            Ok(Err(_)) => unreadable.push((path.clone(), "It is not UTF-8 text.".to_owned())),
            Err(e) => unreadable.push((path.clone(), format!("It cannot be read: {e}"))),
        }
    }
    (notes, unreadable)
}

fn read_manifest(input: &Path, opened: &mut Opened<'_>) -> Result<Manifest, ImportError> {
    let bytes = opened
        .read(ARCHIVE_FILE)
        .map_err(|e| not_an_archive(input, &format!("its manifest cannot be read ({e})")))?;
    let text = String::from_utf8(bytes)
        .map_err(|_| not_an_archive(input, "its manifest is not UTF-8 text"))?;
    Manifest::parse(&text).map_err(|e| match e {
        ManifestError::NewerFormat(_) => {
            ImportError::Source(format!("{} cannot be imported: {e}.", display_name(input)))
        }
        _ => not_an_archive(input, &e.to_string()),
    })
}

/// The vault's notes as the dry run needs them.
struct Here {
    /// Those with an `id` of the archive, by `id`, oldest first (ADR-0053).
    notes: HashMap<String, Vec<VaultNote>>,
    /// The `id`s of them all.
    ids: HashSet<String>,
}

/// The vault's notes with one of `ids`, and the `id`s of all its notes.
fn notes_here(
    vault: &Vault,
    ids: &HashSet<&str>,
    notices: &mut Vec<Notice>,
) -> Result<Here, ImportError> {
    let mut here: HashMap<String, Vec<(_, VaultNote)>> = HashMap::new();
    let mut all = HashSet::new();
    let mut not_downloaded = 0;
    for entry in vault.list_notes()? {
        if !entry.available {
            not_downloaded += 1;
            continue;
        }
        let Ok(note) = vault.read_note_text(&entry.path) else {
            continue;
        };
        let Some(id) = front_matter::get(&note.text, "id").map(|id| id.to_ascii_uppercase()) else {
            continue;
        };
        all.insert(id.clone());
        if ids.contains(id.as_str()) {
            let key = vault.created_key(&entry.path, &note.text);
            here.entry(id).or_default().push((
                key,
                VaultNote {
                    path: entry.path,
                    text: note.text,
                    hash: note.hash,
                },
            ));
        }
    }
    if not_downloaded > 0 {
        notices.push(Notice::general(format!(
            "{not_downloaded} notes of this vault are only in iCloud, so the dry run could not \
             compare them. A note of the archive with the id of one of them is added beside it."
        )));
    }
    let notes = here
        .into_iter()
        .map(|(id, mut notes)| {
            notes.sort_by(|a, b| a.0.cmp(&b.0));
            (id, notes.into_iter().map(|(_, n)| n).collect())
        })
        .collect();
    Ok(Here { notes, ids: all })
}

/// The path of the first of the archive's notes with each `id`: by
/// `created`, then the shorter path (ADR-0053, rule 3).
fn firsts(notes: &[ArchiveNote]) -> HashMap<String, String> {
    let mut firsts: HashMap<String, (Option<String>, usize, &str)> = HashMap::new();
    for note in notes {
        let Some(id) = &note.id else { continue };
        let key = (
            front_matter::get(&note.text, "created"),
            note.path.len(),
            note.path.as_str(),
        );
        firsts
            .entry(id.clone())
            .and_modify(|first| {
                if key < *first {
                    *first = key.clone();
                }
            })
            .or_insert(key);
    }
    firsts
        .into_iter()
        .map(|(id, (_, _, path))| (id, path.to_owned()))
        .collect()
}
