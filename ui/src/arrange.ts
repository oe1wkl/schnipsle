// SPDX-License-Identifier: Apache-2.0
// Arrange… (ADR-0070 rules 7 to 10): the entries of the open note, i.e. the
// list items that are only links to notes, as a list to drag into order with
// the note's headings between them. The core finds the entries and writes the
// new text; it is applied to the editor as one edit.
import { invoke } from "@tauri-apps/api/core";

import { asError, el } from "./dom";
import { t } from "./strings";

/** A row of the list (`arrange::Row` in the core). */
type Row =
  | { kind: "heading"; level: number; text: string }
  | { kind: "entry"; id: number; text: string; nested: number };

/** A row with its place on screen. */
interface Shown {
  row: Row;
  item: HTMLElement;
}

/** How long typing rests before the entries are counted again, for the button. */
const REST_MS = 300;
/** Pointer travel before a press on a handle becomes a drag. */
const DRAG_THRESHOLD_PX = 4;
/** Near an edge of the list, a drag scrolls it. */
const SCROLL_EDGE_PX = 36;
/** How fast, in pixels per millisecond, whatever the screen's frame rate. */
const SCROLL_SPEED = 0.45;

const dialog = el("arrange-dialog") as HTMLDialogElement;
const form = el("arrange-form") as HTMLFormElement;
const list = el("arrange-rows");
const moved = el("arrange-moved");
const errorText = el("arrange-error");
const cancelButton = el("arrange-cancel") as HTMLButtonElement;
const doneButton = el("arrange-done") as HTMLButtonElement;

/** What differs between `before` and `after`, as one change of whole lines. */
export function changeBetween(
  before: string,
  after: string,
): { from: number; to: number; insert: string } {
  let from = 0;
  for (;;) {
    const end = before.indexOf("\n", from) + 1;
    if (end === 0 || before.slice(from, end) !== after.slice(from, end)) break;
    from = end;
  }
  let same = 0;
  const most = Math.min(before.length, after.length) - from;
  for (;;) {
    const line = before.lastIndexOf("\n", before.length - same - 2) + 1;
    const length = before.length - line;
    if (length <= same || length > most || !after.endsWith(before.slice(line))) break;
    same = length;
  }
  return {
    from,
    to: before.length - same,
    insert: after.slice(from, after.length - same),
  };
}

