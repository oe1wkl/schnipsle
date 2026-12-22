// SPDX-License-Identifier: Apache-2.0
// Search field, smart folders and tag tree above the note list (ADR-0008,
// ADR-0009, ADR-0018).
//
// On wide windows they are a column of their own, with "All notes" and the
// trash (ADR-0068). They choose what the note list shows: all notes, a tag folder, the untagged
// notes, a smart folder, or search results. "Save" next to the search field
// keeps a search as a smart folder (smart-folders.ts). The tag tree loads a folder's subfolders when it
// is opened: hierarchy levels (`#projekte` › `tuner`) and combinations with
// other tags (`∩ #cw`), each with its note count; it remembers which folders
// are open across refreshes. A tag's ✎ opens its rename (retag.ts).
import { invoke } from "@tauri-apps/api/core";

import { asError, el } from "./dom";
import { createSmartFolders, type FolderSort, type SmartFolder } from "./smart-folders";
import { roving } from "./keys";
import { t } from "./strings";

/** A tag folder (schnipsle-core `TagFolder`). */
interface TagFolder {
  keys: string[];
  name: string;
  kind: "tag" | "hierarchy" | "combination";
  count: number;
}

/** What the note list shows. */
export type ListFilter =
  | { kind: "all" }
  | { kind: "tag"; keys: string[]; label: string }
  | { kind: "untagged" }
  | { kind: "smart"; folder: SmartFolder }
  | { kind: "search"; query: string };

const SEARCH_DELAY_MS = 250;

const search = el("search") as HTMLInputElement;
const saveSearch = el("save-search") as HTMLButtonElement;
const tree = el("tag-tree") as HTMLUListElement;
const tagsPanel = el("tags-panel") as HTMLDetailsElement;
const smartPanel = el("smart-panel") as HTMLDetailsElement;
const allNotes = el("all-notes") as HTMLButtonElement;
const trash = el("sidebar-trash") as HTMLButtonElement;
roving(tree, {
  items: "button.tag-name",
  row: ".tag-row",
  tree: true,
  skip: ".tag-toggle",
});

const pathKey = (keys: string[]): string => keys.join("\u0000");

/**
 * Creates the sidebar; `onFilter` is called whenever the filter changes,
 * `onError` when a change to the smart folders failed.
 */
