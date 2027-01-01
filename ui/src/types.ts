// SPDX-License-Identifier: Apache-2.0
// Data the app shell sends and receives (mirrors of schnipsle-core and
// src-tauri types, serialized with camelCase names).

/**
 * Where a vault is, as the Files app or Finder says it, or as a path from `~`
 * in the Mac's home folder (`"home"`) (schnipsle-core `place::Place`).
 */
export interface Place {
  root: "iCloudDrive" | "onDevice" | "home" | null;
  /** Folder names from the root down to the vault's folder. */
  folders: string[];
}
export interface VaultInfo {
  name: string;
  path: string;
  /** Shown instead of the long `path`; null where the path is shown (a Mac's other disks). */
  place: Place | null;
  /** Why the vault is read-only (format.md §2), if it is. */
  readOnly: string | null;
}
/** A picked folder that is not a vault yet (src-tauri `Opened::Setup`). */
export interface FolderSetup {
  name: string;
  path: string;
  /** Visible items at its top level that would move into notes/. */
  items: string[];
  notes: number;
  /** Items only in iCloud; their download was requested. */
  notDownloaded: string[];
}
/** Notes outside notes/, e.g. from an older build (schnipsle-core `StrayNotes`). */
export interface StrayNotes {
  items: string[];
  notes: number;
  notDownloaded: string[];
}
/** What moving them did (schnipsle-core `MovedNotes`). */
export interface MovedNotes {
  moved: string[];
  skipped: string[];
  /** Notes whose links were rewritten to keep working (ADR-0016). */
  relinked: string[];
}
/** Why the default vault is on this device only (src-tauri `LocalWhy`). */
export type LocalWhy = "iCloudOff" | "noICloudFolder" | "chosen" | "noICloud";
/** What the first start did (src-tauri `FirstStart`, ADR-0048, ADR-0050). */
export type FirstStart =
  | { kind: "notFirst" }
  | {
      kind: "opened";
      vault: VaultInfo;
      made: boolean;
      local: LocalWhy | null;
      /** The manual's book note in a vault made now, to open. */
      manual: string | null;
    }
  | { kind: "offline" };
/** What adding the manual did (src-tauri `manual::Added`, ADR-0048 rule 6). */
export interface ManualAdded {
  /** Paths of the notes added, relative to notes/. */
  added: string[];
  /** Manual notes that were there already, or in the trash. */
  kept: number;
  /** The book note, if the vault has one now. */
  book: string | null;
}
/**
 * What Help › Update the Manual does, or did (schnipsle-core
 * `manual_update::ManualUpdate`, ADR-0048 rule 8). Paths are relative to notes/.
 */
export interface ManualUpdate {
  /** Notes with an earlier version's text, replaced; the old text is in their history. */
  replaced: string[];
  /** Notes the user changed, which get the new text beside them as another version. */
  offered: string[];
  /** The copies with the new text, for `offered`. */
  copies: string[];
  /** Notes the user changed whose new text waits beside them already. */
  waiting: string[];
  /** Notes the user changed after they had this version's text: kept. */
  kept: string[];
  /** Missing notes, added. */
  added: string[];
  /** How many manual notes have this version's text already. */
  current: number;
  /** How many manual notes are in the trash and stay there. */
  inTrash: number;
  /** Notes not downloaded on this device yet. */
  notDownloaded: string[];
  /** Notes that changed while they were being updated. */
  changedMeanwhile: string[];
}
/** Result of picking or restoring a folder (src-tauri `Opened`). */
export type Opened = ({ kind: "vault" } & VaultInfo) | ({ kind: "setup" } & FolderSetup);
export interface NoteEntry {
  path: string;
  title: string;
  modifiedMs: number;
  /** Front matter `created`, else the file's time. */
  createdMs: number;
  available: boolean;
  /** Front matter `pinned: true` (format.md §4); listed first. */
  pinned: boolean;
  /** The first words after the title (ADR-0068 rule 3); may be empty. */
  excerpt: string;
}
/** A version a sync service kept because it conflicts (schnipsle-core `ConflictVersion`). */
export interface ConflictVersion {
  text: string;
  hash: string;
  modifiedMs: number;
  device: string | null;
  /** Set for another file with the same id, e.g. iCloud's copy `Name 2.md`. */
  copyPath: string | null;
}
export interface NoteContent {
  path: string;
  title: string;
  text: string;
  hash: string;
  conflicts: ConflictVersion[];
  conflictsError: string | null;
}
export interface Tag {
  name: string;
  key: string;
}

