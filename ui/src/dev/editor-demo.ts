// SPDX-License-Identifier: Apache-2.0
// Development playground for the note editor (ui/dev/editor.html), without Tauri.
/// <reference types="vite/client" />
import { createEditor } from "../editor";
import type { PdfHost, PdfInfo } from "../pdf";
import { musicMenu } from "../snippets";
import type { SongHost } from "../song";
import type { SongSheet } from "../types";
// Without the core, song sheets come from its golden files (format.md §11).
import score from "../../../tests/fixtures/format/5.6-index/score.abc?raw";
import song from "../../../tests/fixtures/format/5.7-render/song.cho?raw";
import songPlus3 from "../../../tests/fixtures/format/5.7-render/song+3.cho?raw";
import plain from "../../../tests/fixtures/format/5.7-render/render.json";
import german from "../../../tests/fixtures/format/5.7-render/render-german.json";
import lyricsOnly from "../../../tests/fixtures/format/5.7-render/render-lyrics-only.json";
import transposed from "../../../tests/fixtures/format/5.7-render/render-transposed.json";

const SAMPLE = `---
id: 01ARZ3NDEKTSV4RRFFQ69G5FAV
created: 2026-10-16T07:00:00Z
pinned: true
---
# Antenna test #radio

Some *emphasis*, **strong** and ~~struck~~ text, \`inline code\` and a [link](https://example.org "Title").

Links to open with ⌘-click: the [manual](<../attachments/61/manual v2.pdf>), the [tuner](Projects/Tuner.md), <https://example.org/club> and www.example.org.

## Shopping list

- [ ] Milch
- [x] Brot
- Lötzinn 0,5 mm

> A quote with **bold** inside.

![Schaltplan](../attachments/3f/3f9a.svg) and an image that is missing: ![Datenblatt](gone.png)

## Papers

![Rechnung März](../attachments/ab/rechnung.pdf)

A scan beside text ![Kontoauszug](<scans/Kontoauszug 2026-11.PDF>) in a sentence, and [a plain link](../attachments/ab/rechnung.pdf).

![](../attachments/cd/vertrag.pdf)

![Protected](locked.pdf) ![Gone](gone.pdf) ![In iCloud](cloud.pdf)

1. first
2. second

| Band | Frequenz | Notiz |
|:-----|--------:|:-----:|
| 40 m | 7,030 MHz | QRP \\| CW |
| 20 m | 14,060 MHz | *gut* |
| \`"Wörter in Folge"\` | **fett**, ~~alt~~, \\* | [Tuner](Projects/Tuner.md), \`#tag\` |

\`\`\`sh
cargo test --workspace
\`\`\`

\`\`\`chordpro
${song.trimEnd()}
\`\`\`

\`\`\`abc
${score.trimEnd()}
\`\`\`

A fragment moved up a tone:

\`\`\`abc transpose=2
T:Motiv &amp; \\u00c4nderung, &#x263A; \\&amp; bleibt
K:G
"G"GABc "D7"d2 B2 | "G"G4 z4 |]
\`\`\`

One with mistakes, which stays source:

\`\`\`abc
X:1
K:C
C D E $ F | [[ zz "Am
\`\`\`
`;

/**
 * The golden sheets for the plain view, lyrics only, German names and any
 * transposition; "Apply transposition" gives the song moved by 3.
 */
const songs: SongHost = {
  render: (source, _info, view) => {
    if (source.trim() !== song.trim() && source.trim() !== songPlus3.trim()) {
      return Promise.reject(new Error("the demo knows only the fixture song"));
    }
    const sheet = view.lyricsOnly
      ? lyricsOnly
      : view.shown === "german"
        ? german
        : view.transpose !== 0
          ? transposed
          : plain;
    return Promise.resolve({ ...sheet, transpose: view.transpose } as SongSheet);
  },
  applyTransposition: () => Promise.resolve(songPlus3.trimEnd()),
  report: (message) => {
    status.textContent = message;
  },
};

/** Pretend PDFs: pages drawn on a canvas; some fail as the app's would. */
const PDFS: Record<string, PdfInfo | string> = {
  "../attachments/ab/rechnung.pdf": { pages: [{ width: 595, height: 842 }], locked: false },
  "<scans/Kontoauszug 2026-11.PDF>": {
    pages: [
      { width: 595, height: 842 },
      { width: 842, height: 595 },
      { width: 595, height: 842 },
    ],
    locked: false,
  },
  "../attachments/cd/vertrag.pdf": {
    pages: Array.from({ length: 12 }, () => ({ width: 612, height: 792 })),
    locked: false,
  },
  "locked.pdf": { pages: [{ width: 595, height: 842 }], locked: true },
  "cloud.pdf": "notDownloaded",
};
const expandedPdfs = new Set<string>();
/** An error as the app's commands give it, with its kind. */
const failure = (kind: string): Error =>
  Object.assign(new Error(kind), { kind, currentHash: null });
