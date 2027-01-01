// SPDX-License-Identifier: Apache-2.0
// Development playground for the export dialog (ui/dev/export.html), without
// Tauri: the app's page is loaded for its elements, and a stand-in for Tauri's
// IPC answers the export commands. Parameters: `?clean` for an export without
// problems, `?failed` for one that stops with an error, `?nothing` for one with
// no note readable, `?numbered` for files with names already taken, `?warnings`
// for what a converter said, `?nopandoc` without Pandoc, `?brokenpandoc` with a
// picked one that does not run, `?unsaved` for an open note with unsaved changes, `?nonote`
// with no note open, `?noscores` for notes without music, `?ios` as on iOS, where
// the export is shared afterwards; Share… shares at once as on macOS, `?nobook` for an
// open note that links to no other note, so it cannot be exported as a book. The scores
// engraved for the export are kept in `window.engravedScores`, what the export was asked
// for in `window.lastExport`. `?print` opens it as File › Print… does (ADR-0059);
// `?cancelprint` cancels in the print panel; what was printed is in `window.lastPrint`.
// The notes show PDFs, so the pages can be added (ADR-0071), but with `?nopdfs`; with
// `?icloud` one is downloaded first.
// A Schnipsle archive (ADR-0061) waits for files from iCloud with `?icloud`, fails
// waiting with `?stalled`, and reports a symbolic link it left out with `?leftout`;
// what it was asked for is in `window.lastArchive`.
import scoreAbc from "../../../tests/fixtures/format/5.6-index/score.abc?raw";
import type { EngravedScore } from "../score";
import type { ArchiveReport, ExportProblem, ExportReport } from "../types";

const params = new URLSearchParams(location.search);
const wait = (ms: number): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));

/** The listeners of events, by the id Tauri's stand-in gave them. */
const callbacks = new Map<number, (message: unknown) => void>();
let nextCallback = 1;

function emit(event: string, payload: unknown): void {
  for (const callback of callbacks.values()) callback({ event, id: 0, payload });
}

function problem(
  title: string,
  path: string,
  kind: ExportProblem["kind"],
  target: string,
): ExportProblem {
  return { title, path, kind, target };
}

const PROBLEMS = [
  problem("Bread rolls", "bread-rolls.md", "pictureMissing", "attachments/ab/crumb.jpg"),
  problem("Antenna tuner", "antenna-tuner.md", "webPictureAsLink", "https://example.org/kit.png"),
  problem("Antenna tuner", "antenna-tuner.md", "attachmentNotIncluded", "attachments/cd/kit.pdf"),
  problem("Antenna tuner", "antenna-tuner.md", "pdfProtected", "attachments/ef/statement.pdf"),
  problem("Club history", "club-history.md", "noteNotExported", "founders.md"),
  problem("Morning song", "morning-song.md", "noteNotRead", ""),
  problem("Antenna tuner", "antenna-tuner.md", "bookNoteNotThere", "logbook.md"),
];

/** A score that engraves, two tunes in one block, and one abcjs warns about. */
const SCORES = [
  { source: scoreAbc, transpose: 0 },
  { source: "X:1\nT:Erste\nK:C\nCDEF GABc|\n\nX:2\nT:Zweite\nK:G\nGABc dedc|\n", transpose: 2 },
  { source: "X:1\nT:Kaputt\nK:C\nC D E $ F |\n", transpose: 0 },
];