/** Words in the note or the selected text, and the minutes to read them. */
export interface WordCount {
  words: number;
  minutes: number;
}

/** A tag suggested while one is typed. */
export interface TagSuggestion {
  /** As shown, without `#`. */
  name: string;
  /** Notes with it. */
  count: number;
}
/** Payload of the `vault-changed` event (schnipsle-core `VaultChanges`). */
export interface VaultChanges {
  paths: string[];
  rescan: boolean;
  /** The smart folders may have changed (`.notesapp/smart-folders.yaml`). */
  smartFolders: boolean;
  /** Attachments whose text file (ADR-0063) may have changed, below the vault root. */
  texts: string[];
}
/** What a save wrote: the text on disk, with the front matter the core maintains. */
export interface SavedNote {
  text: string;
  hash: string;
}
/** A note in the trash (schnipsle-core `TrashedNote`). */
export interface TrashedNote {
  key: string;
  title: string;
  originalPath: string;
  deleted: string;
}
/** A stored attachment (schnipsle-core `AddedAttachment`). */
export interface AddedAttachment {
  path: string;
  link: string;
  markdown: string;
  /** Whether the vault had this content already. */
  known: boolean;
}
/** A version in a note's history (schnipsle-core `Version`). */
export interface Version {
  name: string;
  takenMs: number | null;
}
/** Two versions of a note compared (schnipsle-core `Comparison`, ADR-0038). */
export interface Comparison {
  /** Front matter keys whose value differs. */
  frontMatter: KeyChange[];
  /** Lines of the body only the newer version has. */
  added: number;
  /** Lines of the body only the older version has. */
  removed: number;
  rows: DiffRow[];
}
export interface KeyChange {
  key: string;
  /** `null` if only the newer version has the key. */
  before: string | null;
  /** `null` if the newer version no longer has it. */
  after: string | null;
}
/** A piece of a changed line; `changed` marks words the other version lacks. */
export interface DiffPart {
  text: string;
  changed: boolean;
}
/** A row of the compared body; line numbers count from the top of the file. */
export type DiffRow =
  | { kind: "same"; before: number; after: number; text: string }
  | { kind: "removed"; before: number; parts: DiffPart[] }
  | { kind: "added"; after: number; parts: DiffPart[] }
  | { kind: "folded"; before: number; after: number; lines: string[] };
/** What "Use other version" left (schnipsle-core `OtherUsed`, ADR-0042). */
export interface OtherUsed {
  /** The note as it is on disk; `null` if it was deleted elsewhere. */
  note: NoteContent | null;
  /** Where the editor's text went if the note was deleted elsewhere. */
  trashed: TrashedNote | null;
}
export interface NewNote {
  path: string;
  saved: SavedNote;
}
export type SortOrder = "modified" | "modified-asc" | "created" | "created-asc" | "title";
export interface CommandError {
  kind: string;
  /** In the user's language once `asError` has read it (ADR-0041 rule 5). */
  message: string;
  currentHash: string | null;
  /** The path or name the error is about, for the catalog's wording. */
  value?: string | null;
}

/** A piece of a search snippet (schnipsle-core `SnippetPart`). */
export interface SnippetPart {
  text: string;
  hit: boolean;
}

/** A search result (schnipsle-core `SearchHit`). */
export interface SearchHit {
  path: string;
  title: string;
  modifiedMs: number;
  createdMs: number;
  snippet: SnippetPart[];
  /**
   * Set if the snippet comes from the text of a document the note links to
   * (ADR-0063): the text of that link, or "" if it has none.
   */
  snippetFrom: string | null;
  /** The page of that document the snippet comes from, if it has several. */
  snippetPage: number | null;
  /** How many pages of that document have a hit, if more than one. */
  snippetPagesFound: number | null;
  /** In the trash: `path` is below the vault root and the note must be restored first. */
  inTrash: boolean;
  pinned: boolean;
  /** The note's first words, shown if there is no snippet. */
  excerpt: string;
}

