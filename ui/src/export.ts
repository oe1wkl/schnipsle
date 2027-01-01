// SPDX-License-Identifier: Apache-2.0
// Export (ADR-0010, ADR-0021): File › Export… on the desktop, the Export buttons
// on iOS, asks for the open note or the notes in the list, the format (Word and
// EPUB if Pandoc is there), one document or one file per note in a folder or a
// zip archive, the page size and whether to keep the line of tags. On the desktop
// Export… asks with a save dialog or folder picker where it goes, and the result
// can be shown in Finder; on macOS Share… beside it exports into a folder of the
// app's own and opens the share menu (Mail, Messages, AirDrop, other apps) at
// once. On iOS every export goes into a folder of the app's own and is shared
// from the report, to Files, Mail, AirDrop or a printer. The report says what is different in the export, each note
// openable from it, and can share it again. A note that links to other notes can
// be exported as a book (ADR-0049): its title page, the contents, then those notes.
// Print (ADR-0059) is the same dialog in a print mode: File › Print… on the Mac,
// Print… beside Export on iOS. It makes one PDF as a shared export does and hands
// it to the system's print panel; format and files are not asked.
// A Schnipsle archive (ADR-0061) is a format of its own: the notes' files as they
// are, with their attachments and, as chosen, their history, in a zip; for the
// whole vault, a backup of every file. It is named after what was chosen and the day.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { asError, el } from "./dom";
import { t } from "./strings";
import { engraveForExport, type ExportScore } from "./score";
import type {
  ArchiveChosen,
  ArchiveInput,
  ArchiveProgress,
  ArchiveReport,
  Book,
  ExportChoices,
  ExportFormat,
  ExportLayout,
  ExportPaper,
  ExportProblem,
  ExportProblemKind,
  ExportWarning,
  ExportReport,
} from "./types";

const FORMAT_LABELS: Record<ExportFormat, string> = t.export.formats;

/** Only a folder export to HTML copies attachments (ADR-0021 rule 6). */
const COPIES_ATTACHMENTS: ExportFormat = "html";

/** The Schnipsle archive among the formats of the dialog (ADR-0061). */
const ARCHIVE = "archive";

/** A format of the dialog: one the exporters write, or the archive. */
type Choice = ExportFormat | typeof ARCHIVE;

/** Formats that can hold all pages of the PDFs a note shows (ADR-0071). */
const WITH_ATTACHED: readonly Choice[] = ["pdf", "epub"];

/** Formats whose documents have pages of a chosen size. */
const WITH_PAGES: readonly Choice[] = ["pdf", "odt", "docx"];

const PROBLEM_LABELS: Record<ExportProblemKind, (target: string) => string> = t.export.problem;

/** An archive keeps every link as written; these say what it does not hold. */
const ARCHIVE_PROBLEM_LABELS: Partial<Record<ExportProblemKind, (target: string) => string>> =
  t.export.archiveProblem;

const SETTINGS_KEY = "schnipsle.export";

/** How many numbered file names the result spells out. */
const NUMBERED_SHOWN = 5;