async function answer(cmd: string, args?: Record<string, unknown>): Promise<unknown> {
  switch (cmd) {
    case "export_choices":
      if (params.has("brokenpandoc")) {
        return {
          formats: ["html", "pdf", "odt"],
          pandoc: null,
          pandocProblem:
            "The Pandoc chosen in Settings, /Users/you/bin/pandoc, does not run: No such file or directory (os error 2)",
          share: true,
        };
      }
      return params.has("nopandoc")
        ? { formats: ["html", "pdf", "odt"], pandoc: null, pandocProblem: null, share: true }
        : {
            formats: ["html", "pdf", "odt", "docx", "epub"],
            pandoc: "3.12.1",
            pandocProblem: null,
            share: true,
          };
    case "exports_are_shared":
      return params.has("ios");
    case "share_export":
      await wait(300);
      document.title = `Would share ${String(args?.path)}`;
      return true;
    case "print_export":
      // The print panel, as if the user printed or (`?cancelprint`) cancelled.
      await wait(800);
      Object.assign(window, { lastPrint: { path: args?.path, title: args?.title } });
      document.title = `Would print ${String(args?.path)}`;
      return !params.has("cancelprint");
    case "pick_export": {
      await wait(300);
      const name = typeof args?.title === "string" ? args.title : "Notes";
      const extension = args?.layout === "zip" ? "zip" : String(args?.format);
      const shared = params.has("ios") || args?.share === true;
      let base = "/Users/you/Documents";
      if (params.has("ios")) base = "/private/var/mobile/tmp/exports";
      else if (shared) base = "/Users/you/Library/Caches/cc.kraml.schnipsle/exports";
      if (args?.layout === "singleFile" || args?.layout === "zip") {
        return `${base}/${name}.${extension}`;
      }
      return shared ? `${base}/${name}` : `${base}/Export`;
    }
    case "book_of":
      return params.has("nobook")
        ? { notes: [], leftOut: [] }
        : {
            notes: ["packing-list.md", "bread-rolls.md", "club-history.md"],
            leftOut: [{ target: "logbook.md", reason: "notThere" }],
          };
    case "export_scores":
      return params.has("noscores") ? [] : SCORES;
    case "export_shows_pdfs":
      await wait(300);
      return !params.has("nopdfs");
    case "export_notes": {
      if (params.has("icloud")) {
        for (const left of [2, 1, 0]) {
          emit("export-downloading", { left });
          await wait(600);
        }
      }
      await wait(1200);
      Object.assign(window, { lastExport: { input: args?.input, options: args?.options } });
      if (params.has("failed")) throw new Error("The disk is full");
      const engraved = (args?.input as { scores?: EngravedScore[] } | undefined)?.scores ?? [];
      Object.assign(window, { engravedScores: engraved });
      const unengraved = engraved
        .filter((score) => score.tunes.length === 0)
        .map((score) =>
          problem(
            "Morning song",
            "morning-song.md",
            "scoreNotEngraved",
            /^T:(.*)$/m.exec(score.source)?.[1] ?? "Score",
          ),
        );
      const report: ExportReport = params.has("nothing")
        ? { files: [], numbered: [], warnings: [], problems: PROBLEMS.slice(5, 6) }
        : {
            files: ["one-2.pdf", "two-2.pdf"],
            numbered: params.has("numbered") ? ["one-2.pdf", "two-2.pdf"] : [],
            warnings: params.has("warnings")
              ? [
                  { kind: "linksMissed", title: "Welcome", count: 2 },
                  { kind: "attachedPagesAtEnd", title: "Welcome", count: 1 },
                  { kind: "svgOnly", title: "Bread rolls", description: "A plan" },
                  {
                    kind: "converter",
                    title: "Bread rolls",
                    message: "Could not convert image picture-1.png: unknown format",
                  },
                ]
              : [],
            problems: params.has("clean") ? [] : [...PROBLEMS, ...unengraved],
          };
      return report;
    }
    case "export_archive": {
      Object.assign(window, { lastArchive: { input: args?.input, to: args?.to } });
      if (params.has("icloud") || params.has("stalled")) {
        for (const left of [3, 3, 2, 1]) {
          emit("archive-progress", { kind: "downloading", left });
          await wait(400);
        }
        if (params.has("stalled")) {
          // As `asError` gets it from the command.
          throw Object.assign(new Error("Files are not downloaded from iCloud"), {
            kind: "archiveNotDownloaded",
            currentHash: null,
            value: "notes/radio/logbook.md\nattachments/ab/ab01.pdf",
          });
        }
      }
      const total = 48_300_000;
      for (let done = 0; done <= total; done += total / 6) {
        emit("archive-progress", { kind: "writing", done, total });
        await wait(250);
      }
      if (params.has("failed")) throw new Error("The disk is full");
      const report: ArchiveReport = {
        notes: (args?.input as { chosen?: string } | undefined)?.chosen === "vault" ? 412 : 3,
        files: 57,
        bytes: 31_420_000,
        problems: params.has("clean")
          ? []
          : [
              problem("Club history", "club-history.md", "noteNotExported", "founders.md"),
              problem("Antenna tuner", "antenna-tuner.md", "noteNotExported", "Logbook"),
              problem("Antenna tuner", "antenna-tuner.md", "attachmentNotIncluded", "photo.jpg"),
            ],
        leftOut: params.has("leftout") ? ["notes/secret.md"] : [],
      };
      return report;
    }
    case "plugin:event|listen":
      return 1;
    case "reveal_export":
      document.title = `Would show ${String(args?.path)}`;
      return null;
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
const { createExport } = await import("../export");
const exporter = createExport({
  vaultOpen: () => true,
  vaultName: () => "Field Notes",
  selection: () =>
    Promise.resolve({
      note: params.has("nonote")
        ? null
        : {
            path: "antenna-tuner.md",
            title: "Antenna tuner",
            unsaved: params.has("unsaved"),
          },
      list: {
        kind: "tag",
        notes: ["antenna-tuner.md", "bread-rolls.md", "club-history.md"],
        inTrash: 1,
        name: "#projekte",
        label: "#projekte",
      },
    }),
  openNote: (path) => {
    document.title = `Would open ${path}`;
  },
});
// `?print`: File › Print… on the Mac.
await exporter.open("note", params.has("print") ? "print" : "export");