/** Where an import reads from (schnipsle-import `Source`). */
export type ImportSource =
  "apple-notes" | "simplenote" | "html" | "markdown" | "yojimbo" | "schnipsle-archive";

/** The choices of a Yojimbo import (ADR-0067 rules 5 and 8). */
export interface YojimboOptions {
  kinds: {
    pdfs: boolean;
    images: boolean;
    notes: boolean;
    webArchives: boolean;
    bookmarks: boolean;
  };
  /** The tag that tags made only of digits go below, without `#`; empty leaves them out. */
  numberPrefix: string;
}
/**
 * What an import does with a note (schnipsle-import `PlannedAction`); `copy`
 * is an archive's note written beside the note here (format.md §13.3 rule 2.6).
 */
export type PlannedAction = "add" | "update" | "copy" | "skip";
/** Why a note is not imported (schnipsle-import `SkipReason`, format.md §12.3). */
export type SkipReason =
  | "duplicate"
  | "changedHere"
  | "notNewer"
  | "noModifiedTime"
  | "missing"
  | "inTrash"
  | "changedMeanwhile"
  | "failed"
  // An archive's note (format.md §13.3): here already, older than here, or
  // without id and imported before.
  | "same"
  | "newerHere"
  | "importedBefore";
/** One note in an import report (schnipsle-import `PlanItem`). */
export interface PlanItem {
  sourceId: string;
  title: string;
  action: PlannedAction;
  reason: SkipReason | null;
  /** Relative to notes/: where it goes, or the note it updates or that blocks it. */
  path: string | null;
  problems: string[];
  /** A new note that goes to the trash, as it is in the source's trash; absent otherwise. */
  trashed?: boolean;
}
/** A report line about the import as a whole or a note (schnipsle-import `Notice`). */
export interface ImportNotice {
  sourceId: string | null;
  title: string | null;
  message: string;
}
/** The dry run (schnipsle-import `Plan`). */
export interface ImportPlan {
  source: ImportSource;
  input: string;
  items: PlanItem[];
  notices: ImportNotice[];
  /** Tags added to every note, without `#` (format.md §12.1 rule 5); left out when none. */
  tags?: string[];
  /** For a Schnipsle archive: what it adds besides notes, and what it leaves out. */
  archive?: ArchiveImportSummary;
}
/** What an archive adds besides notes (schnipsle-import `ArchiveSummary`, format.md §13.3). */
export interface ArchiveImportSummary {
  /** The vault the notes come from. */
  vaultName: string | null;
  /** When the archive was written, RFC 3339. */
  created: string;
  chosen: ArchiveChosen | null;
  name: string | null;
  /** History snapshots to copy; after the import, those copied. */
  snapshots: number;
  /** Attachments to copy; after the import, those copied. */
  attachments: number;
  /** Smart folders added, by the names they get. */
  smartFolders: string[];
  /** Notes in the archive's trash this vault knows: they stay as they are. */
  trashKnown: number;
  /** Files not imported: outside notes/, attachments/ and .notesapp/ (a folder ends in `/`). */
  leftOut: string[];
  /** Attachments whose content does not match their name: not copied. */
  mismatched: string[];
}
/** What `plan_import` returns. */
export interface ImportPreview {
  plan: ImportPlan;
  path: string;
  /** Apple Notes: whether the export has `apple-notes-metadata.json`; false for other sources. */
  hasMetadata: boolean;
}
/** One import run, from its log (schnipsle-import `ImportRun`, format.md §12.2). */
export interface ImportRun {
  id: string;
  /** As in format.md §12.1; empty for a log that cannot be read. */
  source: ImportSource | "";
  input: string | null;
  /** Tags the run added to every note, without `#`. */
  tags: string[];
  started: string;
  undone: string | null;
  added: number;
  updated: number;
  /** Why it cannot be undone: a damaged log or one of a newer format. */
  problem: string | null;
}
/** What undoing an import does with a note (schnipsle-import `UndoAction`, format.md §12.4). */
export type UndoAction = "trash" | "restore" | "keep" | "missing" | "inTrash";
/** One note in an undo (schnipsle-import `UndoItem`). */
export interface UndoItem {
  title: string;
  /** Relative to notes/; null if the note is gone. */
  path: string | null;
  action: UndoAction;
  problem: string | null;
  trashKey: string | null;
}
/** An undo planned or done (schnipsle-import `Undo`). */
export interface ImportUndo {
  run: ImportRun;
  items: UndoItem[];
}
/** What `apply_import` returns (schnipsle-import `Outcome`). */
export interface ImportOutcome {
  runId: string | null;
  plan: ImportPlan;
  written: { path: string; action: "added" | "updated" }[];
  /** Names in the trash of the notes moved there. */
  trashed: string[];
}

