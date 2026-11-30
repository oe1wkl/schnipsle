// SPDX-License-Identifier: Apache-2.0
// Updates of the Mac app (ADR-0036). A little after the start the app asks
// whether a check is due; a newer version found then shows a banner. Check
// for Updates… looks at once and always answers. The dialog shows the new
// version's notes and installs only after Install; the app restarts only
// after Restart Now, which saves the open note first like Quit (ADR-0042).
import { Channel, invoke } from "@tauri-apps/api/core";
import { asError, el } from "./dom";
import { t } from "./strings";

interface UpdateView {
  version: string;
  current: string;
  notes: string;
}

type Checked = ({ kind: "available" } & UpdateView) | { kind: "upToDate"; current: string };

interface Progress {
  received: number;
  total: number | null;
}

/** How long after the start the app first looks, so the start is not slowed. */
const AFTER_START_MS = 10_000;

const banner = el("update-banner");
const bannerText = el("update-banner-text");
const bannerShow = el("update-banner-show") as HTMLButtonElement;
const bannerLater = el("update-banner-later") as HTMLButtonElement;
const dialog = el("update-dialog") as HTMLDialogElement;
const title = el("update-title");
const text = el("update-text");
const notesSection = el("update-notes-section");
const notes = el("update-notes");
const progress = el("update-progress") as HTMLProgressElement;
const later = el("update-later") as HTMLButtonElement;
const go = el("update-go") as HTMLButtonElement;

/** The update on offer, while the banner or the dialog shows it. */
let offered: UpdateView | null = null;
/** What the main button does now. */
let action: () => void = close;

/** Looks for updates once, a little after the start, if the settings let it. */
export function updatesAfterStart(): void {
  window.setTimeout(() => {
    invoke<UpdateView | null>("updates_if_due")
      .then((found) => {
        if (found === null || dialog.open) return;
        offered = found;
        bannerText.textContent = t.updates.available(found.version);
        banner.hidden = false;
      })
      .catch(() => undefined); // not on this device, or nothing to say
  }, AFTER_START_MS);
}

/** Check for Updates…: looks now and says what it found. */
export function checkForUpdates(): void {
  if (dialog.open) return;
  banner.hidden = true;
  show(t.updates.failedTitle, t.updates.checking, null);
  go.disabled = true;
  invoke<Checked>("check_for_updates")
    .then((checked) => {
      if (checked.kind === "available") offer(checked);
      else show(t.updates.upToDateTitle, t.updates.upToDate(checked.current), null);
    })
    .catch((e: unknown) => {
      show(t.updates.failedTitle, asError(e).message, null);
    });
}

bannerShow.addEventListener("click", () => {
  banner.hidden = true;
  if (offered) offer(offered);
});
bannerLater.addEventListener("click", () => {
  banner.hidden = true;
});
later.addEventListener("click", close);
go.addEventListener("click", () => {
  action();
});

/** Offers `update`: its notes, Later and Install. */
function offer(update: UpdateView): void {
  offered = update;
  show(t.updates.title(update.version), t.updates.youHave(update.current), {
    label: t.updates.install,
    run: install,
  });
  const plain = plainNotes(update.notes);
  notes.textContent = plain === "" ? t.updates.noNotes : plain;
  notesSection.hidden = false;
}

function install(): void {
  const update = offered;
  if (!update) return;
  go.disabled = true;
  later.disabled = true;
  text.textContent = t.updates.downloading;
  progress.hidden = false;
  progress.removeAttribute("value"); // indeterminate until the size is known
  const channel = new Channel<Progress>();
  channel.onmessage = (step) => {
    if (step.total !== null && step.total > 0) progress.value = step.received / step.total;
  };
  invoke("install_update", { progress: channel })
    .then(() => {
      progress.hidden = true;
      notesSection.hidden = true;
      offered = null;
      show(t.updates.title(update.version), t.updates.installed(update.version), {
        label: t.updates.restart,
        run: () => {
          close();
          void invoke("restart_after_update");
        },
      });
    })
    .catch((e: unknown) => {
      progress.hidden = true;
      show(t.updates.failedTitle, asError(e).message, null);
    });
}

/**
 * Opens the dialog, or changes what it shows: a title, a text and a main
 * button, which closes it when `main` is null (Later is then hidden).
 */
function show(heading: string, body: string, main: { label: string; run: () => void } | null) {
  title.textContent = heading;
  text.textContent = body;
  notesSection.hidden = true;
  later.hidden = main === null;
  later.disabled = false;
  go.disabled = false;
  go.textContent = main?.label ?? t.updates.ok;
  action = main?.run ?? close;
  if (!dialog.open) dialog.showModal();
  go.focus();
}

/**
 * The release notes, Markdown from CHANGELOG.md (ADR-0056), as plain text:
 * headings without their marks, list items with bullets, and no emphasis or
 * code marks. Links keep their text.
 */
function plainNotes(markdown: string): string {
  return markdown
    .split("\n")
    .map((line) =>
      line
        .replace(/^#{1,6}\s+/, "")
        .replace(/^(\s*)[-*+]\s+/, "$1• ")
        .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
        .replace(/(\*\*|__|`)/g, ""),
    )
    .join("\n")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
}

function close(): void {
  if (dialog.open) dialog.close();
}

// While an update downloads, Escape does not close the dialog.
dialog.addEventListener("cancel", (event) => {
  if (later.disabled) event.preventDefault();
});
