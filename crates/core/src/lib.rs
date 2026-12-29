// SPDX-License-Identifier: Apache-2.0
//! Schnipsle core: everything that touches notes, independent of any UI.
//!
//! The vault format is specified in `docs/format.md`; architecture decisions are in `docs/adr/`.
//! This crate must build and test on every platform without a `WebView`.

pub mod abc;
pub mod archive;
pub mod arrange;
pub mod attachments;
pub mod book;
pub mod capture;
pub mod chordpro;
pub mod collect;
pub mod conflicts;
pub mod coordination;
pub mod dates;
pub mod default_vault;
pub mod diff;
pub mod document_text;
pub mod documents;
pub mod excerpt;
mod flat_yaml;
pub mod front_matter;
pub mod history;
pub mod import_log;
pub mod index;
pub mod index_sync;
pub mod layout;
pub mod leftovers;
pub mod links;
pub mod listing;
pub mod manual;
pub mod manual_update;
pub mod names;
pub mod place;
pub mod query;
pub mod retag;
pub mod search;
pub mod settings;
pub mod settle;
pub mod shared;
pub mod smart_folders;
pub mod stamp;
pub mod strays;
pub mod tag_folders;
pub mod tag_suggestions;
pub mod tags;
pub mod trash;
pub mod vault;
pub mod watch;
pub mod word_count;

pub use archive::{Chosen, Manifest, ManifestError};
pub use attachments::{AddedAttachment, LinkTarget};
pub use conflicts::{
    ConflictVersion, KnownNote, KnownNotes, NoIdLookup, NoSyncConflicts, NotesById, RawVersion,
    SyncConflicts,
};
pub use coordination::{Coordinator, Uncoordinated};
pub use diff::{Comparison, KeyChange, Part, Row};
pub use history::{Retention, Thinning, Version};
pub use import_log::{ImportLog, ImportLogError, LogAction, LogEntry};
pub use index::{Index, IndexError};
pub use index_sync::IndexSync;
pub use layout::{Folder, VaultIdentity, inspect};
pub use leftovers::Leftovers;
pub use listing::{EntryKind, FileStat, FolderEntry, FolderLister, PlainLister};
pub use names::{NewNote, slug};
pub use retag::{
    FolderSearch, InvalidRename, PlannedFolder, PlannedNote, Removal, RemovalPlan,
    RenamedCaptureTag, RetagOutcome, RetagPlan, RetagUndo, SkippedNote, TagRemoval, TagRename,
};
pub use search::{SearchHit, SnippetPart};
pub use settings::{
    Change, Deviation, DeviceSettings, Setting, UPDATE_CHECK_EVERY_MS, VaultSettings,
};
pub use settle::OtherUsed;
pub use smart_folders::{FolderSort, SmartFolder, SmartFolderError, SmartFolders};
pub use strays::{MovedNotes, StrayNotes};
pub use tag_folders::{FolderKind, TagFolder};
pub use tag_suggestions::TagSuggestion;
pub use tags::{Tag, extract_tags};
pub use trash::TrashedNote;
pub use vault::{NoteContent, NoteEntry, PathKind, SavedNote, SortOrder, Vault, VaultError};
pub use watch::{Hint, VaultChanges};
pub use word_count::{WordCount, count_words};