/** A format `export_formats` offers (schnipsle-export `Format`). */
export type ExportFormat = "html" | "pdf" | "odt" | "docx" | "epub";
/** What `export_choices` returns. */
export interface ExportChoices {
  formats: ExportFormat[];
  /** The version of the Pandoc in use, if any. */
  pandoc: string | null;
  /** Why the Pandoc chosen in Settings does not run (ADR-0039). */
  pandocProblem: string | null;
  /** An export can be shared afterwards (`share_export`): macOS and iOS. */
  share: boolean;
}
/** What a Schnipsle archive holds (schnipsle-core `Chosen`, ADR-0061). */
export type ArchiveChosen = "vault" | "notes" | "tag" | "smart-folder" | "search";
/** What `export_archive` takes (schnipsle-export `ArchiveInput`). */
export interface ArchiveInput {
  chosen: ArchiveChosen;
  name: string | null;
  notes: string[];
  history: boolean;
  trash: boolean;
}
/** What `export_archive` returns (schnipsle-export `ArchiveReport`). */
export interface ArchiveReport {
  notes: number;
  files: number;
  bytes: number;
  /** Links to notes and files the archive does not hold. */
  problems: ExportProblem[];
  /** Files of the vault it cannot hold, below the vault. */
  leftOut: string[];
}
/** The `archive-progress` events of `export_archive`. */
export type ArchiveProgress =
  { kind: "downloading"; left: number } | { kind: "writing"; done: number; total: number };
/** Where the notes go (schnipsle-export `Layout`). */
export type ExportLayout = "singleFile" | "folder" | "filePerNote" | "zip";
/** The paper of a format with pages (schnipsle-export `Paper`). */
export type ExportPaper = "a4" | "letter";
/** What happened to a link, picture or note (schnipsle-export `ProblemKind`). */
export type ExportProblemKind =
  | "noteNotRead"
  | "pictureMissing"
  | "webPictureAsLink"
  | "pictureNotConverted"
  | "attachmentNotIncluded"
  | "pdfFirstPageOnly"
  | "pdfNotDownloaded"
  | "pdfNeedsPassword"
  | "pdfProtected"
  | "pdfDamaged"
  | "pdfTooLarge"
  | "noteNotExported"
  | "noteInOtherFile"
  | "scoreNotEngraved"
  | "bookNoteInTrash"
  | "bookNoteNotThere"
  | "bookTitleNotUnique";
/** The notes of a book note, in the order of its links (schnipsle-core `Book`, ADR-0049). */
export interface Book {
  notes: string[];
  leftOut: { target: string; reason: "inTrash" | "notThere" | "sameTitle" }[];
}
/** One thing an export could not carry over (schnipsle-export `Problem`). */
export interface ExportProblem {
  path: string;
  title: string;
  kind: ExportProblemKind;
  target: string;
}
/** What `export_notes` returns (schnipsle-export `Report`). */
export interface ExportReport {
  files: string[];
  /** Those of `files` that got a number, as their name was already taken. */
  numbered: string[];
  /** What went wrong in documents that were still written. */
  warnings: ExportWarning[];
  problems: ExportProblem[];
}

/** A warning about a document of an export (schnipsle-export `Warning`), by kind. */
export type ExportWarning =
  | { kind: "linksMissed"; title: string; count: number }
  | { kind: "linksFailed"; title: string; error: string }
  | { kind: "pageNumbersFailed"; title: string; error: string }
  | { kind: "attachedPagesAtEnd"; title: string; count: number }
  | { kind: "attachedPagesFailed"; title: string; error: string }
  | { kind: "svgOnly"; title: string; description: string | null }
  | { kind: "converter"; title: string; message: string };

