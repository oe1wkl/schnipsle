// SPDX-License-Identifier: Apache-2.0
//! The dry run ([`plan`]) and the import itself ([`apply`]), see the crate
//! documentation.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use schnipsle_core::attachments::{attachment_path, attachment_path_of_hash, link_from};
use schnipsle_core::dates::parse_rfc3339;
use schnipsle_core::document_text::TextRead;
use schnipsle_core::stamp::{new_ulid, now_ms, rfc3339_utc};
use schnipsle_core::{
    ImportLog, ImportLogError, LogAction, LogEntry, Vault, VaultError, front_matter,
};
use serde::Serialize;

use crate::archive::{ArchiveSummary, ArchiveWork};
use crate::note::{AttachmentData, Batch, ImportedNote, Notice, Source};
use crate::prepare::{self, Keys};

/// How many log entries are written ahead of their notes at a time.
pub(crate) const LOG_BATCH: usize = 25;

/// The problem for an update of a note the source has in its trash: an
/// import never deletes a note it wrote before (§12.1 rule 6).
const TRASHED_IN_SOURCE: &str = "It is in the trash in the source; here it stays where it is.";

/// The clock and the id generator, replaceable for tests.
pub trait Env {
    /// Milliseconds since the Unix epoch, now.
    fn now_ms(&self) -> u64;
    /// A new ULID.
    ///
    /// # Errors
    /// If no random numbers are available.
    fn new_id(&self) -> std::io::Result<String>;

    /// The text of each page of the document at `file`, for the text file
    /// beside an attachment that came with text from its source
    /// ([`crate::ImportedAttachment::text`], format.md §6). Without a reader
    /// for documents, as here, the source's text is used.
    ///
    /// # Errors
    /// If the file cannot be read as a document.
    fn document_text(&self, file: &Path) -> io::Result<Vec<String>> {
        let _ = file;
        Err(io::ErrorKind::Unsupported.into())
    }
}

/// The real clock and random ids.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemEnv;

impl Env for SystemEnv {
    fn now_ms(&self) -> u64 {
        now_ms()
    }

    fn new_id(&self) -> std::io::Result<String> {
        new_ulid()
    }
}

/// Errors that stop an import as a whole. Problems with single notes are in
/// the [`Plan`] and the [`Outcome`] instead.
#[derive(Debug)]
pub enum ImportError {
    /// Reading the vault or writing the import log failed.
    Vault(VaultError),
    /// The import log could not be written; nothing more is written.
    Log(ImportLogError),
    /// Reading the source failed (adapters).
    Source(String),
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Vault(e) => write!(f, "{e}"),
            Self::Log(e) => write!(f, "{e}"),
            Self::Source(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for ImportError {}

impl From<VaultError> for ImportError {
    fn from(e: VaultError) -> Self {
        Self::Vault(e)
    }
}

impl From<ImportLogError> for ImportError {
    fn from(e: ImportLogError) -> Self {
        Self::Log(e)
    }
}

impl From<std::io::Error> for ImportError {
    fn from(e: std::io::Error) -> Self {
        Self::Vault(e.into())
    }
}

/// What the import will do with a note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PlannedAction {
    /// Add it as a new note.
    Add,
    /// Replace the version an earlier import wrote (§12.3), or for an
    /// archive an earlier version of the note (§13.3 rule 2.4).
    Update,
    /// An archive's note written beside the vault's as a copy with the same
    /// `id`, as both changed (§13.3 rule 2.6).
    Copy,
    /// Leave it out, for the reason given.
    Skip,
}

/// Why a note is left out (format.md §12.3 rule 3). Serialized in camelCase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SkipReason {
    /// The batch has this `source_id` more than once; only the first counts.
    Duplicate,
    /// Imported before and changed here since.
    ChangedHere,
    /// Imported before and not newer in the source.
    NotNewer,
    /// Imported before, but the source or the log has no modification time.
    NoModifiedTime,
    /// Imported before, but the note is no longer in the vault.
    Missing,
    /// Imported before, and the note is in the trash here: deleted here, or
    /// trashed by the import as it was in the source's trash (§12.1 rule 6).
    InTrash,
    /// Changed, moved or deleted here between the dry run and the import.
    ChangedMeanwhile,
    /// Writing it failed; the problem says why.
    Failed,
    /// An archive's note that is here already, the same but for `modified`
    /// and `pinned` (§13.3 rules 2.2 and 2.6).
    Same,
    /// An archive's note whose text is an earlier version of the note here
    /// (§13.3 rule 2.5).
    NewerHere,
    /// An archive's note without `id` that an earlier archive import added
    /// and that is still here (§13.3 rule 4).
    ImportedBefore,
}

