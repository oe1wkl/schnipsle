// SPDX-License-Identifier: Apache-2.0
// The quick entry panel (ADR-0064 rule 6), a window of its own over every other
// app: a title, text, tags and files, saved as one note with Save (⌘Return).
// What it holds is kept on this Mac as it is typed, so Esc, ⌘W and the close
// button only hide the panel, and quitting keeps it too; only Save and Discard
// empty it. The tags field starts with the vault's inbox tag, which can be
// removed for one note. Text dragged from another app goes into the field it is
// dropped on; files dropped anywhere on the panel are copied by the app and
// kept with the entry until it is saved or discarded.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { asError } from "./errors";
import { applyStrings, t } from "./strings";
import type { QuickEntryDraft, QuickEntryState } from "./types";

applyStrings();

function el(id: string): HTMLElement {
  const found = document.getElementById(id);
  if (!found) throw new Error(`missing #${id}`);
  return found;
}

const form = el("qe-form") as HTMLFormElement;
const title = el("qe-title") as HTMLInputElement;
const text = el("qe-text") as HTMLTextAreaElement;
const tags = el("qe-tags") as HTMLInputElement;
const fileList = el("qe-file-list") as HTMLUListElement;
const add = el("qe-add") as HTMLButtonElement;
const where = el("qe-where");
const error = el("qe-error");
const confirmBox = el("qe-confirm");
const confirmYes = el("qe-confirm-yes") as HTMLButtonElement;
const confirmNo = el("qe-confirm-no") as HTMLButtonElement;
const discard = el("qe-discard") as HTMLButtonElement;
const save = el("qe-save") as HTMLButtonElement;

/** The paths of the copies of the files on the panel. */
let files: string[] = [];
/** The tags field of a new entry: the vault's inbox tag, as last told. */
let newTags = "";
/** Whether a note can be written now: a vault is open and not read-only. */
let writable = false;
/** Save or Discard runs. */
let busy = false;
/** Files being copied by the app; Save waits for them. */
let adding = 0;
/** The entry kept from before has been read. */
let loaded = false;

function draft(): QuickEntryDraft {
  return { title: title.value, text: text.value, tags: tags.value, files: [...files] };
}

function hasContent(): boolean {
  return title.value.trim() !== "" || text.value.trim() !== "" || files.length > 0;
}

function showError(message: string | null): void {
  error.textContent = message ?? "";
  error.hidden = message === null;
}

function update(): void {
  save.disabled = busy || adding > 0 || !writable || !hasContent();
  discard.disabled = busy;
  add.disabled = busy;
  // Nothing typed while Save or Discard runs can be lost.
  for (const field of [title, text, tags]) field.readOnly = busy;
}

// What is typed is kept at once, one write at a time; a change during a write
// is written after it. Save and Discard hold it back while they run.
let keeping: Promise<void> | null = null;
let dirty = false;
/** Nothing is kept: the entry is not read yet, or Save or Discard runs. */
let held = true;

function keep(): void {
  update();
  if (held) return;
  dirty = true;
  keeping ??= (async () => {
    while (dirty) {
      dirty = false;
      try {
        await invoke("keep_quick_entry", { draft: draft() });
      } catch (e) {
        showError(t.quickEntry.notKept(asError(e).message));
      }
    }
    keeping = null;
  })();
}

/** Waits until what was typed is kept, and keeps nothing more until `held` is cleared. */
async function hold(): Promise<void> {
  held = true;
  dirty = false;
  await keeping;
}

const fileName = (path: string): string => path.split(/[\\/]/).pop() ?? path;

function showFiles(): void {
  fileList.replaceChildren(
    ...files.map((path) => {
      const item = document.createElement("li");
      const name = document.createElement("span");
      name.textContent = fileName(path);
      const remove = document.createElement("button");
      remove.type = "button";
      remove.className = "qe-remove";
      remove.textContent = "×";
      const label = t.quickEntry.remove(fileName(path));
      remove.setAttribute("aria-label", label);
      remove.title = label;
      remove.addEventListener("click", () => {
        removeFile(path);
      });
      item.append(name, remove);
      return item;
    }),
  );
  fileList.hidden = files.length === 0;
}

function removeFile(path: string): void {
  if (busy) return;
  files = files.filter((f) => f !== path);
  showFiles();
  keep();
  // The copy goes once the entry without it is kept.
  void Promise.resolve(keeping).then(() =>
    invoke("unstage_quick_entry_file", { path }).catch(() => undefined),
  );
  title.focus();
}

function addFiles(paths: string[]): void {
  if (paths.length === 0) return;
  files.push(...paths);
  showFiles();
  keep();
}

/** Copies the files dropped; a folder is not taken. Reads the drop at once, as it must. */
async function dropped(data: DataTransfer): Promise<void> {
  const folders: string[] = [];
  const taken: File[] = [];
  for (const item of Array.from(data.items)) {
    if (item.kind !== "file") continue;
    const file = item.getAsFile();
    if (!file) continue;
    if (item.webkitGetAsEntry()?.isDirectory) folders.push(file.name);
    else taken.push(file);
  }
  const problems: string[] = [];
  if (folders.length > 0) problems.push(t.quickEntry.folders(folders));
  adding++;
  update();
  try {
    for (const file of taken) {
      try {
        const path = await invoke<string>(
          "stage_quick_entry_file",
          new Uint8Array(await file.arrayBuffer()),
          { headers: { "x-name": encodeURIComponent(file.name) } },
        );
        addFiles([path]);
      } catch (e) {
        problems.push(t.quickEntry.notAdded(file.name, asError(e).message));
      }
    }
  } finally {
    adding--;
    update();
  }
  showError(problems.length > 0 ? problems.join(" ") : null);
}

