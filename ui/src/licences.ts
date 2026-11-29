// SPDX-License-Identifier: Apache-2.0
// The third-party licences (ADR-0054): Settings › Show the licences, and Help ›
// Third-Party Licences on the Mac. The page is written by
// scripts/third-party-licences.mjs and bundled with the app; it is loaded the
// first time it is shown.
import { el } from "./dom";

const dialog = el("licences-dialog") as HTMLDialogElement;
const frame = el("licences-frame") as HTMLIFrameElement;
const close = el("licences-close") as HTMLButtonElement;

// Opened from Settings, focus goes back there when it closes (ADR-0041 rule 7);
// dom.ts only does that for what was focused outside every dialog.
let openedFrom: HTMLElement | null = null;

close.addEventListener("click", () => {
  dialog.close();
});
dialog.addEventListener("close", () => {
  const back = openedFrom;
  openedFrom = null;
  if (back?.isConnected && back.closest("dialog")?.open) back.focus();
});

/** Shows the licence page in its dialog, over any dialog that is open. */
export function openLicences(): void {
  if (dialog.open) return;
  if (!frame.hasAttribute("src")) frame.src = "/third-party-licences.html";
  openedFrom = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  dialog.showModal();
}
