// SPDX-License-Identifier: Apache-2.0
//! Writing what the dry run of an archive planned (format.md §13.3):
//! attachments and snapshots first, then the notes and the trash with the
//! import log ahead of them, then the smart folders.
//!
//! The log lists a batch of notes before they are written, so a note the
//! import wrote is always in it, also if the app is killed part way. An
//! update's current version goes into the history before that, so its entry
//! names the snapshot (`replaced`) and undo can give it back.

use std::io;

use schnipsle_core::attachments::CopiedAttachment;
use schnipsle_core::smart_folders::SmartFolder;
use schnipsle_core::stamp::rfc3339_utc;
use schnipsle_core::vault::sha256_hex;
use schnipsle_core::{ImportLog, LogEntry, Vault, VaultError, front_matter};

use super::matching::merge;
use super::reading::{HISTORY, NOTES, Opened};
use super::{ArchiveSummary, ArchiveWork, Kind, NoteWork, TrashWork};
use crate::note::{Notice, Source};
use crate::pipeline::{
    Env, ImportError, LOG_BATCH, Outcome, Plan, PlannedAction, SkipReason, Written,
};

/// Counts the steps of an import for the progress bar.
struct Steps<'a> {
    done: usize,
    total: usize,
    progress: &'a mut dyn FnMut(usize, usize),
}

impl Steps<'_> {
    fn step(&mut self) {
        self.done += 1;
        (self.progress)(self.done, self.total);
    }
}

