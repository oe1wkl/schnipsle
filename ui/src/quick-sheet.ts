// SPDX-License-Identifier: Apache-2.0
// The quick entry sheet on the iPhone and iPad (ADR-0064 rules 6 and 8), where
// no window can show over other apps: the form of entry-form.ts over the main
// page. New's menu opens it, and a schnipsle://new link opens it filled in.
// Closing it keeps what it holds; Save closes it too. A page loaded anew while
// the sheet is open, as the dev server does when the app comes back, opens it again.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { el } from "./dom";
import { createEntryForm, type EntryForm } from "./entry-form";

export interface QuickSheet {
  /** New › Quick Entry…; call it from the tap, so that the keyboard comes up. */
  open(): void;
  /** Opens the sheet if a link waits for it, or if it was open when the page
   * was loaded anew. Call it when a vault has opened. */
  vaultOpened(): Promise<void>;
}

export interface QuickSheetHooks {
  /** Whether a vault is open. */
  vaultIsOpen: () => boolean;
  /** Says that a link waits until a vault is open. */
  linkWaits: () => void;
}

const sheet = el("quick-sheet") as HTMLDialogElement;

/** Set in the session's storage while the sheet is open: it outlives the page, not the app. */
const OPEN = "quick-sheet-open";

export function createQuickSheet(hooks: QuickSheetHooks): QuickSheet {
  // Made when first needed: the Mac's main page has no sheet.
  let form: EntryForm | null = null;

  /** The room above the on-screen keyboard, so that Save stays in view. */
  function fit(): void {
    const view = window.visualViewport;
    if (!view) return;
    sheet.style.setProperty("--sheet-top", `${String(view.offsetTop)}px`);
    sheet.style.setProperty("--sheet-room", `${String(view.height)}px`);
  }
  window.visualViewport?.addEventListener("resize", fit);
  window.visualViewport?.addEventListener("scroll", fit);

  function show(): EntryForm {
    form ??= createEntryForm(el("quick-sheet-form"), sheet, {
      close: () => {
        sheet.close();
      },
      saved: () => {
        sheet.close();
      },
    });
    fit();
    if (!sheet.open) sheet.showModal();
    sessionStorage.setItem(OPEN, "1");
    return form;
  }

  sheet.addEventListener("close", () => {
    sessionStorage.removeItem(OPEN);
  });
  el("quick-sheet-close").addEventListener("click", () => {
    sheet.close();
  });

  const openAsKept = (): void => {
    // Without the keyboard, so that the whole entry can be checked.
    void show().refresh();
  };
  void listen("quick-entry-link", () => {
    if (hooks.vaultIsOpen()) openAsKept();
    else hooks.linkWaits();
  });

  return {
    open() {
      const shown = show();
      shown.focusField();
      void shown.refresh();
    },
    async vaultOpened() {
      const wasOpen = sessionStorage.getItem(OPEN) !== null;
      if (wasOpen || (await invoke<boolean>("quick_entry_link_waits"))) openAsKept();
    },
  };
}