/// One note in the report. Serialized with camelCase names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanItem {
    /// The note's identifier in the source.
    pub source_id: String,
    /// Its title.
    pub title: String,
    /// What happens to it.
    pub action: PlannedAction,
    /// Why it is skipped.
    pub reason: Option<SkipReason>,
    /// The note's path relative to `notes/`: where it will be added (the
    /// name may still get a number), or the note it updates or that blocks
    /// the update.
    pub path: Option<String>,
    /// Things the user should know, e.g. a date that was not understood.
    pub problems: Vec<String>,
    /// A new note that goes to the trash, as it is in the source's trash
    /// (§12.1 rule 6). Serialized only when true.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub trashed: bool,
}

impl PlanItem {
    /// Skips the note after all, for `reason`, with the problem if any.
    pub(crate) fn skip(&mut self, (reason, problem): (SkipReason, Option<String>)) {
        self.action = PlannedAction::Skip;
        self.reason = Some(reason);
        self.problems.extend(problem);
    }
}

/// A note that could not be written: skipped as failed, with the error.
pub(crate) fn failed(e: &dyn fmt::Display) -> (SkipReason, Option<String>) {
    (SkipReason::Failed, Some(e.to_string()))
}

/// A note ready to be written.
#[derive(Debug, Clone)]
struct Prepared {
    /// Position in [`Plan::items`].
    item: usize,
    /// For a new note its folder in `notes/`, for an update the note's path.
    folder: String,
    title: String,
    text: String,
    attachments: Vec<PreparedAttachment>,
    entry: LogEntry,
    /// For an update: the note's hash when planned.
    expected_hash: Option<String>,
    /// Move the new note to the trash once written.
    trash: bool,
}

/// An attachment ready to be stored. A file of the source is read again
/// when it is stored, so a dry run of a large library holds only hashes.
#[derive(Debug, Clone)]
struct PreparedAttachment {
    name: String,
    content: Content,
    /// Where it will be stored, relative to the vault root.
    stored: String,
    /// The source's text of it, for its text file.
    text: Option<String>,
}

#[derive(Debug, Clone)]
enum Content {
    Bytes(Vec<u8>),
    /// A file of the source with the SHA-256 it had in the dry run.
    File(PathBuf, String),
}

/// The dry-run report, and what [`apply`] will write. Serialized with
/// camelCase names; what is to be written is not serialized.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    /// The source.
    pub source: Source,
    /// The chosen file or folder.
    pub input: String,
    /// Every note of the batch, in its order.
    pub items: Vec<PlanItem>,
    /// Notes about the import as a whole, from the adapter and the pipeline.
    pub notices: Vec<Notice>,
    /// The tags added to every note, without `#` (§12.1 rule 5).
    /// Serialized only when there are any.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// For an archive: what it adds besides notes, and what it leaves out.
    /// Serialized only for an archive.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub archive: Option<ArchiveSummary>,
    #[serde(skip)]
    prepared: Vec<Prepared>,
    #[serde(skip)]
    archive_work: Option<Box<ArchiveWork>>,
}

impl Plan {
    /// The plan of an archive import (see [`crate::archive`]).
    pub(crate) fn for_archive(
        input: String,
        items: Vec<PlanItem>,
        notices: Vec<Notice>,
        summary: ArchiveSummary,
        work: ArchiveWork,
    ) -> Self {
        Self {
            source: Source::SchnipsleArchive,
            input,
            items,
            notices,
            tags: Vec::new(),
            archive: Some(summary),
            prepared: Vec::new(),
            archive_work: Some(Box::new(work)),
        }
    }

    /// How many notes have `action`.
    #[must_use]
    pub fn count(&self, action: PlannedAction) -> usize {
        self.items.iter().filter(|i| i.action == action).count()
    }
}