/// Writes what `plan` says for an archive (see the module documentation).
/// A note that fails is reported and the others are still written; a
/// failure to write the import log stops the import, so no note is left out
/// of it.
///
/// # Errors
/// [`ImportError::Vault`] for a read-only vault, before anything is written;
/// [`ImportError::Source`] if the zip changed since the dry run;
/// [`ImportError::Log`] if the import log cannot be written.
pub(crate) fn apply(
    vault: &Vault,
    mut plan: Plan,
    work: ArchiveWork,
    env: &dyn Env,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<Outcome, ImportError> {
    if let Some(why) = vault.read_only() {
        return Err(VaultError::ReadOnly(why.to_owned()).into());
    }
    let mut opened = Opened::open(&work.location)?;
    let mut steps = Steps {
        done: 0,
        total: work.attachments.len() + work.snapshots.len() + work.notes.len() + work.trash.len(),
        progress,
    };
    let mut summary = plan.archive.take().unwrap_or_default();
    copy_files(
        vault,
        &mut opened,
        &work,
        &mut summary,
        &mut plan.notices,
        &mut steps,
    );
    let logged = if work.notes.is_empty() && work.trash.is_empty() {
        Logged::default()
    } else {
        let jobs = work
            .notes
            .into_iter()
            .map(Job::Note)
            .chain(work.trash.into_iter().map(Job::Trash))
            .collect();
        write_logged(vault, &mut plan, jobs, env, &mut steps)?
    };
    summary.smart_folders = add_smart_folders(vault, &work.smart_folders, &mut plan.notices);
    plan.archive = Some(summary);
    Ok(Outcome {
        run_id: logged.run_id,
        plan,
        written: logged.written,
        trashed: logged.trashed,
    })
}

/// What [`write_logged`] wrote.
#[derive(Default)]
struct Logged {
    /// The run's id, which names its log.
    run_id: Option<String>,
    /// The notes written into `notes/`.
    written: Vec<Written>,
    /// The keys of the notes put into the trash.
    trashed: Vec<String>,
}

/// Copies the attachments, their sidecars and the snapshots, counting in
/// `summary` what was copied (rules 6 and 7).
fn copy_files(
    vault: &Vault,
    opened: &mut Opened<'_>,
    work: &ArchiveWork,
    summary: &mut ArchiveSummary,
    notices: &mut Vec<Notice>,
    steps: &mut Steps<'_>,
) {
    summary.attachments = 0;
    for path in &work.attachments {
        match opened.with(path, |source| vault.copy_attachment(path, source)) {
            Ok(CopiedAttachment::Copied) => summary.attachments += 1,
            Ok(CopiedAttachment::Present) => {}
            Ok(CopiedAttachment::Mismatch) => summary.mismatched.push(path.clone()),
            Err(e) => notices.push(Notice::general(format!(
                "The attachment {path} could not be copied: {e}"
            ))),
        }
        steps.step();
    }
    for record in &work.records {
        let copied = opened
            .read(record)
            .and_then(|bytes| vault.copy_attachment_record(record, &bytes));
        if let Err(e) = copied {
            notices.push(Notice::general(format!(
                "The record {record} of an attachment could not be copied: {e}"
            )));
        }
    }
    summary.snapshots = 0;
    for (id, name) in &work.snapshots {
        let copied = opened
            .read(&format!("{HISTORY}{id}/{name}"))
            .and_then(|bytes| vault.add_snapshot(id, name, &bytes));
        match copied {
            Ok(Some(_)) => summary.snapshots += 1,
            Ok(None) => {}
            Err(e) => notices.push(Notice::general(format!(
                "The version {name} of the note {id} could not be copied: {e}"
            ))),
        }
        steps.step();
    }
}

/// Writes the notes and trashed notes of `jobs` with the import log ahead
/// of them (§12.2), as the pipeline does.
fn write_logged(
    vault: &Vault,
    plan: &mut Plan,
    mut jobs: Vec<Job>,
    env: &dyn Env,
    steps: &mut Steps<'_>,
) -> Result<Logged, ImportError> {
    let run_id = env.new_id()?;
    let mut log = ImportLog::new(
        &run_id,
        Source::SchnipsleArchive.id(),
        &plan.input,
        &rfc3339_utc(env.now_ms()),
    );
    vault.write_import_log(&mut log)?;
    let now = rfc3339_utc(env.now_ms());
    let mut written = Vec::new();
    let mut trashed = Vec::new();
    let mut position = 0; // of the next entry in the log
    for chunk in jobs.chunks_mut(LOG_BATCH) {
        let mut ready = Vec::with_capacity(chunk.len());
        for job in chunk.iter_mut() {
            // A note without `id` gets one now, after the run's (rule 4).
            if let Job::Note(note) = job
                && matches!(note.kind, Kind::AddWithoutId)
            {
                let id = env.new_id()?;
                note.text = with_new_id(&note.text, &id, &now);
                note.entry.id = id;
                note.entry.hash = sha256_hex(note.text.as_bytes());
            }
            match job.prepare(vault, env) {
                Ok(()) => {
                    log.push(job.entry());
                    ready.push(true);
                }
                Err((reason, problem)) => {
                    let item = &mut plan.items[job.item()];
                    item.action = PlannedAction::Skip;
                    item.reason = Some(reason);
                    item.problems.extend(problem);
                    ready.push(false);
                }
            }
        }
        vault.write_import_log(&mut log)?;
        for (job, ready) in chunk.iter().zip(ready) {
            if !ready {
                steps.step();
                continue;
            }
            let item = &mut plan.items[job.item()];
            match job.write(vault) {
                Ok(Wrote::Note(entry)) => {
                    let path = entry.path.strip_prefix(NOTES).unwrap_or(&entry.path);
                    item.path = Some(path.to_owned());
                    written.push(Written {
                        path: path.to_owned(),
                        action: entry.action,
                    });
                    log.update(position, &entry);
                    position += 1;
                }
                Ok(Wrote::Trash(key)) => {
                    trashed.push(key);
                    position += 1;
                }
                Err((reason, problem)) => {
                    item.action = PlannedAction::Skip;
                    item.reason = Some(reason);
                    item.problems.extend(problem);
                    log.remove(position);
                }
            }
            steps.step();
        }
        vault.write_import_log(&mut log)?;
    }
    log.finish(&rfc3339_utc(env.now_ms()));
    vault.write_import_log(&mut log)?;
    Ok(Logged {
        run_id: Some(run_id),
        written,
        trashed,
    })
}

/// `text` with a new `id`, and `created` and `modified` set to `now` where
/// missing, as the app first writes a note (§3, rule 4).
fn with_new_id(text: &str, id: &str, now: &str) -> String {
    let text = if front_matter::get(text, "id").is_some() {
        front_matter::set(text, "id", id)
    } else {
        text.to_owned()
    };
    front_matter::stamp(&text, id, now, now)
}

/// Adds the archive's `folders` the vault still lacks (rule 8); returns
/// their names.
fn add_smart_folders(
    vault: &Vault,
    folders: &[SmartFolder],
    notices: &mut Vec<Notice>,
) -> Vec<String> {
    if folders.is_empty() {
        return Vec::new();
    }
    vault
        .edit_smart_folders(|ours| merge(ours, folders))
        .unwrap_or_else(|e| {
            notices.push(Notice::general(format!(
                "The archive's smart folders could not be added: {e}"
            )));
            Vec::new()
        })
}

/// A note or a trashed note to write, in the order of the log.
#[derive(Debug, Clone)]
enum Job {
    Note(NoteWork),
    Trash(TrashWork),
}

/// A job's failure: skipped as failed, with the error.
fn failed(e: &dyn std::fmt::Display) -> (SkipReason, Option<String>) {
    (SkipReason::Failed, Some(e.to_string()))
}

/// What a [`Job`] wrote.
enum Wrote {
    /// A note, with its log entry as written.
    Note(LogEntry),
    /// A note into the trash, under this key.
    Trash(String),
}

impl Job {
    fn item(&self) -> usize {
        match self {
            Self::Note(n) => n.item,
            Self::Trash(t) => t.item,
        }
    }

    fn entry(&self) -> &LogEntry {
        match self {
            Self::Note(n) => &n.entry,
            Self::Trash(t) => &t.entry,
        }
    }

    /// Before the log lists an update: checks that the note is still the
    /// version planned and stores that version in the history (rule 2.4),
    /// so the entry can name it as `replaced`.
    fn prepare(
        &mut self,
        vault: &Vault,
        env: &dyn Env,
    ) -> Result<(), (SkipReason, Option<String>)> {
        let Self::Note(note) = self else {
            return Ok(());
        };
        let Kind::Update(expected) = &note.kind else {
            return Ok(());
        };
        let current = match vault.read_note_text(&note.path) {
            Ok(current) if &current.hash == expected => current,
            // Changed, deleted or moved since the dry run.
            Ok(_) => return Err((SkipReason::ChangedMeanwhile, None)),
            Err(VaultError::Io(e)) if e.kind() == io::ErrorKind::NotFound => {
                return Err((SkipReason::ChangedMeanwhile, None));
            }
            Err(e) => return Err(failed(&e)),
        };
        let snapshot = vault
            .snapshot_at(&note.entry.id, current.text.as_bytes(), env.now_ms())
            .map_err(|e| failed(&e))?;
        let name = snapshot.rsplit('/').next().unwrap_or_default();
        note.entry.replaced = Some(name.trim_end_matches(".md.zst").to_owned());
        Ok(())
    }

    /// Writes the note: an add or a copy at the first free name from its
    /// path, an update only over the version planned, which
    /// [`Job::prepare`] stored in the history.
    fn write(&self, vault: &Vault) -> Result<Wrote, (SkipReason, Option<String>)> {
        let note = match self {
            Self::Trash(t) => {
                return vault
                    .add_trashed(&t.id, &t.note, &t.record)
                    .map(|trashed| Wrote::Trash(trashed.key))
                    .map_err(|e| failed(&e));
            }
            Self::Note(note) => note,
        };
        let mut entry = note.entry.clone();
        match &note.kind {
            Kind::Add | Kind::AddWithoutId | Kind::Copy => {
                let created = vault
                    .create_note_beside(&note.path, &note.text)
                    .map_err(|e| failed(&e))?;
                entry.path = format!("{NOTES}{}", created.path);
            }
            Kind::Update(expected) => {
                match vault.replace_note_as_is(&note.path, &note.text, expected) {
                    Ok(_) => {}
                    Err(VaultError::Conflict { .. }) => {
                        return Err((SkipReason::ChangedMeanwhile, None));
                    }
                    Err(e) => return Err(failed(&e)),
                }
                entry.path = format!("{NOTES}{}", note.path);
            }
        }
        Ok(Wrote::Note(entry))
    }
}
