// SPDX-License-Identifier: Apache-2.0
// Development playground for the import dialog (ui/dev/import.html), without
// Tauri: the app's page is loaded for its elements, and a stand-in for
// Tauri's IPC answers the import commands with a sample report shaped like
// the golden files in tests/fixtures/import/apple-notes/expected/; smaller
// ones for Simplenote, with a note from its trash, for HTML and for Markdown;
// for a Schnipsle archive the report of tests/fixtures/format/13-archive/.
// With `?imports` it shows File › Imports… instead, with three runs to undo.
import type {
  ImportOutcome,
  ImportPlan,
  ImportPreview,
  ImportRun,
  ImportUndo,
  PlanItem,
  YojimboOptions,
} from "../types";

const ID = "x-coredata://00000000-0000-4000-8000-0000000000A1/ICNote/";

function item(id: string, title: string, path: string, problems: string[] = []): PlanItem {
  return { sourceId: ID + id, title, action: "add", reason: null, path, problems };
}

const plan: ImportPlan = {
  source: "apple-notes",
  input: "Schnipsle-Import",
  items: [
    item("p303", "Bread rolls", "Apple Notes/Notes/bread-rolls.md"),
    item("p401", "Club history: the first ten years", "Apple Notes/Notes/club-history.md"),
    {
      sourceId: "export:Mixed/Old shopping list.md",
      title: "Old shopping list",
      action: "add",
      reason: null,
      path: "Apple Notes/Mixed/old-shopping-list.md",
      problems: [],
    },
    item("p101", "Antenna tuner", "Apple Notes/Amateurfunk & Radio/QRP Kits/antenna-tuner.md"),
    item(
      "p103",
      "Keyer firmware: changes for version 2.1 and the build setup on the “bench” machine",
      "Apple Notes/Amateurfunk & Radio/keyer-firmware-changes-for-version-2.1.md",
      [
        "#define, #include at the start of a line become tags; change the text where they are not meant as tags.",
      ],
    ),
    {
      sourceId: ID + "p201",
      title: "Morning song",
      action: "skip",
      reason: "changedHere",
      path: "Apple Notes/Musik & Lieder/morning-song.md",
      problems: [],
    },
    {
      sourceId: ID + "p756",
      title: "Chocolate cake",
      action: "skip",
      reason: "duplicate",
      path: null,
      problems: [],
    },
    {
      sourceId: ID + "p757",
      title: "Old shopping list",
      action: "skip",
      reason: "inTrash",
      path: null,
      problems: [],
    },
  ],
  notices: [
    {
      sourceId: "export:Mixed/Old shopping list.md",
      title: "Old shopping list",
      message:
        "No note in the metadata has this title; it keeps the time of the export and its folder in the export.",
    },
    {
      sourceId: ID + "p302",
      title: "Pizza dough",
      message:
        "Not in the export: Notes exports only one of several notes with the same title in a folder. Give it another title in Notes and export it again.",
    },
    {
      sourceId: ID + "p405",
      title: "Bank details",
      message:
        "This note is locked, so Notes does not export it. Unlock it in Notes and export it again to import it.",
    },
  ],
};

const simplenotePlan: ImportPlan = {
  source: "simplenote",
  input: "notes.zip",
  items: [
    {
      sourceId: "0a1b2c3d4e5f40718293a4b5c6d7e8f9",
      title: "Lake trip",
      action: "add",
      reason: null,
      path: "Simplenote/lake-trip.md",
      problems: [],
    },
    {
      sourceId: "8293a4b5c6d7e8f90a1b2c3d4e5f6071",
      title: "Old idea",
      action: "add",
      reason: null,
      path: "Simplenote/old-idea.md",
      problems: [],
      trashed: true,
    },
  ],
  notices: [],
};