/// The latest log entry per `source_id` of the batch's source (§12.3 rule
/// 1), and notices about logs that cannot be used.
fn imported_before(
    vault: &Vault,
    source: Source,
) -> Result<(HashMap<String, LogEntry>, Vec<Notice>), ImportError> {
    let mut latest = HashMap::new();
    let mut notices = Vec::new();
    for (name, log) in vault.import_logs()? {
        let log = match log {
            Ok(log) if log.format() > schnipsle_core::import_log::IMPORT_LOG_FORMAT => {
                notices.push(Notice::general(format!(
                    "The import log {name} is from a newer version; notes it lists count as \
                     not imported."
                )));
                continue;
            }
            Ok(log) => log,
            Err(e) => {
                notices.push(Notice::general(format!(
                    "The import log {name} cannot be read ({e}); notes it lists count as not \
                     imported."
                )));
                continue;
            }
        };
        if log.source() != source.id() {
            continue;
        }
        let undone = log.undone().is_some();
        for entry in log.entries() {
            if !undone || entry.kept {
                latest.insert(entry.source_id.clone(), entry);
            }
        }
    }
    Ok((latest, notices))
}

/// A valid RFC 3339 time from the source, or the import time with a problem.
fn time_or_now(value: Option<&str>, what: &str, now: &str, problems: &mut Vec<String>) -> String {
    match value.map(str::trim).filter(|v| !v.is_empty()) {
        Some(v) if parse_rfc3339(v).is_some() => v.to_owned(),
        Some(v) => {
            problems.push(format!(
                "The {what} time {v:?} was not understood; the import time is used."
            ));
            now.to_owned()
        }
        None => now.to_owned(),
    }
}

/// The note's text with attachment links pointing to where the attachments
/// will be stored, relative to a note in `folder`; and the attachments.
fn with_attachments(
    note: &ImportedNote,
    body: String,
    folder: &str,
    problems: &mut Vec<String>,
) -> (String, Vec<PreparedAttachment>) {
    let mut body = body;
    let mut files = Vec::new();
    // Any name in the folder: only the folder's depth matters for the link.
    let note_path = format!("{folder}/note.md");
    for attachment in &note.attachments {
        let unreadable = || {
            format!(
                "The attachment {} cannot be read; its link is left as it is.",
                attachment.file_name
            )
        };
        let (stored, content) = match &attachment.data {
            AttachmentData::Bytes(bytes) => (
                attachment_path(&attachment.file_name, bytes),
                Content::Bytes(bytes.clone()),
            ),
            AttachmentData::File(file) => {
                let Ok(hash) = fs::File::open(file)
                    .and_then(|mut f| schnipsle_core::vault::sha256_hex_of(&mut f))
                else {
                    problems.push(unreadable());
                    continue;
                };
                (
                    attachment_path_of_hash(&attachment.file_name, &hash),
                    Content::File(file.clone(), hash),
                )
            }
        };
        let Some(stored) = stored else {
            problems.push(format!(
                "The attachment {} has no usable extension; its link is left as it is.",
                attachment.file_name
            ));
            continue;
        };
        body = prepare::rewrite_link(&body, &attachment.link, &link_from(&note_path, &stored));
        files.push(PreparedAttachment {
            name: attachment.file_name.clone(),
            content,
            stored,
            text: attachment.text.clone().filter(|t| !t.trim().is_empty()),
        });
    }
    (body, files)
}

/// The note an earlier import wrote, as it may be updated (§12.3).
struct Target {
    /// Its path relative to `notes/`.
    path: String,
    /// Its `created`, which an update keeps.
    created: Option<String>,
    /// Its hash now.
    hash: String,
}

