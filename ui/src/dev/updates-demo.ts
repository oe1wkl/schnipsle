// SPDX-License-Identifier: Apache-2.0
// Development playground for the update dialog (ui/dev/updates.html), without
// Tauri: the app's page is loaded for its elements, and a stand-in for Tauri's
// IPC answers as the updater would. Check for Updates… runs at once.
// Parameters: `?uptodate` when there is no newer version, `?offline` when
// GitHub cannot be reached, `?nonotes` for a version without notes, `?broken`
// when the download fails, `?banner` for the banner of the check after the
// start (10 s).
const params = new URLSearchParams(location.search);
const wait = (ms: number): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));

const NOTES = `### Added

- Check for Updates… in the Schnipsle menu, and a banner when a new version is out.
- The licence page next to the download.

### Fixed

- A long note no longer scrolls back to the top after saving.`;

const update = {
  version: "0.9.1",
  current: "0.9.0",
  notes: params.has("nonotes") ? "" : NOTES,
};

/** An error as a command reports it, with the detail the UI words. */
function failure(kind: string, value: string): Error {
  return Object.assign(new Error(value), { kind, value });
}

async function answer(cmd: string, args?: Record<string, unknown>): Promise<unknown> {
  await wait(400);
  switch (cmd) {
    case "updates_if_due":
      return update;
    case "check_for_updates":
      if (params.has("offline")) {
        throw failure(
          "updateCheck",
          "error sending request for url (https://github.com/…/latest.json)",
        );
      }
      return params.has("uptodate")
        ? { kind: "upToDate", current: "0.9.0" }
        : { kind: "available", ...update };
    case "install_update": {
      const channel = args?.progress as { onmessage: (p: unknown) => void };
      const total = 12_400_000;
      for (let received = 0; received <= total; received += 1_550_000) {
        channel.onmessage({ received, total });
        await wait(250);
        if (params.has("broken") && received > total / 2) {
          throw failure("updateInstall", "the signature does not match the downloaded file");
        }
      }
      return null;
    }
    case "restart_after_update":
      console.info("the app would save the open note and restart");
      return null;
    default:
      return null;
  }
}

let callbacks = 0;
Object.assign(window, {
  __TAURI_INTERNALS__: {
    invoke: (cmd: string, args?: Record<string, unknown>) => answer(cmd, args),
    transformCallback: () => ++callbacks,
  },
});

const page = new DOMParser().parseFromString(
  await (await fetch("/index.html")).text(),
  "text/html",
);
document.body.replaceChildren(...page.body.childNodes);
const { checkForUpdates, updatesAfterStart } = await import("../updates");
if (params.has("banner")) updatesAfterStart();
else checkForUpdates();

export {};