const htmlPlan: ImportPlan = {
  source: "html",
  input: "Saved pages",
  items: [
    {
      sourceId: "Pizza dough.html",
      title: "Pizza dough",
      action: "add",
      reason: null,
      path: "HTML/pizza-dough.md",
      problems: [],
    },
    {
      sourceId: "Radio/QRP Kits/Antenna tuner (old).html",
      title: "Antenna tuner",
      action: "add",
      reason: null,
      path: "HTML/Radio/QRP Kits/antenna-tuner.md",
      problems: [],
    },
  ],
  notices: [
    {
      sourceId: "Radio/QRP Kits/Antenna tuner (old).html",
      title: "Antenna tuner",
      message:
        "It links to Radio/QRP Kits/pics/missing.png, which is not there; the link is left as it is.",
    },
    {
      sourceId: null,
      title: null,
      message:
        "Notes/Japanese.html is in the encoding shift_jis, which the import cannot read; it is not imported.",
    },
  ],
};
/** A Yojimbo library as in tests/fixtures/import/yojimbo, read with `options`. */
function yojimboPlan(options: YojimboOptions | undefined): ImportPlan {
  const kinds = options?.kinds;
  const item = (n: number, title: string, path: string) => ({
    sourceId: `A1000001-0000-4000-8000-0000000000${String(n).padStart(2, "0")}`,
    title,
    action: "add" as const,
    reason: null,
    path: `Yojimbo/${path}.md`,
    problems: [],
  });
  const items = [
    ...(kinds?.pdfs === false
      ? []
      : [
          item(1, "Antenna tuner manual", "antenna-tuner-manual"),
          item(2, "Invoice 2019-117", "invoice-2019-117"),
          item(11, "Lost scan", "lost-scan"),
          item(12, "Invoice 2019-117", "invoice-2019-117-2"),
        ]),
    ...(kinds?.images === false ? [] : [item(3, "Logo", "logo")]),
    ...(kinds?.notes === false ? [] : [item(4, "Shopping list", "shopping-list")]),
    ...(kinds?.webArchives === false
      ? []
      : [item(5, "QRP rig", "qrp-rig"), item(6, "Empty archive", "empty-archive")]),
    ...(kinds?.bookmarks === false ? [] : [item(7, "Club website", "club-website")]),
  ];
  const general = (message: string) => ({ sourceId: null, title: null, message });
  return {
    source: "yojimbo",
    input: "Yojimbo",
    items,
    notices: [
      {
        sourceId: "A1000001-0000-4000-8000-000000000011",
        title: "Lost scan",
        message:
          "Its file 9A9A9A9A-0000-4000-8000-00000000DEAD is missing from the Yojimbo library; it is imported without it.",
      },
      general("1 item in Yojimbo's trash is not imported."),
      general(
        "Yojimbo's serial numbers (1) are not imported: they do not belong in plain files synced to iCloud.",
      ),
      ...(options?.numberPrefix === ""
        ? [
            general(
              "The Yojimbo tag “2019” gives no tag here, so the 2 items it is on do not get it.",
            ),
          ]
        : []),
      general("Yojimbo's tag collections (1) are not imported; make them again as smart folders."),
    ],
  };
}
const markdownPlan: ImportPlan = {
  source: "markdown",
  input: "Old notes",
  items: [
    {
      sourceId: "Projects/Copied note.md",
      title: "Copied note",
      action: "add",
      reason: null,
      path: "Markdown/Projects/copied-note.md",
      problems: [
        "Its front matter has the id 01AAAAAAAAAAAAAAAAAAAAAAAA; it gets 01M63HM9800000000000000002 instead, like every imported note.",
      ],
    },
    {
      sourceId: "Songs/Abendlied.cho",
      title: "Abendlied",
      action: "add",
      reason: null,
      path: "Markdown/Songs/abendlied.md",
      problems: [],
    },
  ],
  notices: [
    {
      sourceId: null,
      title: null,
      message: "Old/Grüße.md is not UTF-8 text; it is read as Windows-1252 (Western European).",
    },
  ],
};
let current = plan;