/// Whether the note `entry` logged may be replaced by a version from the
/// source modified at `source_modified` (§12.3 rules 2 and 3); if not, why,
/// with the note's path if it still exists.
fn update_target(
    vault: &Vault,
    entry: &LogEntry,
    source_modified: Option<&str>,
) -> Result<Result<Target, (SkipReason, Option<String>)>, ImportError> {
    let Some(path) = vault.find_note(&entry.id, entry.path.strip_prefix("notes/")) else {
        let reason = if vault.find_trashed(&entry.id).is_some() {
            SkipReason::InTrash
        } else {
            SkipReason::Missing
        };
        return Ok(Err((reason, None)));
    };
    let current = vault.read_note_text(&path)?;
    if current.hash != entry.hash {
        return Ok(Err((SkipReason::ChangedHere, Some(path))));
    }
    let newer = source_modified.and_then(parse_rfc3339);
    let older = entry.source_modified.as_deref().and_then(parse_rfc3339);
    Ok(match (newer, older) {
        (Some(new), Some(old)) if new > old => Ok(Target {
            created: front_matter::get(&current.text, "created"),
            hash: current.hash,
            path,
        }),
        (Some(_), Some(_)) => Err((SkipReason::NotNewer, Some(path))),
        _ => Err((SkipReason::NoModifiedTime, Some(path))),
    })
}

/// The folder of the note at `path` (relative to `notes/`).
fn folder_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// Checks that `input`, the file or folder chosen for an import, is neither
/// in `vault` nor contains it: importing a vault's own notes would add them
/// a second time.
///
/// # Errors
/// [`ImportError::Source`] if it is.
pub fn check_input(vault: &Vault, input: &std::path::Path) -> Result<(), ImportError> {
    let canonical = |p: &std::path::Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let root = canonical(vault.root());
    let input = canonical(input);
    if input.starts_with(&root) {
        return Err(ImportError::Source(
            "This is in the open vault. Choose files from outside it; the vault's notes are \
             there already."
                .to_owned(),
        ));
    }
    if root.starts_with(&input) {
        return Err(ImportError::Source(
            "This folder contains the open vault. Choose a folder outside it.".to_owned(),
        ));
    }
    Ok(())
}

/// The dry run: what importing `batch` into `vault` would do. Nothing is
/// written. `env` supplies the import time for notes without dates and
/// their new ids.
///
/// # Errors
/// [`ImportError::Vault`] if the import logs cannot be listed, or no id can
/// be generated.
pub fn plan(vault: &Vault, batch: &Batch, env: &dyn Env) -> Result<Plan, ImportError> {
    plan_tagged(vault, batch, &[], env)
}

/// [`plan`], with `tags` (without `#`, e.g. from [`typed_tags`]) added to
/// the final tag line of every note (format.md §12.1 rule 5), unless its
/// text has them already. The log of the run lists them.
///
/// [`typed_tags`]: crate::typed_tags
///
/// # Errors
/// As [`plan`].
pub fn plan_tagged(
    vault: &Vault,
    batch: &Batch,
    tags: &[String],
    env: &dyn Env,
) -> Result<Plan, ImportError> {
    let (before, mut notices) = imported_before(vault, batch.source)?;
    notices.splice(0..0, batch.notices.iter().cloned());
    let mut planner = Planner {
        vault,
        env,
        source: batch.source,
        tags,
        now: rfc3339_utc(env.now_ms()),
        before,
        seen: HashSet::new(),
        reserved: HashSet::new(),
    };
    let mut items = Vec::new();
    let mut prepared = Vec::new();
    for note in &batch.notes {
        let (item, ready) = planner.note(note)?;
        if let Some(mut ready) = ready {
            ready.item = items.len();
            prepared.push(ready);
        }
        items.push(item);
    }
    Ok(Plan {
        source: batch.source,
        input: batch.input.clone(),
        items,
        notices,
        tags: tags.to_vec(),
        archive: None,
        prepared,
        archive_work: None,
    })
}

/// What [`plan`] keeps track of across the notes of a batch.
struct Planner<'a> {
    vault: &'a Vault,
    env: &'a dyn Env,
    source: Source,
    /// The tags added to every note.
    tags: &'a [String],
    /// The import time, for notes without dates.
    now: String,
    /// The latest log entry per `source_id`.
    before: HashMap<String, LogEntry>,
    /// The `source_id`s planned so far.
    seen: HashSet<String>,
    /// The paths (lowercase) planned for new notes so far.
    reserved: HashSet<String>,
}