/** The names of the notes in a song (schnipsle-core `chordpro::chord::Notation`). */
export type Notation = "english" | "german";
/** A piece of a lyrics line: its chord, as shown, goes over the start of its text. */
export interface SongSegment {
  chord: string | null;
  text: string;
}
/** A line of a song sheet (schnipsle-core `chordpro::sheet::SheetLine`). */
export type SongLine =
  | { type: "lyrics"; segments: SongSegment[] }
  | { type: "chords"; chords: string[] }
  | { type: "comment"; text: string; italic: boolean }
  | { type: "tab"; text: string }
  | { type: "unknown"; text: string }
  | { type: "empty" };
/** A verse, chorus, bridge or tab, or lines outside any of them. */
export interface SongSection {
  kind: "plain" | "verse" | "chorus" | "bridge" | "tab";
  label: string | null;
  /** A chorus sung again by `{chorus}`. */
  repeat: boolean;
  lines: SongLine[];
}
/** What `render_song` returns (schnipsle-core `chordpro::sheet::Sheet`). */
export interface SongSheet {
  /** Title, subtitle, artist, composer, lyricist, key, capo, tempo and time. */
  meta: { name: string; value: string }[];
  sections: SongSection[];
  /** The names the chords are written in. */
  notation: Notation;
  /** The names they are shown in. */
  shown: Notation;
  /** Semitones of the info string and the viewer. */
  transpose: number;
  lyricsOnly: boolean;
  nosource: boolean;
}

/** A setting of the vault, as `read_settings` returns it (ADR-0039). */
export interface Setting<T> {
  /** The value in effect. */
  value: T;
  /** What applies when the file does not set it. */
  default: T;
  /** The value as `settings.yaml` has it; `null` if it does not set it. */
  written: string | null;
  /** Why `value` is not what the file says, if it is not. */
  deviation: "invalid" | "extended" | null;
}
export type ChordNotation = "english" | "german";
/** The settings of the open vault (schnipsle-core `VaultSettings`). */
export interface VaultSettings {
  historyKeepAllDays: Setting<number>;
  historyKeepDailyDays: Setting<number>;
  chordNotation: Setting<ChordNotation>;
  /** The tag captured notes get, without `#`; empty for none (ADR-0064). */
  captureTag: Setting<string>;
}
/** A change of one setting of the vault; `null` removes it from the file. */
export type SettingChange =
  | { key: "historyKeepAllDays"; value: number | null }
  | { key: "historyKeepDailyDays"; value: number | null }
  | { key: "chordNotation"; value: ChordNotation | null }
  | { key: "captureTag"; value: string | null };