const dialog = el("export-dialog") as HTMLDialogElement;
const heading = el("export-title");
const choose = el("export-choose");
const whatNote = el("export-what-note") as HTMLInputElement;
const whatList = el("export-what-list") as HTMLInputElement;
const noteLabel = el("export-note-label");
const listLabel = el("export-list-label");
const whatVault = el("export-what-vault") as HTMLInputElement;
const vaultRow = el("export-vault-row");
const vaultLabel = el("export-vault-label");
const archiveBox = el("export-archive");
const historyBox = el("export-history") as HTMLInputElement;
const trashRow = el("export-trash-row");
const trashBox = el("export-trash") as HTMLInputElement;
const keepTagsRow = el("export-keep-tags-row");
const abcSourceRow = el("export-abc-source-row");
const whatBook = el("export-what-book") as HTMLInputElement;
const bookRow = el("export-book-row");
const bookLabel = el("export-book-label");
const formatRow = el("export-format-row");
const formatSelect = el("export-format") as HTMLSelectElement;
const layoutOne = el("export-layout-one") as HTMLInputElement;
const layoutMany = el("export-layout-many") as HTMLInputElement;
const oneLabel = el("export-one-label");
const manyLabel = el("export-many-label");
const layoutZip = el("export-layout-zip") as HTMLInputElement;
const zipLabel = el("export-zip-label");
const filesBox = el("export-files");
const noPandoc = el("export-no-pandoc");
const paperRow = el("export-paper-row");
const paperSelect = el("export-paper") as HTMLSelectElement;
const keepTags = el("export-keep-tags") as HTMLInputElement;
const abcSource = el("export-abc-source") as HTMLInputElement;
const contentsRow = el("export-contents-row");
const contentsBox = el("export-contents") as HTMLInputElement;
const contentsLabel = el("export-contents-label");
const pageNumbersRow = el("export-page-numbers-row");
const pageNumbersBox = el("export-page-numbers") as HTMLInputElement;
const attachedRow = el("export-attached-row");
const attachedBox = el("export-attached") as HTMLInputElement;
const unsavedText = el("export-unsaved");
const progressBox = el("export-progress");
const progressBar = progressBox.querySelector("progress") as HTMLProgressElement;
const progressText = el("export-progress-text");
const report = el("export-report");
const summary = el("export-summary");
const numberedText = el("export-numbered");
const warningsList = el("export-warnings");
const problemsTable = el("export-problems-table");
const problems = el("export-problems");
const errorText = el("export-error");
const revealButton = el("export-reveal") as HTMLButtonElement;
const shareButton = el("export-share") as HTMLButtonElement;
const printButton = el("export-print") as HTMLButtonElement;
const cancelButton = el("export-cancel") as HTMLButtonElement;
const startButton = el("export-start") as HTMLButtonElement;

/** What can be exported at the moment. */
export interface ExportSelection {
  /** The open note. `unsaved`: it has changes that could not be saved. */
  note: { path: string; title: string; unsaved: boolean } | null;
  /** The notes in the list, in its order; `null` while it shows the trash. */
  list: {
    /** What the list shows. */
    kind: "all" | "tag" | "untagged" | "smart" | "search";
    notes: string[];
    /** Search hits in the trash, which are left out. */
    inTrash: number;
    /** The title of one document made of them. */
    name: string | null;
    /** What the list shows, in words; empty for all notes. */
    label: string;
  } | null;
}

export interface ExportHooks {
  vaultOpen(): boolean;
  /** The open vault's name, for a whole-vault archive. */
  vaultName(): string;
  /** Saves the open note and says what can be exported. */
  selection(): Promise<ExportSelection>;
  /** Opens a note by its path below notes/. */
  openNote(path: string, title: string): void;
}

/** The choices kept for the next export. */
interface Settings {
  format?: Choice;
  layout?: ExportLayout;
  paper?: ExportPaper;
  keepTagLine?: boolean;
  abcSource?: boolean;
  contents?: boolean;
  pageNumbers?: boolean;
  attachedPages?: boolean;
}

function loadSettings(): Settings {
  try {
    return JSON.parse(localStorage.getItem(SETTINGS_KEY) ?? "{}") as Settings;
  } catch {
    return {};
  }
}

/** Says which files got a number, so nothing looks replaced or lost. */
/** A warning of the report, in words (ADR-0041 rule 5). */
function warningText(w: ExportWarning): string {
  switch (w.kind) {
    case "linksMissed":
      return t.export.warning.linksMissed(w.title, w.count);
    case "linksFailed":
      return t.export.warning.linksFailed(w.title, w.error);
    case "pageNumbersFailed":
      return t.export.warning.pageNumbersFailed(w.title, w.error);
    case "attachedPagesAtEnd":
      return t.export.warning.attachedPagesAtEnd(w.title, w.count);
    case "attachedPagesFailed":
      return t.export.warning.attachedPagesFailed(w.title, w.error);
    case "svgOnly":
      return t.export.warning.svgOnly(w.title, w.description);
    case "converter":
      return t.export.warning.converter(w.title, w.message);
  }
}

function numberedSentence(names: string[]): string {
  const shown = names.slice(0, NUMBERED_SHOWN).join(", ");
  return t.export.numbered(names.length, shown, names.length - NUMBERED_SHOWN);
}

/** What the dialog starts with: the open note, or the notes in the list. */
export type ExportStart = "note" | "list";

/** Export to a file, or print (ADR-0059). */
export type ExportMode = "export" | "print";

