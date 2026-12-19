// SPDX-License-Identifier: Apache-2.0
// The quick entry panel (ADR-0064 rule 6), a window of its own over every other
// app, with the form of entry-form.ts. Esc, ⌘W and the close button only hide
// the panel; after Save the app hides it.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { createEntryForm } from "./entry-form";
import { applyStrings } from "./strings";

applyStrings();

const form = createEntryForm(document.body, document.documentElement, {
  close: () => void invoke("close_quick_entry"),
  pickFiles: () => invoke<string[]>("pick_quick_entry_files"),
});

void listen("quick-entry-shown", () => {
  void form.refresh().then(form.focusField);
});
// A vault opened while the panel is open, for example just after the app started.
void listen("quick-entry-vault", () => {
  void form.refresh();
});
void form.refresh().then(form.focusField);
