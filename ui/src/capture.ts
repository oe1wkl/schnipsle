// SPDX-License-Identifier: Apache-2.0
// Quick capture (ADR-0064): New Note from Clipboard (⌃⌘V), files given to
// the app (dropped on its Dock icon or opened with it), files dropped on the
// note list, what "New Schnipsle Note" in the Services menu sent, and what was
// shared to Schnipsle from other apps. Each way
// in only collects what to capture; the core writes the notes, with the
// vault's tag of captured notes. More than ten files at once are made into
// notes only after the user agrees. The status line says what was made; the
// first note made opens.
import { invoke } from "@tauri-apps/api/core";

import { asError, el, setStatus } from "./dom";
import { t } from "./strings";
import type { CaptureReport, CapturedNote } from "./types";

/** More files than this at once wait for the user's OK (ADR-0064 rule 3). */
const ASK_ABOVE = 10;

export interface CaptureHooks {
  vaultIsOpen: () => boolean;
  /** Whether notes can be made now: a vault is open and not read-only. */
  canWrite: () => boolean;
  /** Shows what was made: the list again, and the first note opened. */
  showMade: (first: CapturedNote) => Promise<void>;
  /** Shows the list again; the open note stays. */
  showList: () => Promise<void>;
}

export interface Capture {
  /** File › New Note from Clipboard. */
  fromClipboard(): Promise<void>;
  /** The files given to the app, if any wait. */
  givenFiles(): Promise<void>;
  /** What Services sent, if anything waits. */
  served(): Promise<void>;
  /** What the share extension left, if anything waits. */
  shared(): Promise<void>;
  /** Files dropped on the note list. */
  dropped(data: DataTransfer): Promise<void>;
}

const dialog = el("capture-dialog") as HTMLDialogElement;
const dialogTitle = el("capture-title");
const dialogText = el("capture-text");
const yes = el("capture-yes") as HTMLButtonElement;
const waiting = el("shared-waiting");
const waitingText = el("shared-waiting-text");

/** Asks whether `n` files become notes; true if the user agrees. */
function askMany(n: number): Promise<boolean> {
  dialogTitle.textContent = t.capture.manyTitle(n);
  dialogText.textContent = t.capture.manyText(n);
  return new Promise((resolve) => {
    let agreed = false;
    const onYes = (): void => {
      agreed = true;
      dialog.close();
    };
    yes.addEventListener("click", onYes, { once: true });
    dialog.addEventListener(
      "close",
      () => {
        yes.removeEventListener("click", onYes);
        resolve(agreed);
      },
      { once: true },
    );
    dialog.showModal();
  });
}

/** What did not become notes, with why. */
function failures(report: CaptureReport): string {
  return report.failed.map((f) => t.capture.failure(f.name, f.message)).join("; ");
}

/** The status line's text for what a capture made. */
function reportText(report: CaptureReport): string {
  const parts: string[] = [];
  const [first] = report.notes;
  if (report.notes.length === 1 && first) {
    parts.push(t.capture.made(first.title));
    if (first.alsoIn.length > 0) parts.push(t.capture.alsoIn(first.alsoIn));
  } else if (report.notes.length > 1) {
    parts.push(t.capture.madeMany(report.notes.length));
    const known = report.notes.filter((n) => n.alsoIn.length > 0).length;
    if (known > 0) parts.push(t.capture.someKnown(known));
  }
  if (report.folders.length > 0) parts.push(t.capture.folders(report.folders));
  if (report.failed.length > 0) {
    parts.push(t.capture.failed(failures(report)));
  }
  return parts.length > 0 ? parts.join(" ") : t.capture.noneMade;
}

function emptyReport(): CaptureReport {
  return { notes: [], folders: [], failed: [], toConfirm: null };
}