const knownPdfs = new Map<string, PdfInfo>();
const fetching = new Set<string>();
const pdfListeners = new Set<() => void>();
const pdfs: PdfHost = {
  info: (url) => {
    const found = PDFS[url];
    if (found === undefined || typeof found === "string") {
      return Promise.reject(failure(found ?? "notFound"));
    }
    // A moment later, as from the native side, and then known.
    return new Promise((resolve) => {
      window.setTimeout(() => {
        if (!knownPdfs.has(url)) {
          knownPdfs.set(url, found);
          for (const listener of pdfListeners) listener();
        }
        resolve(found);
      }, 30);
    });
  },
  known: (url) => knownPdfs.get(url),
  onChange: (listener) => {
    pdfListeners.add(listener);
    return () => pdfListeners.delete(listener);
  },
  page: (url, index, width) => {
    const found = PDFS[url];
    const size = typeof found === "object" ? found.pages[index] : undefined;
    if (!size) return Promise.reject(failure("notFound"));
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = Math.round((width * size.height) / size.width);
    const g = canvas.getContext("2d");
    if (g) {
      const unit = canvas.width / 40;
      g.fillStyle = "#fff";
      g.fillRect(0, 0, canvas.width, canvas.height);
      g.fillStyle = "#222";
      g.font = `${String(unit * 2)}px serif`;
      g.fillText(`${url} – page ${String(index + 1)}`, unit * 3, unit * 5);
      g.fillStyle = "#bbb";
      for (let y = unit * 8; y < canvas.height - unit * 4; y += unit * 1.6) {
        g.fillRect(unit * 3, y, canvas.width - unit * 6, unit * 0.5);
      }
    }
    // As slow as a real page, so the reserved heights show.
    return new Promise((resolve) => {
      window.setTimeout(() => {
        resolve(canvas.toDataURL("image/png"));
      }, 150);
    });
  },
  expanded: (url) => expandedPdfs.has(url),
  setExpanded: (url, all) => {
    if (all) expandedPdfs.add(url);
    else expandedPdfs.delete(url);
  },
  quickLook: (url) => {
    status.textContent = `Quick Look: ${url}`;
    return Promise.resolve();
  },
  download: (url) => {
    // The pretend iCloud has the file three seconds later.
    fetching.add(url);
    for (const listener of pdfListeners) listener();
    window.setTimeout(() => {
      PDFS[url] = { pages: [{ width: 595, height: 842 }], locked: false };
      fetching.delete(url);
      void pdfs.info(url);
    }, 3000);
    return Promise.resolve();
  },
  downloading: (url) => fetching.has(url),
};

const DRAWING = `<svg xmlns="http://www.w3.org/2000/svg" width="240" height="80">
<rect width="240" height="80" rx="8" fill="#d0e4ff"/><text x="20" y="48" font-size="20">Schaltplan</text></svg>`;

function el(id: string): HTMLElement {
  const found = document.getElementById(id);
  if (!found) throw new Error(`missing #${id}`);
  return found;
}

const DEMO_TAGS = [
  ["radio", 48],
  ["Österreich", 21],
  ["projects", 17],
  ["projects/tuner", 9],
  ["projects/garden-shed-with-a-very-long-name-that-does-not-fit", 5],
  ["recipes", 4],
  ["reading", 3],
  ["rowing", 1],
].map(([name, count]) => ({ name: String(name), count: Number(count) }));

const status = el("status");
const editor = createEditor(el("editor-host"), {
  onChange: () => {
    status.textContent = `Changed: ${String(editor.text().length)} characters`;
  },
  onBlur: () => {
    status.textContent = "Blurred";
  },
  onFiles: (files, pos) => {
    const links = files
      .map((f) => `![${f.name}](../attachments/${encodeURIComponent(f.name)})`)
      .join("\n");
    editor.insert(links, pos);
  },
  // Every `.svg` link shows the same drawing; anything else is missing.
  loadImage: (url) =>
    url.endsWith(".svg")
      ? Promise.resolve(`data:image/svg+xml,${encodeURIComponent(DRAWING)}`)
      : Promise.reject(new Error("not found")),
  quickLook: (url) => {
    status.textContent = `Quick Look: ${url}`;
  },
  openLink: (link) => {
    status.textContent = `Open: ${link}`;
  },
  songs,
  pdfs,
  // The core matches and sorts them; here the start of the tag will do.
  suggestTags: (typed) =>
    Promise.resolve(
      DEMO_TAGS.filter(({ name }) => name.toLowerCase().startsWith(typed.toLowerCase())),
    ),
});
editor.load(SAMPLE);
editor.setEnabled(true);

let source = false;
const mode = el("mode");
// The keys of the View menu, for folding.
document.addEventListener("keydown", (event) => {
  if (!event.metaKey || !event.altKey) return;
  if (event.code === "ArrowLeft") editor.fold(event.shiftKey ? "fold-all" : "fold");
  else if (event.code === "ArrowRight") editor.fold(event.shiftKey ? "unfold-all" : "unfold");
  else return;
  event.preventDefault();
});
mode.addEventListener("click", () => {
  source = !source;
  editor.setMode(source ? "source" : "live");
  mode.textContent = source ? "Preview" : "Source";
});

musicMenu(el("add-music") as HTMLButtonElement, {
  state: () => editor.state(),
  edit: ({ spec, focus }) => {
    editor.edit(spec, focus);
  },
  openLink: (url) => {
    status.textContent = `Open: ${url}`;
  },
});

// For checks from the browser console.
Object.assign(window, { editor });