impl Planner<'_> {
    /// The file a note becomes (§12.1): links to where its attachments will
    /// be stored relative to a note in `folder`, the final tag line (with
    /// the tags the user added to the whole import) and the front matter of
    /// `keys`; and the attachments to store.
    fn file_text(
        &self,
        note: &ImportedNote,
        body: &str,
        folder: &str,
        keys: &Keys<'_>,
        problems: &mut Vec<String>,
    ) -> (String, Vec<PreparedAttachment>) {
        let (body, attachments) = with_attachments(note, body.to_owned(), folder, problems);
        let tags = prepare::final_tags(
            &body,
            self.tags,
            &note.folders,
            &note.tags,
            &note.tag_levels,
        );
        let body = prepare::append_tags(&body, &tags);
        if let Some(id) = front_matter::get(&body, "id").filter(|id| id != keys.id) {
            problems.push(format!(
                "Its front matter has the id {id}; it gets {} instead, like every imported note.",
                keys.id
            ));
        }
        (prepare::with_front_matter(&body, keys), attachments)
    }

    /// A free path for a new note titled `title` in `folder`, not taken by
    /// a note planned before.
    fn reserve(&mut self, folder: &str, title: &str) -> Result<String, ImportError> {
        let reserved = &self.reserved;
        let path = self
            .vault
            .free_note_path(folder, title, |p| reserved.contains(p))?;
        self.reserved.insert(path.to_lowercase());
        Ok(path)
    }

    /// The report line for `note`, and what to write unless it is skipped.
    fn note(&mut self, note: &ImportedNote) -> Result<(PlanItem, Option<Prepared>), ImportError> {
        let body = prepare::clean(&note.body);
        let title = if note.title.trim().is_empty() {
            schnipsle_core::vault::title_of(&body, "note")
        } else {
            note.title.trim().to_owned()
        };
        let mut item = PlanItem {
            source_id: note.source_id.clone(),
            title: title.clone(),
            action: PlannedAction::Skip,
            reason: None,
            path: None,
            problems: Vec::new(),
            trashed: false,
        };
        if !self.seen.insert(note.source_id.clone()) {
            item.reason = Some(SkipReason::Duplicate);
            return Ok((item, None));
        }
        let problems = &mut item.problems;
        let created = time_or_now(note.created.as_deref(), "creation", &self.now, problems);
        let modified = time_or_now(
            note.modified.as_deref(),
            "modification",
            &self.now,
            problems,
        );
        problems.extend(prepare::code_like_tags_problem(&body));
        let source_modified = note
            .modified
            .as_deref()
            .filter(|m| parse_rfc3339(m).is_some())
            .map(str::to_owned);

        // An update (§12.3) or a new note: (where, id, created, hash now).
        let (folder, id, created, expected_hash) =
            if let Some(entry) = self.before.get(&note.source_id) {
                match update_target(self.vault, entry, source_modified.as_deref())? {
                    Ok(target) => {
                        item.action = PlannedAction::Update;
                        item.path = Some(target.path.clone());
                        if note.trashed {
                            item.problems.push(TRASHED_IN_SOURCE.to_owned());
                        }
                        let created = target.created.unwrap_or(created);
                        (target.path, entry.id.clone(), created, Some(target.hash))
                    }
                    Err((reason, path)) => {
                        item.reason = Some(reason);
                        item.path = path;
                        return Ok((item, None));
                    }
                }
            } else {
                let folder = prepare::placement(self.source, &note.folders);
                item.action = PlannedAction::Add;
                item.path = Some(self.reserve(&folder, &title)?);
                item.trashed = note.trashed;
                (folder, self.env.new_id()?, created, None)
            };

        // Links relative to the note's folder: for an update, its own.
        let link_folder = if expected_hash.is_some() {
            folder_of(&folder)
        } else {
            &folder
        };
        let keys = Keys {
            id: &id,
            created: &created,
            modified: &modified,
            pinned: note.pinned,
            source: self.source,
            source_id: &note.source_id,
        };
        let (text, attachments) =
            self.file_text(note, &body, link_folder, &keys, &mut item.problems);
        let entry = LogEntry {
            source_id: note.source_id.clone(),
            id,
            path: format!("notes/{}", item.path.as_deref().unwrap_or_default()),
            action: if expected_hash.is_some() {
                LogAction::Updated
            } else {
                LogAction::Added
            },
            source_modified,
            hash: schnipsle_core::vault::sha256_hex(text.as_bytes()),
            replaced: None,
            kept: false,
        };
        let ready = Prepared {
            item: 0,
            folder,
            title,
            text,
            attachments,
            entry,
            trash: item.trashed,
            expected_hash,
        };
        Ok((item, Some(ready)))
    }
}

