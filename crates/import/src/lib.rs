// SPDX-License-Identifier: Apache-2.0
//! Importer adapters and the shared import pipeline (ADR-0012, ADR-0019,
//! format.md §12).
//!
//! An adapter reads a source (an export folder or file) into a [`Batch`] of
//! [`ImportedNote`]s: Markdown text, the source's folders, dates, tags and
//! attachments. The pipeline does the rest, the same for every source:
//!
//! 1. [`plan`] is the dry run. It turns each note into the file it will
//!    become (front matter, attachment links, a final tag line, §12.1), picks
//!    its place, and checks the import logs: a note imported before is
//!    updated only if it is unchanged here and newer in the source (§12.3).
//!    Nothing is written; the [`Plan`] is the report to show.
//! 2. [`apply`] writes what the plan says: attachments, then each note,
//!    atomically and coordinated, with the import log (§12.2) ahead of the
//!    notes it lists. An update's current version goes into the history
//!    before its log entry, which names it, so undo can give it back
//!    however far the import got.
//!
//! The caller updates the search index for the paths in the [`Outcome`] in
//! one go.
//!
//! Adapters: [`apple_notes`], [`simplenote`], [`html`], [`markdown`],
//! [`yojimbo`]. A
//! Schnipsle archive has its own dry run, [`archive::plan`], whose plan
//! [`apply`] writes like any other (ADR-0061, format.md §13.3).

pub mod apple_notes;
pub mod archive;
mod files;
pub mod html;
pub mod markdown;
mod note;
mod pipeline;
mod prepare;
pub mod simplenote;
mod undo;
pub mod yojimbo;

pub use archive::ArchiveSummary;
pub use note::{AttachmentData, Batch, ImportedAttachment, ImportedNote, Notice, Source};
pub use pipeline::{
    Env, ImportError, Outcome, Plan, PlanItem, PlannedAction, SkipReason, SystemEnv, Written,
    apply, apply_with_progress, check_input, plan, plan_tagged,
};
pub use prepare::{folder_tag, tag_from};
pub use schnipsle_core::tags::typed_tags;
pub use undo::{ImportRun, Undo, UndoAction, UndoItem, plan_undo, runs, undo};