export function createSidebar(
  onFilter: (filter: ListFilter) => void,
  onError: (message: string) => void,
  rename: {
    /** Whether tags can be renamed now (not in a read-only vault). */
    can: () => boolean;
    /** The user asked to rename the tag `name` (without `#`). */
    open: (name: string) => void;
  },
  /** The order chosen for search results; `null` for the best first. */
  searchSort: () => FolderSort | null,
): {
  /** Reloads smart folders and the tag tree, keeping open folders open. */
  refresh: () => Promise<void>;
  /** Counts the smart folders' notes again, e.g. after a save. */
  refreshCounts: () => Promise<void>;
  /** Clears search and selection, e.g. for another vault. */
  reset: () => void;
  /** Enables or disables search and tags (no vault open). */
  setEnabled: (on: boolean) => void;
  /** The filter in effect. */
  filter: () => ListFilter;
  /** `true` if smart folders can be changed. */
  foldersEditable: () => boolean;
  /** Changes the order of a smart folder; the list follows. */
  sortFolder: (id: string, sort: FolderSort) => Promise<void>;
  /** Back to all notes. */
  showAll: () => void;
  /** Marks the trash as what the list shows, or no longer. */
  setTrash: (on: boolean) => void;
  /** Opens the tag panel (phone: the Tags view). */
  openTags: () => void;
  /** After the tag `from` was renamed to `to`: the list and open folders follow it. */
  retagged: (from: string, to: string) => void;
} {
  let filter: ListFilter = { kind: "all" };
  /** The filter to return to when the search field is cleared. */
  let beforeSearch: ListFilter = { kind: "all" };
  const open = new Set<string>();
  let searchTimer: number | undefined;
  /** The list shows the trash; the filter waits until it no longer does. */
  let inTrash = false;

  const select = (next: ListFilter): void => {
    filter = next;
    markSelected();
    saveSearch.hidden = next.kind !== "search" || !smartFolders.editable();
    onFilter(next);
  };

  const smartFolders = createSmartFolders({
    onSelect: (folder) => {
      // The list shows the folder, not the search it may have been saved from.
      search.value = "";
      window.clearTimeout(searchTimer);
      beforeSearch = { kind: "smart", folder };
      select(beforeSearch);
    },
    selectedId: () => (filter.kind === "smart" && !inTrash ? filter.folder.id : null),
    onRefresh: (folders) => {
      // The selected folder changed or went away, here or on another device.
      if (filter.kind !== "smart") return;
      const shown = filter.folder;
      const now = folders.find((f) => f.id === shown.id);
      if (!now) select({ kind: "all" });
      else if (now.name !== shown.name || now.query !== shown.query || now.sort !== shown.sort) {
        select({ kind: "smart", folder: now });
      }
    },
    onError,
  });

  const markSelected = (): void => {
    const shown = inTrash ? "trash" : filter.kind;
    const selected =
      shown === "untagged"
        ? shown
        : filter.kind === "tag" && !inTrash
          ? pathKey(filter.keys)
          : null;
    mark(allNotes, shown === "all");
    mark(trash, shown === "trash");
    for (const button of tree.querySelectorAll<HTMLButtonElement>("button.tag-name")) {
      mark(button, button.dataset["path"] === selected);
    }
    smartFolders.markSelected();
  };

  /** One folder: a toggle for its subfolders, its name and count. */
  const node = (folder: TagFolder, depth: number): HTMLLIElement => {
    const item = document.createElement("li");
    item.setAttribute("role", "treeitem");
    const row = document.createElement("div");
    row.className = "tag-row";
    row.style.paddingLeft = `${String(depth * 14)}px`;

    const toggle = document.createElement("button");
    toggle.type = "button";
    toggle.className = "tag-toggle";
    const name = document.createElement("button");
    name.type = "button";
    name.className = "tag-name";
    name.dataset["path"] = pathKey(folder.keys);
    const label = labelOf(folder);
    name.textContent = label;
    if (folder.kind === "combination") name.title = t.tags.combination;
    const count = document.createElement("span");
    count.className = "tag-count";
    count.textContent = String(folder.count);
    row.append(toggle, name, count);
    if (folder.keys.length === 1 && folder.kind !== "combination" && rename.can()) {
      const edit = document.createElement("button");
      edit.type = "button";
      edit.className = "row-action";
      edit.textContent = "✎";
      edit.title = t.tags.rename;
      edit.setAttribute("aria-label", t.tags.renameTag(folder.name));
      edit.addEventListener("click", () => {
        rename.open(folder.name);
      });
      row.append(edit);
    }

    const children = document.createElement("ul");
    children.setAttribute("role", "group");
    item.append(row, children);

    const key = pathKey(folder.keys);
    const setOpen = async (on: boolean): Promise<void> => {
      toggle.textContent = on ? "▾" : "▸";
      toggle.setAttribute("aria-label", on ? t.tags.close(label) : t.tags.open(label));
      item.setAttribute("aria-expanded", String(on));
      if (on) open.add(key);
      else open.delete(key);
      if (!on) {
        children.replaceChildren();
        return;
      }
      const subfolders = await invoke<TagFolder[]>("tag_folders", { keys: folder.keys });
      children.replaceChildren(...subfolders.map((f) => node(f, depth + 1)));
      if (subfolders.length === 0) toggle.style.visibility = "hidden";
      markSelected();
    };
    toggle.addEventListener("click", () => void setOpen(!open.has(key)).catch(showError));
    name.addEventListener("click", () => {
      select({ kind: "tag", keys: folder.keys, label: pathLabel(folder) });
    });
    void setOpen(open.has(key)).catch(showError);
    return item;
  };

  const showError = (e: unknown): void => {
    const err = asError(e);
    const hint = document.createElement("li");
    hint.className = "muted tag-hint";
    hint.textContent = err.kind === "noIndex" ? t.tags.indexing : err.message;
    tree.replaceChildren(hint);
  };

  const refresh = async (): Promise<void> => {
    await Promise.all([smartFolders.refresh(), refreshTags()]);
    saveSearch.hidden = filter.kind !== "search" || !smartFolders.editable();
  };

  const refreshTags = async (): Promise<void> => {
    try {
      const [folders, untagged] = await Promise.all([
        invoke<TagFolder[]>("tag_folders", { keys: [] }),
        invoke<number>("untagged_count"),
      ]);
      const items = folders.map((f) => node(f, 0));
      if (untagged > 0) items.push(untaggedNode(untagged));
      if (items.length === 0) {
        const hint = document.createElement("li");
        hint.className = "muted tag-hint";
        hint.textContent = t.tags.none;
        items.push(hint);
      }
      tree.replaceChildren(...items);
      markSelected();
    } catch (e) {
      showError(e);
    }
  };

  const untaggedNode = (count: number): HTMLLIElement => {
    const item = document.createElement("li");
    item.setAttribute("role", "treeitem");
    const row = document.createElement("div");
    row.className = "tag-row";
    const spacer = document.createElement("span");
    spacer.className = "tag-toggle";
    const name = document.createElement("button");
    name.type = "button";
    name.className = "tag-name untagged";
    name.dataset["path"] = "untagged";
    name.textContent = t.tags.untagged;
    name.addEventListener("click", () => {
      select({ kind: "untagged" });
    });
    const badge = document.createElement("span");
    badge.className = "tag-count";
    badge.textContent = String(count);
    row.append(spacer, name, badge);
    item.append(row);
    return item;
  };

  search.addEventListener("input", () => {
    window.clearTimeout(searchTimer);
    searchTimer = window.setTimeout(() => {
      const query = search.value.trim();
      if (query === "") {
        select(beforeSearch);
        return;
      }
      if (filter.kind !== "search") beforeSearch = filter;
      select({ kind: "search", query });
    }, SEARCH_DELAY_MS);
  });
  saveSearch.addEventListener("click", () => {
    if (filter.kind === "search") {
      smartFolders.saveSearch(filter.query, searchSort() ?? "modified-desc");
    }
  });
  search.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && search.value !== "") {
      search.value = "";
      window.clearTimeout(searchTimer);
      select(beforeSearch);
    }
  });

  const showAll = (): void => {
    search.value = "";
    window.clearTimeout(searchTimer);
    beforeSearch = { kind: "all" };
    select(beforeSearch);
  };
  allNotes.addEventListener("click", showAll);
  markSelected();

  return {
    refresh,
    refreshCounts: smartFolders.refreshCounts,
    reset() {
      search.value = "";
      open.clear();
      filter = { kind: "all" };
      beforeSearch = filter;
      tree.replaceChildren();
      smartFolders.reset();
      saveSearch.hidden = true;
      markSelected();
    },
    setEnabled(on) {
      search.disabled = !on;
    },
    filter: () => filter,
    foldersEditable: smartFolders.editable,
    sortFolder: smartFolders.setSort,
    showAll,
    setTrash(on) {
      inTrash = on;
      markSelected();
    },
    openTags() {
      smartPanel.open = true;
      tagsPanel.open = true;
    },
    retagged(from, to) {
      const follow = renamedKey(tagKey(from), tagKey(to));
      for (const path of [...open]) {
        const keys = path.split("\u0000");
        const moved = keys.map(follow);
        if (moved.some((k, i) => k !== keys[i])) {
          open.delete(path);
          open.add(pathKey(moved));
        }
      }
      if (filter.kind === "tag") {
        const shown = filter.keys;
        const keys = shown.map(follow);
        if (keys.some((k, i) => k !== shown[i])) {
          const label = keys.map((k) => `#${k}`).join(" ∩ ");
          beforeSearch = { kind: "tag", keys, label };
          select(beforeSearch);
        }
      }
    },
  };
}