/// A note the import wrote. Serialized with camelCase names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Written {
    /// Its path relative to `notes/`.
    pub path: String,
    /// Added or updated.
    pub action: LogAction,
}

/// What [`apply`] did. Serialized with camelCase names.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    /// The run's id, which names its log; `None` if nothing was written.
    pub run_id: Option<String>,
    /// The report, updated: final paths, and notes that could not be
    /// written after all (skipped with [`SkipReason::ChangedMeanwhile`] or
    /// [`SkipReason::Failed`]).
    pub plan: Plan,
    /// The notes written into `notes/`, for the index update; not those
    /// moved to the trash.
    pub written: Vec<Written>,
    /// The notes moved to the trash (§12.1 rule 6), by their names in it
    /// (format.md §8), for the index update.
    pub trashed: Vec<String>,
}

/// Writes what `plan` says (see the crate documentation). A note that fails
/// is reported in the outcome and the others are still written; a failure
/// to write the import log stops the import, so no note is left out of it.
///
/// # Errors
/// [`ImportError::Log`] if the import log cannot be written; the notes
/// written up to then are in the log.
pub fn apply(vault: &Vault, plan: Plan, env: &dyn Env) -> Result<Outcome, ImportError> {
    apply_with_progress(vault, plan, env, &mut |_, _| ())
}

