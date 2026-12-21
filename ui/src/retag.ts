// SPDX-License-Identifier: Apache-2.0
// Renaming, merging and removing tags (F-11, ADR-0040, ADR-0065). The dialog
// asks for the new name and shows, while it is typed, what would change:
// notes, smart folders, the tag of captured notes, and whether the tag is
// merged into one that exists. "Remove from all notes…" turns it into the
// removal, with its report of what goes and what stays. Nothing is written
// until Rename or Remove is pressed; the last change can be undone until the
// app quits, from this dialog when it is opened again.
import { invoke } from "@tauri-apps/api/core";

import { asError, el } from "./dom";
import { t } from "./strings";
import type { RemovalPlan, RetagOutcome, RetagPlan } from "./types";

const PLAN_DELAY_MS = 300;
/** Notes listed by title in the report; the rest are counted. */
const LISTED = 50;

const dialog = el("retag-dialog") as HTMLDialogElement;
const form = el("retag-form") as HTMLFormElement;
const title = el("retag-title");
const nameRow = el("retag-name-row");
const nameInput = el("retag-name") as HTMLInputElement;
const help = el("retag-help");
const report = el("retag-report");
const summary = el("retag-summary");
const list = el("retag-notes") as HTMLUListElement;
const errorText = el("retag-error");
const undoButton = el("retag-undo") as HTMLButtonElement;
const removeButton = el("retag-remove") as HTMLButtonElement;
const cancelButton = el("retag-cancel") as HTMLButtonElement;
const startButton = el("retag-start") as HTMLButtonElement;

/** The last change of a tag in all notes, which Undo puts back. */
type LastChange = { kind: "rename"; old: string; new: string } | { kind: "remove"; tag: string };

