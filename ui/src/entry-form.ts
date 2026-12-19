// SPDX-License-Identifier: Apache-2.0
// The quick entry form (ADR-0064 rule 6): a title, text, tags and files, saved
// as one note with Save (⌘Return). On the Mac it fills a window of its own
// over every other app (quick-entry.ts), on the iPhone and iPad a sheet
// (quick-sheet.ts).
//
// What it holds is kept on this device as it is typed, so closing it and
// quitting keep it; only Save and Discard empty it. The tags field starts with
// the vault's inbox tag, which can be removed for one note. Text dragged from
// another app goes into the field it is dropped on; files dropped anywhere on
// the form, and pictures or files pasted into it, are copied by the app and
// kept with the entry until it is saved or discarded. Pictures show small in
// the list of files.
//
// A schnipsle://new link (ADR-0064 rule 8) opens the form and fills in the
// title, text, tags and a line with the page's address, if it holds nothing
// yet; else the entry stays and the form says the link was not taken. Only
// Save writes the note.
/// <reference types="vite/client" />
import { invoke } from "@tauri-apps/api/core";

import markup from "./entry-form.html?raw";
import { asError } from "./errors";
import { fileName as pastedName, imageType } from "./images";
import { applyStrings, t } from "./strings";
import type { NewLink, QuickEntryDraft, QuickEntryState } from "./types";

export interface EntryFormHooks {
  /** Closes the form, which keeps what it holds. */
  close: () => void;
  /** The note is written; the app closes the Mac's panel itself. */
  saved?: () => void;
  /** The system's file dialog; without it the page's own file picker opens. */
  pickFiles?: () => Promise<string[]>;
}

export interface EntryForm {
  /** Reads the vault Save writes to, what a link brought and, the first time,
   * the entry kept from before. Call it whenever the form shows. */
  refresh: () => Promise<void>;
  /** Gives the keyboard to the field where typing goes on. */
  focusField: () => void;
}

/** Puts the form at the end of `host`. Keys, drops and pastes anywhere in
 * `scope` are the form's. */