/** Empties the panel after Save or Discard; the tags field starts over. */
function clear(): void {
  title.value = "";
  text.value = "";
  tags.value = newTags;
  files = [];
  showFiles();
  showError(null);
}

async function saveEntry(): Promise<void> {
  update();
  if (save.disabled) return;
  busy = true;
  update();
  showError(null);
  await hold();
  let saved = false;
  try {
    // The app closes the panel once the note is written.
    await invoke("save_quick_entry", { draft: draft() });
    saved = true;
  } catch (e) {
    showError(t.quickEntry.notSaved(asError(e).message));
  }
  held = false;
  busy = false;
  if (saved) clear();
  else keep(); // what was typed during the attempt
  update();
}

function endConfirm(): void {
  confirmBox.hidden = true;
}

async function discardEntry(): Promise<void> {
  busy = true;
  update();
  await hold();
  try {
    await invoke("discard_quick_entry");
    clear();
  } catch (e) {
    showError(asError(e).message);
  }
  held = false;
  busy = false;
  update();
  title.focus();
}

/** Reads the vault Save writes to and, the first time, the entry kept from before. */
async function refresh(): Promise<void> {
  let state: QuickEntryState;
  try {
    state = await invoke<QuickEntryState>("quick_entry_state");
  } catch (e) {
    showError(asError(e).message);
    return;
  }
  if (!loaded) {
    loaded = true;
    const kept = state.draft;
    // Anything typed while it was read stays; the kept entry fills the rest.
    if (kept) {
      if (title.value === "") title.value = kept.title;
      if (text.value === "") text.value = kept.text;
      if (tags.value === "") tags.value = kept.tags;
      files = [...kept.files, ...files];
    } else if (tags.value === "") {
      tags.value = state.newTags;
    }
    showFiles();
    held = false;
    if (hasContent()) keep();
  } else if (!hasContent() && tags.value === newTags) {
    // The vault or its inbox tag changed while the panel was closed.
    tags.value = state.newTags;
  }
  newTags = state.newTags;
  writable = state.vault !== null && state.readOnly === null;
  if (state.vault === null) where.textContent = t.quickEntry.noVault;
  else if (state.readOnly !== null) where.textContent = t.quickEntry.readOnly(state.readOnly);
  else where.textContent = t.quickEntry.into(state.vault);
  update();
}

/** Gives the keyboard to the field where typing goes on. */
function focusField(): void {
  const active = document.activeElement;
  if (active instanceof HTMLElement && form.contains(active) && active !== save) return;
  (title.value.trim() === "" && text.value.trim() === "" ? title : text).focus();
}

for (const field of [title, text, tags]) {
  field.addEventListener("input", () => {
    keep();
  });
}
// Return in the title goes on to the text; ⌘Return saves from anywhere.
title.addEventListener("keydown", (event) => {
  if (event.key === "Enter" && !event.metaKey && !event.ctrlKey && !event.isComposing) {
    event.preventDefault();
    text.focus();
  }
});
tags.addEventListener("keydown", (event) => {
  if (event.key === "Enter" && !event.metaKey && !event.ctrlKey) event.preventDefault();
});
document.addEventListener("keydown", (event) => {
  if (event.isComposing) return;
  if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
    event.preventDefault();
    void saveEntry();
  } else if (event.key === "Escape") {
    event.preventDefault();
    if (!confirmBox.hidden) {
      endConfirm();
      discard.focus();
    } else {
      void invoke("close_quick_entry");
    }
  }
});
form.addEventListener("submit", (event) => {
  event.preventDefault();
  void saveEntry();
});

discard.addEventListener("click", () => {
  if (!hasContent()) {
    void discardEntry();
    return;
  }
  confirmBox.hidden = false;
  confirmNo.focus();
});
confirmNo.addEventListener("click", () => {
  endConfirm();
  discard.focus();
});
confirmYes.addEventListener("click", () => {
  endConfirm();
  void discardEntry();
});

add.addEventListener("click", () => {
  void (async () => {
    adding++;
    update();
    try {
      addFiles(await invoke<string[]>("pick_quick_entry_files"));
      showError(null);
    } catch (e) {
      showError(asError(e).message);
    } finally {
      adding--;
      update();
    }
  })();
});

// Files are taken anywhere on the panel, in the capture phase so that a text
// field does not take them as text; other drags go to the field they are over.
const carriesFiles = (event: DragEvent): boolean =>
  event.dataTransfer?.types.includes("Files") === true;
document.addEventListener(
  "dragover",
  (event) => {
    if (!carriesFiles(event)) return;
    event.preventDefault();
    if (event.dataTransfer) event.dataTransfer.dropEffect = busy ? "none" : "copy";
    form.classList.add("drop-files");
  },
  true,
);
document.addEventListener("dragleave", (event) => {
  if (event.relatedTarget === null) form.classList.remove("drop-files");
});
document.addEventListener(
  "drop",
  (event) => {
    form.classList.remove("drop-files");
    if (!carriesFiles(event) || !event.dataTransfer) return;
    event.preventDefault();
    event.stopPropagation();
    if (!busy) void dropped(event.dataTransfer);
  },
  true,
);

void listen("quick-entry-shown", () => {
  void refresh().then(focusField);
});
// A vault opened while the panel is open, for example just after the app started.
void listen("quick-entry-vault", () => {
  void refresh();
});
void refresh().then(focusField);
update();