/** Marks a row as the one the list shows, or not. */
function mark(row: HTMLElement, on: boolean): void {
  if (on) row.setAttribute("aria-current", "true");
  else row.removeAttribute("aria-current");
}

/** A tag's key (format.md §5.3): NFC, then lowercase. */
function tagKey(name: string): string {
  return name.normalize("NFC").toLowerCase();
}

/** Maps a tag key to where a rename of `from` to `to` moved it. */
function renamedKey(from: string, to: string): (key: string) => string {
  return (key) => {
    if (key === from) return to;
    return key.startsWith(`${from}/`) ? `${to}${key.slice(from.length)}` : key;
  };
}

/** A folder's name in the tree: the tag, its last level, or the added tag. */
function labelOf(folder: TagFolder): string {
  switch (folder.kind) {
    case "tag":
      return `#${folder.name}`;
    case "hierarchy":
      return folder.name.split("/").pop() ?? folder.name;
    case "combination":
      return `∩ #${folder.name}`;
  }
}

/** A folder's full name for the list header: `#radio ∩ #cw`. */
function pathLabel(folder: TagFolder): string {
  // Earlier keys are normalized; the folder's own name has its spelling.
  return [...folder.keys.slice(0, -1).map((k) => `#${k}`), `#${folder.name}`].join(" ∩ ");
}
