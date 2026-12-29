// SPDX-License-Identifier: Apache-2.0
// Make a Book… (ADR-0070): collects links to the notes the list shows into a
// new book note, or adds the ones missing to a book there is. The core writes
// the links and decides what a book has already; the notes themselves are not
// changed. The book is opened afterwards.
import { invoke } from "@tauri-apps/api/core";

import { asError, el } from "./dom";
import { t } from "./strings";
import type { NewNote, NoteEntry } from "./types";

/** The tag of the books offered to add to, as a key (`BOOK_TAG` in the core). */
const BOOK_KEY = "book";

const dialog = el("book-dialog") as HTMLDialogElement;
const form = el("book-form") as HTMLFormElement;
const about = el("book-about");
const whatNew = el("book-what-new") as HTMLInputElement;
const whatAdd = el("book-what-add") as HTMLInputElement;
const titleRow = el("book-title-row");
const titleInput = el("book-title") as HTMLInputElement;
const bookRow = el("book-book-row");
const bookSelect = el("book-book") as HTMLSelectElement;
const summary = el("book-summary");
const errorText = el("book-error");
const cancelButton = el("book-cancel") as HTMLButtonElement;
const startButton = el("book-start") as HTMLButtonElement;

/** The notes the list shows, in its order. */
export interface BookSelection {
  notes: { path: string; title: string }[];
  /** The title proposed for a new book; empty if the list gives none. */
  name: string;
}

export function createBookMaker(hooks: {
  /** Whether a book can be written now: a vault is open, and not read-only. */
  canWrite: () => boolean;
  /** Saves the open note and says what the list shows; `null` for the trash,
   * or if the open note could not be saved. */
  selection: () => Promise<BookSelection | null>;
  /** A new book note was written. */
  made: (book: NewNote, title: string, notes: number) => Promise<void>;
  /** `added` notes were added to the book at `path`. */
  added: (path: string, title: string, added: number) => Promise<void>;
}): { open: () => Promise<void>; close: () => void } {
  let selection: BookSelection = { notes: [], name: "" };
  let books: NoteEntry[] = [];
  /** How many notes the chosen book lacks; `null` while that is not known. */
  let missing: number | null = null;
  /** Counts questions to the core, so an older answer never replaces a newer one. */
  let asked = 0;
  let busy = false;

  const showError = (message: string | null): void => {
    errorText.hidden = message === null;
    errorText.textContent = message ?? "";
  };

  const showState = (): void => {
    const adding = whatAdd.checked;
    titleRow.hidden = adding;
    bookRow.hidden = !adding;
    summary.hidden = !adding;
    // The book may be in the list too; it is not one of its own notes.
    const others = selection.notes.filter((n) => n.path !== bookSelect.value).length;
    summary.textContent = missing === null ? t.book.counting : t.book.adds(missing, others);
    startButton.textContent = adding ? t.book.add : t.book.make;
    startButton.disabled =
      busy || (adding ? missing === null || missing === 0 : titleInput.value.trim() === "");
  };

  const countMissing = async (): Promise<void> => {
    const asking = ++asked;
    missing = null;
    showError(null);
    showState();
    try {
      const found = await invoke<number>("missing_in_book", {
        path: bookSelect.value,
        notes: selection.notes,
      });
      if (asking !== asked) return;
      missing = found;
      showState();
    } catch (e) {
      if (asking !== asked) return;
      summary.textContent = "";
      showError(asError(e).message);
    }
  };

  const choose = (): void => {
    if (whatAdd.checked) {
      void countMissing();
    } else {
      asked++;
      showError(null);
      showState();
    }
  };

  const start = async (): Promise<void> => {
    if (busy || startButton.disabled) return;
    busy = true;
    showError(null);
    showState();
    const { notes } = selection;
    try {
      if (whatAdd.checked) {
        const book = books.find((b) => b.path === bookSelect.value);
        if (!book) return;
        const added = await invoke<number>("add_to_book", { path: book.path, notes });
        dialog.close();
        await hooks.added(book.path, book.title, added);
      } else {
        const title = titleInput.value.trim();
        const book = await invoke<NewNote>("make_book", { title, notes });
        dialog.close();
        await hooks.made(book, title, notes.length);
      }
    } catch (e) {
      showError(asError(e).message);
    } finally {
      busy = false;
      showState();
    }
  };

  form.addEventListener("submit", (event) => {
    event.preventDefault();
    void start();
  });
  whatNew.addEventListener("change", choose);
  whatAdd.addEventListener("change", choose);
  bookSelect.addEventListener("change", choose);
  titleInput.addEventListener("input", showState);
  cancelButton.addEventListener("click", () => {
    dialog.close();
  });
  dialog.addEventListener("cancel", (event) => {
    if (busy) event.preventDefault();
  });
  dialog.addEventListener("close", () => {
    asked++;
  });

  let opening = false;
  return {
    async open() {
      if (opening || dialog.open || !hooks.canWrite()) return;
      opening = true;
      try {
        const shown = await hooks.selection();
        if (shown === null || shown.notes.length === 0) return;
        selection = shown;
        missing = null;
        // Without the index there are no tags; a new book can still be made.
        books = await invoke<NoteEntry[]>("notes_in_tags", { keys: [BOOK_KEY], sort: "modified" })
          // The last changed first, also before pinned ones.
          .then((found) => found.sort((a, b) => b.modifiedMs - a.modifiedMs))
          .catch(() => []);
        about.textContent = t.book.about(selection.notes.length);
        bookSelect.replaceChildren(...books.map((b) => new Option(b.title, b.path)));
        whatAdd.disabled = books.length === 0;
        whatNew.checked = true;
        titleInput.value = selection.name;
        showError(null);
        showState();
        dialog.showModal();
        titleInput.focus();
        titleInput.select();
      } finally {
        opening = false;
      }
    },
    close() {
      if (dialog.open) dialog.close();
    },
  };
}