/** What thinning the history would remove (`history_to_thin`). */
export interface Thinning {
  versions: number;
  notes: number;
}
/** The settings of this device (`read_device_settings`); none on a phone. */
export interface DeviceSettings {
  /** The Pandoc program picked; `null` to find it. */
  pandocChosen: string | null;
  /** The Pandoc in use, if one runs. */
  pandoc: { path: string; version: string } | null;
  /** Why the picked Pandoc does not run. */
  pandocProblem: string | null;
  checkForUpdates: boolean;
  /** The shortcut that opens the quick entry panel, as shown (`⌃⌥N`); `null` for none. */
  quickEntryShortcut: string | null;
  /** Why that shortcut does not open the panel, if it does not. */
  quickEntryProblem: string | null;
}
/** What the quick entry panel holds (schnipsle-core `Draft`, ADR-0064 rule 6). */
export interface QuickEntryDraft {
  title: string;
  text: string;
  /** The tags field as typed, e.g. `#inbox #funk`. */
  tags: string;
  /** Paths of the copies of the files dropped on the panel. */
  files: string[];
  /** The web address a link brought; empty if none. */
  url: string;
}
/** What a `schnipsle://new` link brings (schnipsle-core `NewLink`, ADR-0064 rule 8). */
export interface NewLink {
  title: string;
  text: string;
  url: string;
  /** The tags for the tags field, each with its `#`, e.g. `#radio #funk`. */
  tags: string;
}
/** What the quick entry panel shows when it opens (src-tauri `PanelState`). */
export interface QuickEntryState {
  /** What the panel held when it was last closed, if anything. */
  draft: QuickEntryDraft | null;
  /** The tags field of a new entry: the vault's inbox tag with its `#`, or empty. */
  newTags: string;
  /** The open vault's name; `null` if none is open. */
  vault: string | null;
  /** Why the open vault is read-only, if it is. */
  readOnly: string | null;
  /** What a link brought; fills in an empty panel. It comes again until `quick_entry_link_done`. */
  link: NewLink | null;
  /** The link's number, for `quick_entry_link_done`. */
  linkNumber: number | null;
}
/** A note a tag rename changes (schnipsle-core `PlannedNote`). */
export interface PlannedNote {
  path: string;
  title: string;
  hash: string;
  occurrences: number;
}
/** A smart folder a tag rename changes (schnipsle-core `PlannedFolder`). */
export interface PlannedFolder {
  id: string;
  name: string;
  query: string;
  renamed: string;
}
/** A note a tag rename leaves as it is, and why (schnipsle-core `SkippedNote`). */
export interface SkippedNote {
  path: string;
  title: string;
  reason: string;
}
/** What a tag rename would change (`plan_tag_rename`, ADR-0040). */
export interface RetagPlan {
  old: string;
  new: string;
  merge: boolean;
  notes: PlannedNote[];
  folders: PlannedFolder[];
  /** The tag captured notes get, if it changes (ADR-0064). */
  captureTag: { old: string; renamed: string } | null;
  skipped: SkippedNote[];
}
/** A smart folder whose search names a tag (schnipsle-core `FolderSearch`). */
export interface FolderSearch {
  id: string;
  name: string;
  query: string;
}
/** What removing a tag from all notes would change (`plan_tag_removal`, ADR-0065 rule 7). */
export interface RemovalPlan {
  tag: string;
  /** The notes that change; `occurrences` counts the tags removed in each. */
  notes: PlannedNote[];
  /** How many tags go in all, and how many of them leave their word in the text. */
  tags: number;
  words: number;
  /** Its subtags, which stay. */
  subtags: string[];
  /** Smart folders that search for it, which stay as they are. */
  folders: FolderSearch[];
  /** `true` if captured notes get it, which they still will. */
  captureTag: boolean;
  skipped: SkippedNote[];
}
/** A part of the open note's text that removing a tag deletes (`tag_removal_edits`). */
export interface Deletion {
  from: number;
  to: number;
}
/** What a tag rename or removal, or its undo, did (`rename_tag`, `remove_tag`, `undo_tag_change`). */
export interface RetagOutcome {
  changed: string[];
  skipped: SkippedNote[];
  folders: number;
  foldersError: string | null;
  /** The tag captured notes get now, if it changed. */
  captureTag: string | null;
  captureTagError: string | null;
}
/** What a measurement was about (src-tauri `measuring::Detail`); absent fields do not apply. */
export interface MeasureDetail {
  notes?: number;
  folders?: number;
  query?: string;
  kilobytes?: number;
  read?: number;
  removed?: number;
  format?: string;
}
/** One measurement (ADR-0045). */
export interface Measurement {
  ms: number;
  detail: MeasureDetail;
  atMs: number;
}
/** The measurements of one kind, the last ones newest first. */
export interface MeasureSeries {
  kind: string;
  count: number;
  recent: Measurement[];
  slowest: Measurement | null;
}
/** What Settings › Diagnostics shows (src-tauri `measuring::Diagnostics`). */
export interface Diagnostics {
  version: string;
  device: string | null;
  system: string;
  memory: { now: number; peak: number | null } | null;
  memoryProblem: string | null;
  series: MeasureSeries[];
}

/** A note made by quick capture (`capturing::CapturedNote`, ADR-0064). */
export interface CapturedNote {
  /** Path relative to `notes/`. */
  path: string;
  title: string;
  saved: SavedNote;
  /** Its attachments the vault had already, below the vault root. */
  knownAttachments: string[];
  /** The titles of other notes that link to those attachments. */
  alsoIn: string[];
}
/** A file that did not become a note. */
export interface CaptureFailure {
  name: string;
  message: string;
}
/** What a capture made (`capturing::CaptureReport`). */
export interface CaptureReport {
  notes: CapturedNote[];
  /** Names of folders, which are not taken. */
  folders: string[];
  failed: CaptureFailure[];
  /** Set if nothing was written: this many files wait for the user's OK. */
  toConfirm: number | null;
}