/** `?metadata=no` starts without the metadata file. */
/** The fixture archive imported into `vault-before` (format.md §13.3). */
const archivePlan: ImportPlan = {
  source: "schnipsle-archive",
  input: "Field Notes 2026-12-08.zip",
  items: [
    ["A", "Antenna", "add", null, "radio/antenna.md"],
    ["G", "Beacon", "add", null, "radio/beacon-2.md"],
    ["E", "Contest log", "copy", null, "radio/contest-2.md"],
    ["D", "Logbook", "skip", "newerHere", "radio/logbook.md"],
    ["F", "Old rig", "skip", "inTrash", null],
    ["C", "QRP kit", "update", null, "qrp/qrp-kit.md"],
    ["B", "Tuner", "skip", "same", "radio/tuner.md"],
    ["", "Scratch", "add", null, "scratch.md"],
  ].map(([id, title, action, reason, path]) => ({
    sourceId: id === "" ? "path:scratch.md" : `01KC0NTE00000000000000000${String(id)}`,
    title: String(title),
    action: action as PlanItem["action"],
    reason: reason as PlanItem["reason"],
    path: path ?? null,
    problems: [],
  })),
  notices: [],
  archive: {
    vaultName: "Field Notes",
    created: "2026-12-08T10:15:00+01:00",
    chosen: "vault",
    name: null,
    snapshots: 2,
    attachments: 1,
    smartFolders: ["QRP", "Contests 2"],
    trashKnown: 0,
    leftOut: ["README.txt"],
    mismatched: [
      "attachments/00/0000000000000000000000000000000000000000000000000000000000000000.txt",
    ],
  },
};
archivePlan.items.push({
  sourceId: "01KC0NTE00000000000000000J",
  title: "Old antenna",
  action: "add",
  reason: null,
  path: "radio/old-antenna.md",
  problems: [],
  trashed: true,
});

let hasMetadata = new URLSearchParams(location.search).get("metadata") !== "no";
const callbacks = new Map<number, (message: unknown) => void>();
let nextCallback = 1;

