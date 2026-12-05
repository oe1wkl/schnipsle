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
import scoreAbc from "../../../tests/fixtures/format/5.6-index/score.abc?raw";
import type { EngravedScore } from "../score";
import type { ExportProblem, ExportReport } from "../types";

const params = new URLSearchParams(location.search);
const wait = (ms: number): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));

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
    case "export_notes": {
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
        ? { files: [], numbered: [], warnings: [], problems: PROBLEMS.slice(4, 5) }
        : {
            files: ["one-2.pdf", "two-2.pdf"],
            numbered: params.has("numbered") ? ["one-2.pdf", "two-2.pdf"] : [],
            warnings: params.has("warnings")
              ? [
                  { kind: "linksMissed", title: "Welcome", count: 2 },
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
  },
});

const page = new DOMParser().parseFromString(
  await (await fetch("/index.html")).text(),
  "text/html",
);
document.body.replaceChildren(...page.body.childNodes);
const { createExport } = await import("../export");
const exporter = createExport({
  vaultOpen: () => true,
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