export function createRetag(options: {
  /** Saves the open note, as the change reads the files. */
  beforeChange: () => Promise<void>;
  /** Notes and smart folders changed: `from` was renamed to `to`, or removed if `to` is null. */
  changed: (from: string, to: string | null) => void;
  status: (message: string) => void;
}): {
  /** Opens the dialog for the tag `name` (without `#`). */
  open: (name: string) => void;
  /** Forgets the last change, e.g. for another vault. */
  reset: () => void;
} {
  let old = "";
  let mode: "rename" | "remove" = "rename";
  let plan: RetagPlan | null = null;
  let removal: RemovalPlan | null = null;
  let planTimer: number | undefined;
  /** Counts plan requests, so an older answer never replaces a newer one. */
  let asked = 0;
  let busy = false;
  /** The change Undo puts back, while the app runs. */
  let last: LastChange | null = null;

  const showError = (message: string | null): void => {
    errorText.hidden = message === null;
    errorText.textContent = message ?? "";
  };

  const item = (text: string, muted = false): HTMLLIElement => {
    const li = document.createElement("li");
    li.textContent = text;
    if (muted) li.className = "muted";
    return li;
  };

  /** The notes by title, the first {@link LISTED} of them. */
  const noteItems = (titles: string[]): HTMLLIElement[] => {
    const items = titles.slice(0, LISTED).map((n) => item(n));
    if (titles.length > LISTED) items.push(item(t.retag.more(titles.length - LISTED), true));
    return items;
  };

  const showPlan = (p: RetagPlan): void => {
    plan = p;
    const tags = p.notes.reduce((sum, n) => sum + n.occurrences, 0);
    const parts: string[] = [];
    if (p.notes.length > 0) parts.push(t.retag.summary(p.notes.length, tags));
    if (p.folders.length > 0) parts.push(t.retag.folders(p.folders.length));
    if (p.captureTag) parts.push(t.retag.captureTag(p.captureTag.old, p.captureTag.renamed));
    if (p.merge && parts.length > 0) parts.push(t.retag.merge(p.old, p.new));
    if (parts.length === 0) parts.push(t.retag.nothing);
    summary.textContent = parts.join(" ");
    const items = noteItems(p.notes.map((n) => n.title));
    for (const f of p.folders) {
      items.push(item(t.retag.folder(f.name, f.query, f.renamed)));
    }
    for (const s of p.skipped) items.push(item(t.retag.notRead(s.title, s.reason), true));
    list.replaceChildren(...items);
    report.hidden = false;
    startButton.disabled = p.notes.length === 0 && p.folders.length === 0 && p.captureTag === null;
  };

  /** The report of ADR-0065 rule 7: what goes, and what stays. */
  const showRemoval = (p: RemovalPlan): void => {
    removal = p;
    const parts: string[] = [];
    if (p.notes.length > 0) {
      parts.push(t.retag.removeSummary(p.notes.length, p.tags));
      if (p.words > 0) parts.push(t.retag.words(p.words, p.tags));
    } else {
      parts.push(t.retag.nothingToRemove(p.tag));
    }
    if (p.subtags.length > 0) parts.push(t.retag.subtagsStay(p.subtags));
    if (p.folders.length > 0) parts.push(t.retag.foldersStay(p.tag, p.folders.length));
    if (p.captureTag) parts.push(t.retag.captureTagStays(p.tag));
    summary.textContent = parts.join(" ");
    const items = noteItems(p.notes.map((n) => n.title));
    for (const f of p.folders) items.push(item(t.retag.folderStays(f.name, f.query), true));
    for (const s of p.skipped) items.push(item(t.retag.notRead(s.title, s.reason), true));
    list.replaceChildren(...items);
    report.hidden = false;
    startButton.disabled = p.notes.length === 0;
  };

  const showOutcome = (done: RetagOutcome, undo: boolean, removed: boolean): void => {
    const parts = [
      done.changed.length > 0
        ? (undo ? t.retag.undoneIn : removed ? t.retag.removedIn : t.retag.renamedIn)(
            done.changed.length,
          )
        : undo
          ? t.retag.noneUndone
          : removed
            ? t.retag.noneRemoved
            : t.retag.noneRenamed,
    ];
    if (done.folders > 0) parts.push(t.retag.foldersChanged(done.folders));
    if (done.captureTag !== null) parts.push(t.retag.captureTagChanged(done.captureTag));
    if (done.skipped.length > 0) parts.push(t.retag.leftAsIs(done.skipped.length));
    summary.textContent = parts.join(" ");
    const items = done.skipped.map((s) => item(t.retag.skipped(s.title, s.reason)));
    if (done.foldersError !== null) {
      items.push(item(t.retag.foldersError(done.foldersError)));
    }
    if (done.captureTagError !== null) {
      items.push(item(t.retag.captureTagError(done.captureTagError)));
    }
    list.replaceChildren(...items);
    report.hidden = false;
  };

  const ask = async (): Promise<void> => {
    const asking = ++asked;
    const name = nameInput.value.trim().replace(/^#+/, "");
    if (name === "") {
      plan = null;
      report.hidden = true;
      showError(null);
      startButton.disabled = true;
      return;
    }
    try {
      const p = await invoke<RetagPlan>("plan_tag_rename", { old, new: name });
      if (asking !== asked) return;
      showError(null);
      showPlan(p);
    } catch (e) {
      if (asking !== asked) return;
      plan = null;
      report.hidden = true;
      startButton.disabled = true;
      showError(asError(e).message);
    }
  };

  const askRemoval = async (): Promise<void> => {
    const asking = ++asked;
    try {
      const p = await invoke<RemovalPlan>("plan_tag_removal", { tag: old });
      if (asking !== asked) return;
      showError(null);
      showRemoval(p);
      (startButton.disabled ? cancelButton : startButton).focus();
    } catch (e) {
      if (asking !== asked) return;
      removal = null;
      report.hidden = true;
      startButton.disabled = true;
      showError(asError(e).message);
    }
  };

  const undoLabel = (change: LastChange): string =>
    change.kind === "rename"
      ? t.retag.undoLast(change.old, change.new)
      : t.retag.undoRemoval(change.tag);

  /** The form before a rename: name field, Rename and Cancel. */
  const showForm = (): void => {
    mode = "rename";
    title.textContent = t.retag.title(old);
    nameRow.hidden = false;
    nameInput.disabled = false;
    help.hidden = false;
    startButton.hidden = false;
    startButton.disabled = true;
    startButton.textContent = t.retag.start;
    startButton.classList.remove("danger");
    cancelButton.textContent = t.common.cancel;
    undoButton.hidden = last === null;
    undoButton.textContent = last === null ? t.common.undo : undoLabel(last);
    removeButton.hidden = false;
    report.hidden = true;
    showError(null);
  };

  /** The form before a removal: its report, Remove and Cancel. */
  const showRemovalForm = (): void => {
    mode = "remove";
    window.clearTimeout(planTimer);
    plan = null;
    removal = null;
    title.textContent = t.retag.removeTitle(old);
    nameRow.hidden = true;
    help.hidden = true;
    undoButton.hidden = true;
    removeButton.hidden = true;
    startButton.hidden = false;
    startButton.disabled = true;
    startButton.textContent = t.retag.remove;
    startButton.classList.add("danger");
    summary.textContent = t.retag.planning;
    list.replaceChildren();
    report.hidden = false;
    showError(null);
    // Until the report is there, Remove is disabled and cannot take the focus.
    cancelButton.focus();
    void askRemoval();
  };

  /** After a change or undo: the result, Done, and Undo if it can be undone. */
  const showDone = (): void => {
    nameInput.disabled = true;
    help.hidden = true;
    startButton.hidden = true;
    removeButton.hidden = true;
    cancelButton.textContent = t.common.done;
    undoButton.hidden = last === null;
    undoButton.textContent = t.common.undo;
    (last === null ? cancelButton : undoButton).focus();
  };

  nameInput.addEventListener("input", () => {
    window.clearTimeout(planTimer);
    startButton.disabled = true;
    planTimer = window.setTimeout(() => void ask(), PLAN_DELAY_MS);
  });

  const rename = async (): Promise<void> => {
    window.clearTimeout(planTimer);
    if (plan === null || plan.new !== nameInput.value.trim().replace(/^#+/, "")) {
      await ask();
    }
    const p = plan;
    if (p === null || startButton.disabled) return;
    startButton.disabled = true;
    try {
      await options.beforeChange();
      const done = await invoke<RetagOutcome>("rename_tag", { plan: p });
      last =
        done.changed.length > 0 || done.folders > 0 || done.captureTag !== null
          ? { kind: "rename", old: p.old, new: p.new }
          : null;
      showOutcome(done, false, false);
      showDone();
      options.changed(p.old, p.new);
      options.status(t.retag.renamed(p.old, p.new));
    } catch (e) {
      showError(asError(e).message);
      startButton.disabled = false;
    }
  };

  const remove = async (): Promise<void> => {
    const p = removal;
    if (p === null || startButton.disabled) return;
    startButton.disabled = true;
    try {
      await options.beforeChange();
      const done = await invoke<RetagOutcome>("remove_tag", { plan: p });
      last = done.changed.length > 0 ? { kind: "remove", tag: p.tag } : null;
      showOutcome(done, false, true);
      showDone();
      options.changed(p.tag, null);
      options.status(t.retag.removed(p.tag));
    } catch (e) {
      showError(asError(e).message);
      startButton.disabled = false;
    }
  };

  form.addEventListener("submit", (event) => {
    event.preventDefault();
    if (busy || startButton.hidden) return;
    busy = true;
    void (mode === "remove" ? remove() : rename()).finally(() => {
      busy = false;
    });
  });

  removeButton.addEventListener("click", () => {
    if (!busy) showRemovalForm();
  });

  undoButton.addEventListener("click", () => {
    void (async () => {
      const undoing = last;
      if (busy || undoing === null) return;
      busy = true;
      undoButton.disabled = true;
      try {
        await options.beforeChange();
        const done = await invoke<RetagOutcome>("undo_tag_change");
        last = null;
        showOutcome(done, true, false);
        showDone();
        if (undoing.kind === "rename") {
          options.changed(undoing.new, undoing.old);
          options.status(t.retag.undone(undoing.old));
        } else {
          options.changed(undoing.tag, null);
          options.status(t.retag.removalUndone(undoing.tag));
        }
      } catch (e) {
        showError(asError(e).message);
      } finally {
        busy = false;
        undoButton.disabled = false;
      }
    })();
  });

  cancelButton.addEventListener("click", () => {
    dialog.close();
  });
  dialog.addEventListener("close", () => {
    window.clearTimeout(planTimer);
    asked++;
    plan = null;
    removal = null;
  });

  return {
    open(name) {
      old = name;
      plan = null;
      removal = null;
      nameInput.value = name;
      showForm();
      dialog.showModal();
      nameInput.select();
    },
    reset() {
      last = null;
      if (dialog.open) dialog.close();
    },
  };
}