export function createCapture(hooks: CaptureHooks): Capture {
  /** One capture at a time, so two drops do not ask over each other. */
  let busy = false;
  /** Files were given to the app while a capture ran: take them after it. */
  let givenAgain = false;
  /** Services sent something while a capture ran: take it after it. */
  let servedAgain = false;
  /** The app came to the front while a capture ran: look for shared things after it. */
  let sharedAgain = false;
  /** What the banner said when the user closed it. */
  let waitingDismissed = "";

  async function finish(report: CaptureReport, open = true): Promise<void> {
    const [first] = report.notes;
    if (first) await (open ? hooks.showMade(first) : hooks.showList());
    setStatus(reportText(report));
  }

  /** Takes what arrived while a capture ran. */
  function takeWaiting(): void {
    if (givenAgain) {
      givenAgain = false;
      void takeGiven();
    }
    if (servedAgain) {
      servedAgain = false;
      void takeServed();
    }
    if (sharedAgain) {
      sharedAgain = false;
      void takeShared();
    }
  }

  /** Runs `make`, asking first if it says many files wait; `discard` drops them on No. */
  async function run(
    make: (confirmed: boolean) => Promise<CaptureReport>,
    discard?: () => Promise<void>,
    open = true,
  ): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      let report = await make(false);
      if (report.toConfirm !== null) {
        if (!(await askMany(report.toConfirm))) {
          if (discard) await discard();
          setStatus(t.capture.noneMade);
          return;
        }
        setStatus(t.capture.making);
        report = await make(true);
      }
      if (report.notes.length + report.folders.length + report.failed.length === 0) return;
      await finish(report, open);
    } catch (e) {
      setStatus(asError(e).message);
    } finally {
      busy = false;
      takeWaiting();
    }
  }

  function takeGiven(): Promise<void> {
    if (!hooks.canWrite()) return Promise.resolve();
    if (busy) {
      givenAgain = true;
      return Promise.resolve();
    }
    return run(
      (confirmed) => invoke<CaptureReport>("capture_given_files", { confirmed }),
      () => invoke("discard_given_files"),
    );
  }

  function takeServed(): Promise<void> {
    if (!hooks.canWrite()) return Promise.resolve();
    if (busy) {
      servedAgain = true;
      return Promise.resolve();
    }
    return run(
      (confirmed) =>
        invoke<CaptureReport>("capture_served", {
          confirmed,
          untitled: t.capture.untitled(new Date()),
          picture: t.capture.picture,
        }),
      () => invoke("discard_served"),
    );
  }

  /**
   * The notes are made when the user comes back for something else, so the
   * open note stays. A read-only vault is asked too: its answer says why
   * what was shared still waits.
   */
  function takeShared(): Promise<void> {
    if (!hooks.vaultIsOpen()) return Promise.resolve();
    if (busy) {
      sharedAgain = true;
      return Promise.resolve();
    }
    return run(
      async () => {
        const report = await invoke<CaptureReport>("capture_shared");
        const text = report.failed.length > 0 ? t.capture.sharedWaiting(failures(report)) : "";
        // "Not now" holds until something else waits.
        waiting.hidden = text === "" || text === waitingDismissed;
        waitingText.textContent = text;
        return report;
      },
      undefined,
      false,
    );
  }
  el("shared-waiting-later").addEventListener("click", () => {
    waitingDismissed = waitingText.textContent;
    waiting.hidden = true;
  });

  return {
    fromClipboard() {
      if (!hooks.canWrite()) return Promise.resolve();
      return run((confirmed) =>
        invoke<CaptureReport>("capture_clipboard", {
          confirmed,
          untitled: t.capture.untitled(new Date()),
          picture: t.capture.picture,
        }),
      );
    },

    givenFiles: takeGiven,

    served: takeServed,

    shared: takeShared,

    async dropped(data) {
      if (!hooks.canWrite() || busy) return;
      const report = emptyReport();
      const files: File[] = [];
      // A folder comes as a File too; only its entry says it is one.
      for (const item of Array.from(data.items)) {
        if (item.kind !== "file") continue;
        const file = item.getAsFile();
        if (!file) continue;
        if (item.webkitGetAsEntry()?.isDirectory) report.folders.push(file.name);
        else files.push(file);
      }
      if (files.length > ASK_ABOVE && !(await askMany(files.length))) {
        setStatus(t.capture.noneMade);
        return;
      }
      busy = true;
      try {
        if (files.length > 1) setStatus(t.capture.making);
        for (const file of files) {
          try {
            const note = await invoke<CapturedNote>(
              "capture_dropped_file",
              new Uint8Array(await file.arrayBuffer()),
              {
                headers: {
                  "x-name": encodeURIComponent(file.name),
                  "x-modified": String(file.lastModified),
                },
              },
            );
            report.notes.push(note);
          } catch (e) {
            report.failed.push({ name: file.name, message: asError(e).message });
          }
        }
        await finish(report);
      } finally {
        busy = false;
        takeWaiting();
      }
    },
  };
}