export function createArranger(
  button: HTMLButtonElement,
  hooks: {
    /** The text of the open note; `null` if none is open. */
    text: () => string | null;
    canWrite: () => boolean;
    beforeOpen: () => void;
    /** Changes the open note's text as one edit. */
    apply: (change: { from: number; to: number; insert: string }) => void;
    say: (message: string) => void;
    /** Said if no note is open. */
    openFirst: string;
  },
): {
  open: () => Promise<void>;
  close: () => void;
  noteOpened: () => void;
  noteChanged: () => void;
  noteClosed: () => void;
} {
  /** The text the rows are of. */
  let text = "";
  let rows: Shown[] = [];
  let busy = false;
  /** Ends a drag without a move. */
  let abortDrag: (() => void) | null = null;

  const showError = (message: string | null): void => {
    errorText.hidden = message === null;
    errorText.textContent = message ?? "";
  };

  /** The ids of the entries before the first heading, then under each. */
  const sections = (): number[][] => {
    const out: number[][] = [[]];
    for (const { row } of rows) {
      if (row.kind === "heading") out.push([]);
      else out[out.length - 1]?.push(row.id);
    }
    return out;
  };

  /** The order the rows came in, to see whether anything was moved. */
  let first = "";
  const showDone = (): void => {
    doneButton.disabled = busy || JSON.stringify(sections()) === first;
  };

  /** Moves the row at `from` to before the row now at `to`. */
  const move = (from: number, to: number): void => {
    const [row] = rows.splice(from, 1);
    if (!row) return;
    const at = to > from ? to - 1 : to;
    rows.splice(at, 0, row);
    list.insertBefore(row.item, rows[at + 1]?.item ?? null);
    showError(null);
    showDone();
  };

  /** Where the entry at `at` is, for the screen reader. */
  const place = (at: number): string => {
    const before = rows.slice(0, at + 1).map(({ row }) => row);
    const heading = before.filter((row) => row.kind === "heading").pop();
    return t.arrange.moved(
      before.filter((row) => row.kind === "entry").length,
      rows.filter(({ row }) => row.kind === "entry").length,
      heading ? heading.text || t.arrange.unnamedHeading : null,
    );
  };

  const moveByKey = (event: KeyboardEvent, shown: Shown): void => {
    if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
    event.preventDefault();
    if (busy || abortDrag) return;
    const at = rows.indexOf(shown);
    const to = event.key === "ArrowUp" ? at - 1 : at + 1;
    if (to < 0 || to >= rows.length) return;
    move(at, to > at ? to + 1 : to);
    (event.currentTarget as HTMLElement).focus();
    shown.item.scrollIntoView({ block: "nearest" });
    moved.textContent = place(to);
  };

  const startDrag = (start: PointerEvent, shown: Shown): void => {
    if (start.button !== 0 || busy || abortDrag) return;
    const handle = start.currentTarget as HTMLElement;
    handle.setPointerCapture(start.pointerId);
    start.preventDefault();
    let dragging = false;
    let y = start.clientY;
    let frame = 0;
    /** The row the dragged one would go before; one past the last is the end. */
    let target: number | null = null;

    const clearMarks = (): void => {
      for (const { item } of rows) item.classList.remove("drop-before", "drop-after");
    };
    const mark = (): void => {
      clearMarks();
      const below = rows.findIndex(({ item }) => {
        const box = item.getBoundingClientRect();
        return y < box.top + box.height / 2;
      });
      target = below === -1 ? rows.length : below;
      const before = rows[target];
      if (before) before.item.classList.add("drop-before");
      else rows[rows.length - 1]?.item.classList.add("drop-after");
    };
    // Goes on while the pointer rests at an edge, for lists longer than the screen.
    let last: number | null = null;
    const scroll = (now: number): void => {
      const step = Math.min(now - (last ?? now), 100) * SCROLL_SPEED;
      last = now;
      const box = list.getBoundingClientRect();
      const top = list.scrollTop;
      if (y < box.top + SCROLL_EDGE_PX) list.scrollTop -= step;
      else if (y > box.bottom - SCROLL_EDGE_PX) list.scrollTop += step;
      if (list.scrollTop !== top) mark();
      frame = requestAnimationFrame(scroll);
    };
    const onMove = (event: PointerEvent): void => {
      y = event.clientY;
      if (!dragging) {
        if (Math.abs(y - start.clientY) < DRAG_THRESHOLD_PX) return;
        dragging = true;
        shown.item.classList.add("dragging");
        frame = requestAnimationFrame(scroll);
      }
      mark();
    };
    const end = (): void => {
      cancelAnimationFrame(frame);
      handle.removeEventListener("pointermove", onMove);
      handle.removeEventListener("pointerup", drop);
      handle.removeEventListener("pointercancel", end);
      clearMarks();
      shown.item.classList.remove("dragging");
      abortDrag = null;
    };
    const drop = (): void => {
      end();
      const at = rows.indexOf(shown);
      if (dragging && target !== null && target !== at && target !== at + 1) move(at, target);
    };
    abortDrag = end;
    handle.addEventListener("pointermove", onMove);
    handle.addEventListener("pointerup", drop);
    handle.addEventListener("pointercancel", end);
  };

  const show = (row: Row): Shown => {
    const item = document.createElement("li");
    const shown = { row, item };
    const name = document.createElement("span");
    name.className = "arrange-name";
    item.append(name);
    if (row.kind === "heading") {
      item.className = "arrange-heading";
      name.textContent = row.text || t.arrange.unnamedHeading;
      return shown;
    }
    name.textContent = row.text;
    name.title = row.text;
    if (row.nested > 0) {
      const nested = document.createElement("span");
      nested.className = "arrange-nested";
      nested.textContent = t.arrange.nested(row.nested);
      item.append(nested);
    }
    const handle = document.createElement("button");
    handle.type = "button";
    handle.className = "drag-handle";
    handle.textContent = "≡";
    handle.setAttribute("aria-label", t.arrange.move(row.text));
    handle.addEventListener("pointerdown", (event) => {
      startDrag(event, shown);
    });
    handle.addEventListener("keydown", (event) => {
      moveByKey(event, shown);
    });
    item.append(handle);
    return shown;
  };

  /** Reads the entries of `of`; `false`, and nothing shown, if there are not two. */
  const read = async (of: string): Promise<boolean> => {
    const found = await invoke<Row[]>("book_entries", { text: of });
    if (found.filter((row) => row.kind === "entry").length < 2) return false;
    text = of;
    rows = found.map(show);
    list.replaceChildren(...rows.map(({ item }) => item));
    first = JSON.stringify(sections());
    moved.textContent = "";
    showDone();
    return true;
  };

  /** Reads the changed note again and says so; closes the list if none is left. */
  const readAgain = async (): Promise<void> => {
    const now = hooks.text();
    if (now !== null && (await read(now))) {
      list.scrollTop = 0;
      showError(t.arrange.changed);
    } else {
      dialog.close();
      hooks.say(t.arrange.nothingLeft);
    }
  };

  const done = async (): Promise<void> => {
    if (busy || doneButton.disabled) return;
    abortDrag?.();
    busy = true;
    showDone();
    try {
      if (hooks.text() !== text) {
        await readAgain();
        return;
      }
      const after = await invoke<string | null>("arrange_book_entries", {
        text,
        sections: sections(),
      });
      if (hooks.text() !== text) await readAgain();
      else if (after === null) showError(t.arrange.impossible);
      else {
        dialog.close();
        hooks.apply(changeBetween(text, after));
      }
    } catch (e) {
      showError(asError(e).message);
    } finally {
      busy = false;
      showDone();
    }
  };

  form.addEventListener("submit", (event) => {
    event.preventDefault();
    void done();
  });
  cancelButton.addEventListener("click", () => {
    dialog.close();
  });
  dialog.addEventListener("cancel", (event) => {
    // Escape ends a drag first.
    if (busy || abortDrag) event.preventDefault();
    abortDrag?.();
  });
  dialog.addEventListener("close", () => {
    abortDrag?.();
    rows = [];
    list.replaceChildren();
  });

  // --- The button, for a note with two entries or more ---

  let timer: number | undefined;
  /** Counts questions to the core, so an older answer never replaces a newer one. */
  let asked = 0;
  const showButton = async (): Promise<void> => {
    window.clearTimeout(timer);
    const asking = ++asked;
    const now = hooks.text();
    const entries =
      now === null || !hooks.canWrite()
        ? 0
        : await invoke<number>("count_book_entries", { text: now }).catch(() => 0);
    if (asking === asked) button.hidden = entries < 2;
  };

  const open = async (): Promise<void> => {
    if (document.querySelector("dialog[open]") !== null) return;
    const now = hooks.text();
    if (now === null || !hooks.canWrite()) {
      hooks.say(now === null ? hooks.openFirst : t.arrange.readOnly);
      return;
    }
    hooks.beforeOpen();
    try {
      if (!(await read(now))) {
        hooks.say(t.arrange.tooFew);
        return;
      }
    } catch (e) {
      hooks.say(asError(e).message);
      return;
    }
    // Something else may have come up while the entries were read.
    if (document.querySelector("dialog[open]") !== null) return;
    showError(null);
    dialog.showModal();
    list.scrollTop = 0;
  };
  button.addEventListener("click", () => void open());

  return {
    open,
    close() {
      if (dialog.open) dialog.close();
    },
    noteOpened: () => void showButton(),
    noteChanged() {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => void showButton(), REST_MS);
    },
    noteClosed() {
      window.clearTimeout(timer);
      asked++;
      button.hidden = true;
    },
  };
}