/// [`apply`], calling `progress(done, total)` after each note it wrote or
/// skipped, for a progress bar.
///
/// # Errors
/// As [`apply`].
pub fn apply_with_progress(
    vault: &Vault,
    mut plan: Plan,
    env: &dyn Env,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<Outcome, ImportError> {
    if let Some(work) = plan.archive_work.take() {
        return crate::archive::apply(vault, plan, *work, env, progress);
    }
    let mut prepared = std::mem::take(&mut plan.prepared);
    if prepared.is_empty() {
        return Ok(Outcome {
            run_id: None,
            plan,
            written: Vec::new(),
            trashed: Vec::new(),
        });
    }
    let run_id = env.new_id()?;
    let mut log = ImportLog::new(
        &run_id,
        plan.source.id(),
        &plan.input,
        &rfc3339_utc(env.now_ms()),
    );
    log.set_tags(&plan.tags);
    vault.write_import_log(&mut log)?;
    let mut written = Vec::new();
    let mut trashed = Vec::new();
    let total = prepared.len();
    let mut done = 0;
    let mut position = 0; // of the next entry in the log
    for chunk in prepared.chunks_mut(LOG_BATCH) {
        let mut ready = Vec::with_capacity(chunk.len());
        for p in chunk.iter_mut() {
            match prepare_update(vault, p) {
                Ok(()) => {
                    log.push(&p.entry);
                    ready.push(true);
                }
                Err(reason) => {
                    plan.items[p.item].skip(reason);
                    ready.push(false);
                }
            }
        }
        vault.write_import_log(&mut log)?;
        for (p, ready) in chunk.iter().zip(ready) {
            let item = &mut plan.items[p.item];
            match ready.then(|| write_one(vault, p, env)) {
                None => {} // skipped before the log was written
                Some(Ok(entry)) => {
                    item.path = entry.path.strip_prefix("notes/").map(str::to_owned);
                    let path = item.path.clone().unwrap_or_default();
                    // Logged as added either way: undo finds it in the trash
                    // already, and a re-import counts it as deleted here.
                    match p.trash.then(|| to_trash(vault, &path, item)).flatten() {
                        Some(key) => trashed.push(key),
                        None => written.push(Written {
                            path,
                            action: entry.action,
                        }),
                    }
                    log.update(position, &entry);
                    position += 1;
                }
                Some(Err(reason)) => {
                    item.skip(reason);
                    log.remove(position);
                }
            }
            done += 1;
            progress(done, total);
        }
        vault.write_import_log(&mut log)?;
    }
    log.finish(&rfc3339_utc(env.now_ms()));
    vault.write_import_log(&mut log)?;
    Ok(Outcome {
        run_id: Some(run_id),
        plan,
        written,
        trashed,
    })
}

/// For an update, before its log entry is written: stores the note's current
/// version in the history and names it in the entry (`replaced`), so undo
/// can give it back however far the import gets. A note changed, moved or
/// deleted since the dry run is skipped.
fn prepare_update(vault: &Vault, p: &mut Prepared) -> Result<(), (SkipReason, Option<String>)> {
    let Some(expected) = &p.expected_hash else {
        return Ok(());
    };
    let current = match vault.read_note_text(&p.folder) {
        Ok(current) if &current.hash == expected => current,
        Ok(_) => return Err((SkipReason::ChangedMeanwhile, None)),
        Err(VaultError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err((SkipReason::ChangedMeanwhile, None));
        }
        Err(e) => return Err(failed(&e)),
    };
    let snapshot = vault
        .snapshot(&p.entry.id, current.text.as_bytes())
        .map_err(|e| failed(&e))?;
    let name = snapshot.rsplit('/').next().unwrap_or_default();
    p.entry.replaced = Some(name.trim_end_matches(".md.zst").to_owned());
    Ok(())
}

/// Moves the new note at `path` to the trash (§12.1 rule 6) and returns its
/// key there; `None`, with a problem for `item`, if it stays with the notes.
fn to_trash(vault: &Vault, path: &str, item: &mut PlanItem) -> Option<String> {
    match vault.trash_note(path) {
        Ok(t) => Some(t.key),
        Err(e) => {
            item.trashed = false;
            item.problems.push(format!(
                "It could not be moved to the trash ({e}), so it is with the other notes."
            ));
            None
        }
    }
}

/// Stores one attachment, and the text its source gave for it if the
/// attachment has no text of its own (ADR-0067 rule 9).
fn store_attachment(
    vault: &Vault,
    note_path: &str,
    attachment: &PreparedAttachment,
    env: &dyn Env,
) -> Result<(), (SkipReason, Option<String>)> {
    let read;
    let bytes = match &attachment.content {
        Content::Bytes(bytes) => bytes,
        Content::File(file, hash) => {
            read = fs::read(file).map_err(|e| failed(&e))?;
            if schnipsle_core::vault::sha256_hex(&read) != *hash {
                return Err(failed(&format!(
                    "The attachment {} changed after the dry run; nothing was written.",
                    attachment.name
                )));
            }
            &read
        }
    };
    vault
        .add_attachment(note_path, &attachment.name, bytes)
        .map_err(|e| failed(&e))?;
    let Some(text) = &attachment.text else {
        return Ok(());
    };
    let own = vault.read_attachment_text(&attachment.stored, |file| env.document_text(file));
    if matches!(own, Ok(TextRead::NoText | TextRead::Unreadable))
        && let Err(e) = vault.write_attachment_text(&attachment.stored, &[text])
    {
        eprintln!("no text written for {}: {e}", attachment.stored);
    }
    Ok(())
}

/// Writes one note with its attachments; returns its log entry as written.
/// An update's current version is in the history already
/// ([`prepare_update`]).
fn write_one(
    vault: &Vault,
    p: &Prepared,
    env: &dyn Env,
) -> Result<LogEntry, (SkipReason, Option<String>)> {
    let note_folder = match &p.expected_hash {
        Some(_) => folder_of(&p.folder),
        None => &p.folder,
    };
    let note_path = format!("{note_folder}/note.md");
    for attachment in &p.attachments {
        store_attachment(vault, note_path.trim_start_matches('/'), attachment, env)?;
    }
    let mut entry = p.entry.clone();
    if let Some(expected) = &p.expected_hash {
        match vault.replace_note_as_is(&p.folder, &p.text, expected) {
            Ok(_) => {}
            Err(VaultError::Conflict { .. }) => return Err((SkipReason::ChangedMeanwhile, None)),
            Err(e) => return Err(failed(&e)),
        }
        entry.path = format!("notes/{}", p.folder);
    } else {
        let note = vault
            .create_titled_as_is(&p.folder, &p.title, &p.text)
            .map_err(|e| failed(&e))?;
        entry.path = format!("notes/{}", note.path);
    }
    Ok(entry)
}