/** Warnings about links say nothing about paper, which has none. */
const LINK_WARNINGS: readonly ExportWarning["kind"][] = ["linksMissed", "linksFailed"];

export function createExport(hooks: ExportHooks): {
  open(start?: ExportStart, mode?: ExportMode): Promise<void>;
} {
  let selection: ExportSelection = { note: null, list: null };
  /** Where the last export went, for "Show in Finder" or "Share…". */
  let target: string | null = null;
  /** On iOS: the export is shared afterwards, not written to a place picked first. */
  let shared = false;
  /** An export can be shared: macOS and iOS. */
  let canShare = false;
  /** The last export went into the app's own folder, to be shared. */
  let sharing = false;
  /** Picking or writing: the dialog cannot be closed. */
  let busy = false;
  /** Page numbers as the user chose them; a table of contents turns them on. */
  let pageNumbersChosen = false;
  /** The book of the open note, if it links to other notes (ADR-0049). */
  let book: Book | null = null;
  /** The table of contents as the user chose it; a book always has one. */
  let contentsChosen = false;
  /** Print mode: one PDF for the print panel, no format or files asked. */
  let printing = false;
  /** This computer makes PDFs, so it can print. */
  let canPrint = false;
  /** Whether the chosen notes show a PDF, by the notes; asked once each. */
  const showPdfs = new Map<string, boolean>();
  /** Says Word and EPUB need Pandoc, outside print mode. */
  let pandocNote = false;

  function showError(message: string | null): void {
    errorText.textContent = message ?? "";
    errorText.hidden = message === null;
  }

  function format(): Choice {
    return printing ? "pdf" : (formatSelect.value as Choice);
  }

  /** A Schnipsle archive is chosen (ADR-0061). */
  function archiving(): boolean {
    return format() === ARCHIVE;
  }

  /** The whole vault is chosen, which only an archive offers. */
  function wholeVault(): boolean {
    return archiving() && whatVault.checked;
  }

  /** A folder gives a single note nothing unless its attachments come along;
   * a print is always one document, an archive one zip. */
  function layoutMatters(): boolean {
    return (
      !printing && !archiving() && (chosenNotes().length > 1 || format() === COPIES_ATTACHMENTS)
    );
  }

  function layout(): ExportLayout {
    if (archiving()) return "zip";
    if (!layoutMatters()) return "singleFile";
    if (layoutZip.checked) return "zip";
    return layoutMany.checked ? "filePerNote" : "singleFile";
  }

  /** The open note as a book is chosen; an archive has no books. */
  function asBook(): boolean {
    return !archiving() && whatBook.checked && book !== null && selection.note !== null;
  }

  /** The notes chosen, by path: for a book, its note and then those it links to. */
  function chosenNotes(): string[] {
    if (asBook() && selection.note && book) return [selection.note.path, ...book.notes];
    if (whatNote.checked) return selection.note ? [selection.note.path] : [];
    return selection.list?.notes ?? [];
  }

  /** One document of several notes, which can start with a table of contents. */
  function contentsPossible(): boolean {
    return chosenNotes().length > 1 && layout() === "singleFile";
  }

  /** A table of contents, whose page numbers need numbered pages (ADR-0029). A
   * book always has one (ADR-0049 rule 5). */
  function withContents(): boolean {
    return contentsPossible() && (asBook() || contentsChosen);
  }

  /** The note the chosen notes consist of, or the name of the list. */
  function title(): string | null {
    return whatList.checked ? (selection.list?.name ?? null) : (selection.note?.title ?? null);
  }

  /** An archive's name: what was chosen and the day (ADR-0061 rule 6). */
  function archiveTitle(): string {
    const now = new Date();
    const day = [now.getFullYear(), now.getMonth() + 1, now.getDate()]
      .map((n) => String(n).padStart(2, "0"))
      .join("-");
    const what = wholeVault() ? null : title();
    return `${what ?? hooks.vaultName()} ${day}`;
  }

  /** What an archive of the chosen notes holds, for the exporter. */
  function archiveInput(): ArchiveInput {
    const history = historyBox.checked;
    if (wholeVault()) {
      return { chosen: "vault", name: null, notes: [], history, trash: trashBox.checked };
    }
    const notes = chosenNotes();
    const list = whatList.checked ? selection.list : null;
    const kinds: Partial<Record<string, ArchiveChosen>> = {
      tag: "tag",
      smart: "smart-folder",
      search: "search",
    };
    const chosen = (list && kinds[list.kind]) ?? "notes";
    // A tag folder is named "#radio" or "#radio ∩ #qrp"; the manifest has no `#`.
    const name =
      chosen === "notes" || list === null
        ? null
        : chosen === "tag"
          ? list.label.replace(/(^|\s)#/g, "$1")
          : list.name;
    return { chosen, name, notes, history, trash: false };
  }

  /** The archive's switches as the dialog starts them for what is chosen:
   * history and trash for the whole vault, neither for notes (ADR-0061 rule 3). */
  function archiveDefaults(): void {
    historyBox.checked = whatVault.checked;
    trashBox.checked = whatVault.checked;
  }

  /** The book of the open note, or `null` if it links to no other note. */
  async function bookOfNote(): Promise<Book | null> {
    if (selection.note === null) return null;
    try {
      const found = await invoke<Book>("book_of", { path: selection.note.path });
      return found.notes.length > 0 ? found : null;
    } catch {
      return null;
    }
  }

  /** The chosen notes as the exporters take them. */
  function chosenInput(): { notes: string[]; name: string | null; book: boolean } {
    const notes = chosenNotes();
    return asBook()
      ? { notes: notes.slice(0, 1), name: null, book: true }
      : { notes, name: whatList.checked ? (selection.list?.name ?? null) : null, book: false };
  }

  /** Whether to ask about the pages of attached PDFs: only for notes that show
   * one. Finds out in the background, and shows the choice then. */
  function attachedPossible(): boolean {
    if (!WITH_ATTACHED.includes(format()) || chosenNotes().length === 0) return false;
    const input = chosenInput();
    const key = JSON.stringify([input.book, input.notes]);
    const known = showPdfs.get(key);
    if (known === undefined) {
      showPdfs.set(key, false);
      void invoke<boolean>("export_shows_pdfs", { input }).then(
        (shows) => {
          showPdfs.set(key, shows);
          if (shows) attachedRow.hidden = !attachedPossible();
        },
        () => undefined, // without the choice, the pages are added
      );
    }
    return known === true;
  }

  /** Brings the form in line with the current selection and choices. */
  function update(): void {
    const { note, list } = selection;
    whatNote.disabled = note === null;
    noteLabel.textContent = note ? t.export.thisNote(note.title) : t.export.noNote;
    whatList.disabled = list === null || list.notes.length === 0;
    if (list === null) {
      listLabel.textContent = t.export.listIsTrash;
    } else {
      listLabel.textContent =
        list.label === ""
          ? t.export.allNotes(list.notes.length)
          : t.export.listNotes(list.label, list.notes.length, list.inTrash);
    }
    bookRow.hidden = archiving() || note === null || book === null;
    whatBook.disabled = bookRow.hidden;
    if (note && book) bookLabel.textContent = t.export.asBook(note.title, book.notes.length);
    vaultRow.hidden = !archiving();
    whatVault.disabled = vaultRow.hidden;
    vaultLabel.textContent = t.export.wholeVault(hooks.vaultName());
    if (whatBook.disabled && whatBook.checked) whatNote.checked = true;
    if (whatVault.disabled && whatVault.checked) whatList.checked = true;
    if (whatNote.disabled && !whatVault.checked) whatList.checked = true;
    if (whatList.disabled && !whatBook.checked && !whatVault.checked) whatNote.checked = true;

    const several = chosenNotes().length > 1;
    const copies = format() === COPIES_ATTACHMENTS;
    filesBox.hidden = !layoutMatters();
    oneLabel.textContent = several ? t.export.oneDocument : t.export.oneFile;
    if (several) {
      manyLabel.textContent = copies ? t.export.perNoteFolderCopies : t.export.perNoteFolder;
      zipLabel.textContent = copies ? t.export.perNoteZipCopies : t.export.perNoteZip;
    } else {
      manyLabel.textContent = t.export.folderCopies;
      zipLabel.textContent = t.export.zipCopies;
    }
    const pages = WITH_PAGES.includes(format());
    paperRow.hidden = !pages;
    contentsRow.hidden = !contentsPossible();
    contentsBox.checked = asBook() || contentsChosen;
    contentsBox.disabled = busy || asBook();
    contentsLabel.textContent = asBook() ? t.export.bookContents : t.export.contents;
    pageNumbersRow.hidden = !pages;
    // Checked and fixed while a table of contents needs them.
    pageNumbersBox.checked = withContents() || pageNumbersChosen;
    pageNumbersBox.disabled = busy || withContents();
    attachedRow.hidden = !attachedPossible();
    keepTagsRow.hidden = archiving();
    abcSourceRow.hidden = archiving();
    archiveBox.hidden = !archiving();
    trashRow.hidden = !wholeVault();

    const chosen = chosenNotes();
    const nothing = chosen.length === 0 && !wholeVault();
    const unsaved = note?.unsaved === true && (wholeVault() || chosen.includes(note.path));
    unsavedText.hidden = !unsaved;
    unsavedText.textContent = unsaved ? t.export.unsaved(note.title) : "";
    startButton.disabled = busy || nothing || (printing && !canPrint);
    shareButton.disabled = busy || nothing;

    heading.textContent = printing ? t.export.printTitle : t.export.title;
    formatRow.hidden = printing;
    noPandoc.hidden = printing || !pandocNote;
    if (!choose.hidden) {
      startButton.textContent = printing
        ? t.export.print
        : shared
          ? t.export.startHere
          : t.export.start;
      // On macOS Share… exports and shares in one go; on iOS Export does.
      shareButton.hidden = printing || !canShare || shared;
      // On iOS Print… sits beside Export; the Mac has File › Print….
      printButton.hidden = printing || !shared || !canPrint || archiving();
      printButton.disabled = busy || chosen.length === 0;
    }
  }

  function saveSettings(): void {
    const settings: Settings = {
      // The export's choice, which printing does not change.
      format: formatSelect.value as Choice,
      layout: layoutZip.checked ? "zip" : layoutMany.checked ? "filePerNote" : "singleFile",
      paper: paperSelect.value as ExportPaper,
      keepTagLine: keepTags.checked,
      abcSource: abcSource.checked,
      contents: contentsChosen,
      pageNumbers: pageNumbersChosen,
      attachedPages: attachedBox.checked,
    };
    try {
      localStorage.setItem(SETTINGS_KEY, JSON.stringify(settings));
    } catch {
      // storage unavailable: the choices are simply not remembered
    }
  }

  function showForm(): void {
    choose.hidden = false;
    report.hidden = true;
    progressBox.hidden = true;
    revealButton.hidden = true;
    shareButton.hidden = true;
    printButton.hidden = true;
    startButton.hidden = false;
    cancelButton.textContent = t.common.cancel;
    showError(null);
  }

  async function open(start: ExportStart = "note", mode: ExportMode = "export"): Promise<void> {
    // Another dialog is open, or this one.
    if (document.querySelector("dialog[open]")) return;
    showForm();
    target = null;
    sharing = false;
    selection = { note: null, list: null };
    book = null;
    showPdfs.clear();
    busy = false;
    printing = mode === "print";
    whatNote.checked = start === "note";
    whatList.checked = start === "list";
    whatBook.checked = false;
    whatVault.checked = false;
    archiveDefaults();
    if (!hooks.vaultOpen()) {
      update();
      showError(t.export.noVault);
      dialog.showModal();
      return;
    }
    try {
      const [{ formats, pandoc, pandocProblem, share }, sharedHere, selected] = await Promise.all([
        invoke<ExportChoices>("export_choices"),
        invoke<boolean>("exports_are_shared"),
        hooks.selection(),
      ]);
      selection = selected;
      book = await bookOfNote();
      shared = sharedHere;
      canShare = share;
      canPrint = formats.includes("pdf");
      const settings = loadSettings();
      const archive = document.createElement("option");
      archive.value = ARCHIVE;
      archive.textContent = t.export.archiveFormat;
      formatSelect.replaceChildren(
        ...formats.map((value) => {
          const option = document.createElement("option");
          option.value = value;
          const through = (value === "docx" || value === "epub") && pandoc !== null;
          option.textContent = through
            ? t.export.throughPandoc(FORMAT_LABELS[value], pandoc)
            : FORMAT_LABELS[value];
          return option;
        }),
        archive,
      );
      noPandoc.textContent =
        pandocProblem === null ? t.export.pandocMissing : t.export.pandocFails(pandocProblem);
      // Pandoc is for the desktop only (ADR-0025), so its absence is no news on iOS.
      pandocNote = pandoc === null && !shared;
      if (printing && !canPrint) showError(t.export.printUnavailable);
      const known: Choice[] = [...formats, ARCHIVE];
      if (settings.format && known.includes(settings.format)) {
        formatSelect.value = settings.format;
      }
      paperSelect.value = settings.paper === "letter" ? "letter" : "a4";
      keepTags.checked = settings.keepTagLine === true;
      abcSource.checked = settings.abcSource === true;
      contentsChosen = settings.contents === true;
      pageNumbersChosen = settings.pageNumbers === true;
      attachedBox.checked = settings.attachedPages !== false;
      layoutMany.checked = settings.layout === "filePerNote";
      layoutZip.checked = settings.layout === "zip";
      layoutOne.checked = !layoutMany.checked && !layoutZip.checked;
    } catch (e) {
      showError(asError(e).message);
    }
    update();
    if (!dialog.open) dialog.showModal();
  }

  function close(): void {
    if (!busy) dialog.close();
  }

  function setBusy(value: boolean): void {
    busy = value;
    cancelButton.disabled = value;
    for (const control of choose.querySelectorAll<HTMLInputElement | HTMLSelectElement>(
      "input, select",
    )) {
      control.disabled = value;
    }
    if (!value) update();
    else startButton.disabled = true;
  }

  /** Exports, to a place picked or, `toShare`, to the app's own: whether it did.
   * In print mode, into the app's own place, then to the print panel. */
  async function start(toShare = false): Promise<boolean> {
    if (archiving()) return startArchive(toShare);
    showError(null);
    saveSettings();
    setBusy(true);
    let done = false;
    let unlisten: (() => void) | null = null;
    try {
      const chosenLayout = layout();
      const picked = await invoke<string | null>("pick_export", {
        format: format(),
        layout: chosenLayout,
        title: title(),
        share: toShare || printing,
      });
      if (picked === null) return false;
      sharing = toShare || shared || printing;
      // The list or the book may have changed while the save dialog was open.
      const chosenBook = asBook();
      selection = await hooks.selection();
      if (chosenBook) book = await bookOfNote();
      const notes = chosenNotes();
      if (notes.length === 0 || (chosenBook && !asBook())) {
        showError(t.export.notesGone);
        return false;
      }
      const input = chosenInput();
      // Scores are engraved here, by the editor's code, for the export (ADR-0033).
      const blocks = await invoke<ExportScore[]>("export_scores", { input });
      progressBox.hidden = false;
      const scores = await engraveForExport(blocks, (done) => {
        progressText.textContent = t.export.engraving(done, blocks.length);
      });
      const working = printing
        ? t.export.preparing(notes.length)
        : t.export.exporting(notes.length);
      progressText.textContent = working;
      // PDFs the notes show are downloaded first (ADR-0071 rule 9).
      unlisten = await listen<{ left: number }>("export-downloading", ({ payload }) => {
        progressText.textContent = payload.left > 0 ? t.export.downloading(payload.left) : working;
      });
      const result = await invoke<ExportReport>("export_notes", {
        format: format(),
        input: { ...input, scores },
        options: {
          layout: chosenLayout,
          keepTagLine: keepTags.checked,
          abcSource: abcSource.checked,
          paper: paperSelect.value,
          contents: withContents(),
          pageNumbers: WITH_PAGES.includes(format()) && pageNumbersBox.checked,
          attachedPages: attachedBox.checked,
          forPrint: printing,
        },
        to: picked,
      });
      if (printing) {
        if (result.files.length === 0) {
          showResult(result, picked, chosenLayout);
          return false;
        }
        progressBox.hidden = true;
        const printed = await invoke<boolean>("print_export", {
          path: picked,
          title: title() ?? t.export.printTitle,
        });
        const warnings = result.warnings.filter((w) => !LINK_WARNINGS.includes(w.kind));
        // Nothing different from the notes: the dialog has done its job.
        if (result.problems.length === 0 && warnings.length === 0) {
          done = true;
        } else {
          showResult({ ...result, warnings }, picked, chosenLayout, printed);
        }
        return printed;
      }
      target = picked;
      showResult(result, picked, chosenLayout);
      return result.files.length > 0;
    } catch (e) {
      const err = asError(e);
      // Refused before anything was written; the user can choose another place.
      showError(err.kind === "insideVault" ? err.message : t.export.failed(err.message));
      return false;
    } finally {
      unlisten?.();
      progressBox.hidden = true;
      setBusy(false);
      if (done) dialog.close();
    }
  }

  /** Writes a Schnipsle archive, to a place picked or, `toShare`, to the
   * app's own: whether it did (ADR-0061). */
  async function startArchive(toShare: boolean): Promise<boolean> {
    showError(null);
    saveSettings();
    setBusy(true);
    let unlisten: (() => void) | null = null;
    try {
      const picked = await invoke<string | null>("pick_export", {
        format: null,
        layout: "zip",
        title: archiveTitle(),
        share: toShare,
      });
      if (picked === null) return false;
      sharing = toShare || shared;
      // The list may have changed while the save dialog was open.
      selection = await hooks.selection();
      const input = archiveInput();
      if (input.chosen !== "vault" && input.notes.length === 0) {
        showError(t.export.notesGone);
        return false;
      }
      progressBox.hidden = false;
      progressBar.removeAttribute("value");
      progressText.textContent = t.export.preparingArchive;
      unlisten = await listen<ArchiveProgress>("archive-progress", ({ payload }) => {
        if (payload.kind === "downloading") {
          progressBar.removeAttribute("value");
          progressText.textContent = t.export.downloading(payload.left);
        } else {
          progressBar.max = Math.max(payload.total, 1);
          progressBar.value = payload.done;
          progressText.textContent = t.export.archiving(payload.done, payload.total);
        }
      });
      const result = await invoke<ArchiveReport>("export_archive", { input, to: picked });
      target = picked;
      showArchiveResult(result, picked);
      return true;
    } catch (e) {
      const err = asError(e);
      // Refused before anything was written, or waited in vain for iCloud: said in full.
      const whole = err.kind === "insideVault" || err.kind === "archiveNotDownloaded";
      showError(whole ? err.message : t.export.archiveFailed(err.message));
      return false;
    } finally {
      unlisten?.();
      progressBox.hidden = true;
      progressBar.removeAttribute("value");
      setBusy(false);
    }
  }

  /** The report of an archive. */
  function showArchiveResult(result: ArchiveReport, to: string): void {
    choose.hidden = true;
    startButton.hidden = true;
    printButton.hidden = true;
    cancelButton.textContent = t.common.close;
    report.hidden = false;
    const name = to.split("/").pop() ?? to;
    summary.textContent = shared
      ? t.export.archivedShared(result.notes, result.bytes, name)
      : sharing
        ? t.export.archivedToShare(result.notes, result.bytes, name)
        : t.export.archived(result.notes, result.bytes, to);
    numberedText.hidden = true;
    warningsList.hidden = result.leftOut.length === 0;
    warningsList.replaceChildren(
      ...result.leftOut.map((path) => {
        const item = document.createElement("li");
        item.textContent = t.export.leftOut(path);
        return item;
      }),
    );
    const count = result.problems.length;
    if (count > 0) summary.textContent += t.export.archiveLinks(count);
    problemsTable.hidden = count === 0;
    problems.replaceChildren(
      ...result.problems.map((problem) => problemRow(problem, ARCHIVE_PROBLEM_LABELS)),
    );
    shareButton.hidden = !canShare;
    // A place of the app's own is not one to show.
    revealButton.hidden = sharing;
    revealButton.textContent = /Mac/.test(navigator.userAgent)
      ? t.export.showInFinder
      : t.export.showInFolder;
  }

  /** The report of an export; `printed` for a print, whether it printed. */
  function showResult(
    result: ExportReport,
    to: string,
    chosenLayout: ExportLayout,
    printed: boolean | null = null,
  ): void {
    choose.hidden = true;
    startButton.hidden = true;
    printButton.hidden = true;
    cancelButton.textContent = t.common.close;
    report.hidden = false;
    const written = result.files.length;
    const name = to.split("/").pop() ?? to;
    if (written === 0) {
      target = null;
      summary.textContent = t.export.nothing;
    } else if (printed !== null) {
      // The PDF was only the way to the printer: nothing to show or share.
      target = null;
      summary.textContent = printed ? t.export.printed : t.export.notPrinted;
    } else if (shared) {
      // The place is the app's own; what counts is the name it is shared under.
      summary.textContent =
        chosenLayout === "singleFile"
          ? t.export.sharedOne(name)
          : (chosenLayout === "zip" ? t.export.sharedZip : t.export.sharedFolder)(written, name);
    } else if (sharing) {
      summary.textContent =
        chosenLayout === "singleFile"
          ? t.export.toShareOne(name)
          : (chosenLayout === "zip" ? t.export.toShareZip : t.export.toShareFolder)(written, name);
    } else if (chosenLayout === "zip") {
      summary.textContent = t.export.intoZip(written, to);
    } else if (chosenLayout === "singleFile") {
      summary.textContent = t.export.toOne(to);
    } else {
      summary.textContent = t.export.toFolder(written, to);
    }
    numberedText.hidden = result.numbered.length === 0;
    numberedText.textContent = numberedSentence(result.numbered);
    warningsList.hidden = result.warnings.length === 0;
    warningsList.replaceChildren(
      ...result.warnings.map((warning) => {
        const item = document.createElement("li");
        item.textContent = warningText(warning);
        return item;
      }),
    );
    const count = result.problems.length;
    if (count > 0 && written > 0) {
      summary.textContent += t.export.different(count);
    }
    problemsTable.hidden = count === 0;
    problems.replaceChildren(...result.problems.map((problem) => problemRow(problem)));
    shareButton.hidden = target === null || !canShare;
    // A place of the app's own is not one to show.
    revealButton.hidden = target === null || sharing;
    revealButton.textContent = /Mac/.test(navigator.userAgent)
      ? t.export.showInFinder
      : t.export.showInFolder;
  }

  function problemRow(
    problem: ExportProblem,
    labels: Partial<Record<ExportProblemKind, (target: string) => string>> = PROBLEM_LABELS,
  ): HTMLTableRowElement {
    const row = document.createElement("tr");
    const note = document.createElement("td");
    const button = document.createElement("button");
    button.type = "button";
    button.className = "link";
    button.textContent = problem.title;
    button.title = t.imports.openNote;
    button.addEventListener("click", () => {
      dialog.close();
      hooks.openNote(problem.path, problem.title);
    });
    note.append(button);
    const what = document.createElement("td");
    what.textContent = (labels[problem.kind] ?? PROBLEM_LABELS[problem.kind])(problem.target);
    row.append(note, what);
    return row;
  }

  async function reveal(): Promise<void> {
    if (target === null) return;
    showError(null);
    try {
      await invoke("reveal_export", { path: target });
    } catch (e) {
      showError(asError(e).message);
    }
  }

  /** The share sheet on iOS, the share menu next to the button on macOS. From
   * the form, exports first. */
  async function share(): Promise<void> {
    if (target === null && !(await start(true))) return;
    if (target === null) return;
    showError(null);
    const box = shareButton.getBoundingClientRect();
    shareButton.disabled = true;
    try {
      await invoke<boolean>("share_export", {
        path: target,
        anchor: [box.left, box.top, box.width, box.height],
      });
    } catch (e) {
      showError(asError(e).message);
    } finally {
      shareButton.disabled = false;
    }
  }

  for (const control of [whatBook, layoutOne, layoutMany, layoutZip]) {
    control.addEventListener("change", update);
  }
  // What is chosen, and the format, set the archive's switches anew.
  for (const control of [whatNote, whatList, whatVault, formatSelect]) {
    control.addEventListener("change", () => {
      archiveDefaults();
      update();
    });
  }
  contentsBox.addEventListener("change", () => {
    if (!asBook()) contentsChosen = contentsBox.checked;
    update();
  });
  pageNumbersBox.addEventListener("change", () => {
    pageNumbersChosen = pageNumbersBox.checked;
  });
  startButton.addEventListener("click", () => void start());
  // iOS: the same choices, printed instead of exported.
  printButton.addEventListener("click", () => {
    printing = true;
    update();
    startButton.focus();
  });
  revealButton.addEventListener("click", () => void reveal());
  shareButton.addEventListener("click", () => void share());
  cancelButton.addEventListener("click", close);
  // Escape: like Cancel, but not while exporting.
  dialog.addEventListener("cancel", (event) => {
    event.preventDefault();
    close();
  });

  return { open };
}