function wait(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

/** Roughly the core's `typed_tags` (format.md §5.3): each word needs a letter. */
function typedTags(input: unknown): string[] {
  const tags = (typeof input === "string" ? input : "")
    .split(/[\s,]+/)
    .map((word) => word.replace(/^#/, ""))
    .filter((word) => word !== "");
  const bad = tags.find((tag) => !/\p{L}/u.test(tag));
  if (bad !== undefined) {
    // Like a CommandError from the app: asError reads `kind` and `value`.
    throw Object.assign(new Error(`#${bad} is not a tag`), {
      kind: "notATag",
      currentHash: null,
      value: bad,
    });
  }
  return tags;
}

const runs: ImportRun[] = [
  {
    id: "01M697ZKZHKDGR5P5XAVDWEHQ4",
    source: "markdown",
    input: "Old notes",
    tags: ["import/2026-10", "inbox"],
    started: "2026-10-31T14:55:26Z",
    undone: null,
    added: 6,
    updated: 0,
    problem: null,
  },
  {
    id: "01M63HM980000000000000000B",
    source: "simplenote",
    input: "notes.zip",
    tags: [],
    started: "2026-10-30T09:12:00Z",
    undone: null,
    added: 1,
    updated: 2,
    problem: null,
  },
  {
    id: "01M5Z0000000000000000000AA",
    source: "apple-notes",
    input: "Schnipsle-Import",
    tags: [],
    started: "2026-10-29T10:15:00Z",
    undone: "2026-10-29T11:02:00Z",
    added: 137,
    updated: 0,
    problem: null,
  },
  {
    id: "01M5Y0000000000000000000ZZ",
    source: "",
    input: null,
    tags: [],
    started: "",
    undone: null,
    added: 0,
    updated: 0,
    problem: "the import log is damaged: no `source`",
  },
];

function undoOf(run: ImportRun): ImportUndo {
  if (run.source === "simplenote") {
    return {
      run,
      items: [
        {
          title: "Shopping",
          path: "Simplenote/shopping.md",
          action: "trash",
          problem: null,
          trashKey: null,
        },
        {
          title: "Packing list",
          path: "Simplenote/packing-list.md",
          action: "restore",
          problem: null,
          trashKey: null,
        },
        {
          title: "Kein Netz",
          path: "Simplenote/kein-netz-songtext.md",
          action: "keep",
          problem: "Changed here since the import, so it stays as it is.",
          trashKey: null,
        },
        {
          title: "Old packing list",
          path: null,
          action: "inTrash",
          problem: null,
          trashKey: "01M6000000000000000000000T",
        },
      ],
    };
  }
  return {
    run,
    items: [
      { title: "note-f", path: null, action: "missing", problem: null, trashKey: null },
      {
        title: "Abendlied",
        path: "Markdown/Songs/abendlied.md",
        action: "trash",
        problem: null,
        trashKey: null,
      },
      {
        title: "Antenna tuner",
        path: "Markdown/Projects/antenna-tuner.md",
        action: "trash",
        problem: null,
        trashKey: null,
      },
      {
        title: "Welcome",
        path: "Markdown/welcome.md",
        action: "trash",
        problem: null,
        trashKey: null,
      },
    ],
  };
}

async function answer(cmd: string, args: Record<string, unknown> = {}): Promise<unknown> {
  switch (cmd) {
    case "list_imports":
      await wait(200);
      return runs;
    case "plan_undo_import": {
      await wait(300);
      const run = runs.find((r) => r.id === args.id);
      if (!run) throw new Error("There is no such import in this vault.");
      return undoOf(run);
    }
    case "undo_import": {
      await wait(600);
      const run = runs.find((r) => r.id === args.id);
      if (!run) throw new Error("There is no such import in this vault.");
      run.undone = new Date().toISOString();
      return undoOf(run);
    }
    case "pick_import":
      if (args.source === "simplenote") return "/Users/me/Downloads/notes.zip";
      if (args.source === "markdown") {
        return args.file === true
          ? "/Users/me/Old notes/Songs/Abendlied.cho"
          : "/Users/me/Old notes";
      }
      if (args.source === "html") {
        return args.file === true
          ? "/Users/me/Saved pages/Pizza dough.html"
          : "/Users/me/Saved pages";
      }
      if (args.source === "schnipsle-archive") {
        return args.file === true
          ? "/Users/me/Downloads/Field Notes 2026-12-08.zip"
          : "/Users/me/Downloads/Field Notes 2026-12-08";
      }
      if (args.source === "yojimbo") return "/Users/me/Yojimbo";
      return "/Users/me/Schnipsle-Import";
    case "check_import_tags":
      return typedTags(args.tags);
    case "plan_import": {
      await wait(300);
      const tags = typedTags(args.tags);
      const simple = args.source === "simplenote";
      current = simple
        ? simplenotePlan
        : args.source === "html"
          ? htmlPlan
          : args.source === "markdown"
            ? markdownPlan
            : args.source === "schnipsle-archive"
              ? archivePlan
              : args.source === "yojimbo"
                ? yojimboPlan(args.yojimbo as YojimboOptions | undefined)
                : plan;
      return {
        plan: { ...current, tags },
        path: String(args.path),
        hasMetadata: !simple && hasMetadata,
      } satisfies ImportPreview;
    }
    case "read_apple_notes_metadata":
      await wait(1500);
      hasMetadata = true;
      return "679 notes";
    case "apply_import": {
      const total = current.items.filter((i) => i.action !== "skip").length;
      for (let done = 1; done <= total; done++) {
        await wait(250);
        for (const callback of callbacks.values()) {
          callback({ event: "import-progress", id: 0, payload: { done, total } });
        }
      }
      return {
        runId: "01M63HM980000000000000000B",
        plan: current,
        written: [],
        trashed: [],
      } satisfies ImportOutcome;
    }
    case "plugin:event|listen":
      return 1;
    default:
      return null;
  }
}

Object.assign(window, {
  __TAURI_INTERNALS__: {
    invoke: (cmd: string, args?: Record<string, unknown>) => answer(cmd, args),
    transformCallback: (callback: (message: unknown) => void) => {
      const id = nextCallback++;
      callbacks.set(id, callback);
      return id;
    },
    unregisterCallback: (id: number) => callbacks.delete(id),
  },
  __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => undefined },
});

const page = new DOMParser().parseFromString(
  await (await fetch("/index.html")).text(),
  "text/html",
);
document.body.replaceChildren(...page.body.childNodes);
const { createImport } = await import("../import");
const { createImports } = await import("../imports");
const vaultState = (): { open: true; readOnly: null } => ({ open: true, readOnly: null });
const openNote = (path: string): void => {
  document.title = `Would open ${path}`;
};
const importer = createImport({ vaultState, openNote, imported: () => undefined });
const imports = createImports({ vaultState, openNote, changed: () => undefined });
if (new URLSearchParams(location.search).has("imports")) imports.open();
else importer.open();