export function createEntryForm(
  host: HTMLElement,
  scope: HTMLElement,
  hooks: EntryFormHooks,
): EntryForm {
  const template = document.createElement("template");
  template.innerHTML = markup;
  applyStrings(template.content);
  host.append(template.content);

  function el(id: string): HTMLElement {
    const found = document.getElementById(id);
    if (!found) throw new Error(`missing #${id}`);
    return found;
  }

  const form = el("qe-form") as HTMLFormElement;
  const title = el("qe-title") as HTMLInputElement;
  const url = el("qe-url") as HTMLInputElement;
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
  const pick = el("qe-pick") as HTMLInputElement;

  /** The paths of the copies of the files on the form. */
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
    return {
      title: title.value,
      text: text.value,
      tags: tags.value,
      files: [...files],
      url: url.value,
    };
  }

  function hasContent(): boolean {
    return (
      title.value.trim() !== "" ||
      text.value.trim() !== "" ||
      url.value.trim() !== "" ||
      files.length > 0
    );
  }

  /** The address line shows only when it holds one, from a link or kept from before. */
  function showUrl(): void {
    url.hidden = url.value === "";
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
    for (const field of [title, url, text, tags]) field.readOnly = busy;
  }

  // What is typed is kept at once, one write at a time; a change during a write
  // is written after it. Save and Discard hold it back while they run.
  let keeping: Promise<void> | null = null;
  let dirty = false;
  /** The last write worked. */
  let kept = false;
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
          kept = true;
        } catch (e) {
          kept = false;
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

  /** Object URLs of the pictures on the form, read from their copies. */
  const thumbnails = new Map<string, Promise<string | null>>();

  /** A small picture for a file on the form that is one, else nothing. */
  function thumbnail(path: string): HTMLImageElement | null {
    const type = imageType(path);
    if (type === undefined) return null;
    let url = thumbnails.get(path);
    if (!url) {
      url = invoke<ArrayBuffer>("read_quick_entry_file", { path }).then(
        (bytes) => URL.createObjectURL(new Blob([bytes], { type })),
        () => null,
      );
      thumbnails.set(path, url);
    }
    const image = document.createElement("img");
    image.className = "qe-thumb";
    image.alt = ""; // the name follows
    image.hidden = true;
    image.addEventListener("load", () => {
      image.hidden = false;
    });
    void url.then((src) => {
      if (src !== null) image.src = src;
    });
    return image;
  }

  /** Lets go of the pictures of files no longer on the form. */
  function forgetThumbnails(): void {
    for (const [path, url] of thumbnails) {
      if (files.includes(path)) continue;
      thumbnails.delete(path);
      void url.then((src) => {
        if (src !== null) URL.revokeObjectURL(src);
      });
    }
  }

  function showFiles(): void {
    forgetThumbnails();
    fileList.replaceChildren(
      ...files.map((path) => {
        const item = document.createElement("li");
        const image = thumbnail(path);
        if (image) item.append(image);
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

  /** The files dropped or pasted, and the names of folders, which are not taken. */
  function filesOf(data: DataTransfer): { taken: File[]; folders: string[] } {
    const folders: string[] = [];
    const taken: File[] = [];
    for (const item of Array.from(data.items)) {
      if (item.kind !== "file") continue;
      const file = item.getAsFile();
      if (!file) continue;
      if (item.webkitGetAsEntry()?.isDirectory) folders.push(file.name);
      else taken.push(file);
    }
    return { taken, folders };
  }

  /** Copies the files dropped or pasted; read from the event at once, as they must be. */
  async function addTaken({ taken, folders }: { taken: File[]; folders: string[] }): Promise<void> {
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
            { headers: { "x-name": encodeURIComponent(pastedName(file)) } },
          );
          addFiles([path]);
        } catch (e) {
          problems.push(t.quickEntry.notAdded(pastedName(file), asError(e).message));
        }
      }
    } finally {
      adding--;
      update();
    }
    showError(problems.length > 0 ? problems.join(" ") : null);
  }

  /** Empties the form after Save or Discard; the tags field starts over. */
  function clear(): void {
    title.value = "";
    text.value = "";
    url.value = "";
    showUrl();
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
    if (saved) hooks.saved?.();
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
        if (url.value === "") url.value = kept.url;
        if (tags.value === "") tags.value = kept.tags;
        files = [...kept.files, ...files];
      } else if (tags.value === "") {
        tags.value = state.newTags;
      }
      showFiles();
      showUrl();
      held = false;
      if (hasContent()) keep();
    } else if (!hasContent() && tags.value === newTags) {
      // The vault or its inbox tag changed while the form was closed.
      tags.value = state.newTags;
    }
    newTags = state.newTags;
    if (state.link && state.linkNumber !== null) void takeLink(state.link, state.linkNumber);
    writable = state.vault !== null && state.readOnly === null;
    if (state.vault === null) where.textContent = t.quickEntry.noVault;
    else if (state.readOnly !== null) where.textContent = t.quickEntry.readOnly(state.readOnly);
    else where.textContent = t.quickEntry.into(state.vault);
    update();
  }

  /** Fills in an empty panel with what a link brought; an entry not saved yet stays. */
  async function takeLink(link: NewLink, number: number): Promise<void> {
    const same = title.value === link.title && text.value === link.text && url.value === link.url;
    if (hasContent() && !same) {
      showError(t.quickEntry.linkNotTaken);
    } else {
      if (!hasContent()) fillIn(link);
      // The link waits until the entry is kept: a page loaded anew before that asks for it again.
      await keeping;
      if (!kept) return;
    }
    await invoke("quick_entry_link_done", { number });
  }

  function fillIn(link: NewLink): void {
    title.value = link.title;
    text.value = link.text;
    url.value = link.url;
    showUrl();
    // The link's tags join the field's, such as the inbox tag; none twice.
    const key = (tag: string): string => tag.replace(/^#/, "").toLowerCase();
    const have = new Set(
      tags.value
        .split(/[\s,]+/)
        .filter(Boolean)
        .map(key),
    );
    const more = link.tags.split(" ").filter((tag) => tag !== "" && !have.has(key(tag)));
    tags.value = [tags.value.trim(), ...more].filter(Boolean).join(" ");
    showError(null);
    keep();
  }

  /** Gives the keyboard to the field where typing goes on. */
  function focusField(): void {
    const active = document.activeElement;
    if (active instanceof HTMLElement && form.contains(active) && active !== save) return;
    (title.value.trim() === "" && text.value.trim() === "" ? title : text).focus();
  }

  for (const field of [title, url, text, tags]) {
    field.addEventListener("input", () => {
      keep();
    });
  }
  // Return in the title or the address goes on to the text; ⌘Return saves
  // from anywhere.
  for (const field of [title, url]) {
    field.addEventListener("keydown", (event) => {
      if (event.key === "Enter" && !event.metaKey && !event.ctrlKey && !event.isComposing) {
        event.preventDefault();
        text.focus();
      }
    });
  }
  tags.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !event.metaKey && !event.ctrlKey) event.preventDefault();
  });
  scope.addEventListener("keydown", (event) => {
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
        hooks.close();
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

  const pickFiles = hooks.pickFiles;
  add.addEventListener("click", () => {
    if (!pickFiles) {
      pick.click();
      return;
    }
    void (async () => {
      adding++;
      update();
      try {
        addFiles(await pickFiles());
        showError(null);
      } catch (e) {
        showError(asError(e).message);
      } finally {
        adding--;
        update();
      }
    })();
  });

  pick.addEventListener("change", () => {
    const taken = Array.from(pick.files ?? []);
    pick.value = "";
    if (taken.length > 0 && !busy) void addTaken({ taken, folders: [] });
  });

  // Files are taken anywhere on the form, in the capture phase so that a text
  // field does not take them as text; other drags go to the field they are over.
  const carriesFiles = (event: DragEvent): boolean =>
    event.dataTransfer?.types.includes("Files") === true;
  scope.addEventListener(
    "dragover",
    (event) => {
      if (!carriesFiles(event)) return;
      event.preventDefault();
      if (event.dataTransfer) event.dataTransfer.dropEffect = busy ? "none" : "copy";
      form.classList.add("drop-files");
    },
    true,
  );
  scope.addEventListener("dragleave", (event) => {
    if (event.relatedTarget === null) form.classList.remove("drop-files");
  });
  scope.addEventListener(
    "drop",
    (event) => {
      form.classList.remove("drop-files");
      if (!carriesFiles(event) || !event.dataTransfer) return;
      event.preventDefault();
      event.stopPropagation();
      if (!busy) void addTaken(filesOf(event.dataTransfer));
    },
    true,
  );
  // A picture or a file pasted (⌘V) joins the files, as in a note; text pastes
  // into the field as usual.
  scope.addEventListener(
    "paste",
    (event) => {
      if (!event.clipboardData) return;
      const pasted = filesOf(event.clipboardData);
      if (pasted.taken.length + pasted.folders.length === 0) return;
      event.preventDefault();
      event.stopPropagation();
      if (!busy) void addTaken(pasted);
    },
    true,
  );

  update();
  return { refresh, focusField };
}
