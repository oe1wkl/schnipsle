# Next features: analysis and roadmap proposal

- Date: 2026-12-04
- Status: discussed with the owner on 2026-12-04; the decisions are at the end, and the work is in `docs/roadmap.md` (M7, M8, M9)
- Input: the owner's experience and first feedback from people who tried the app
- Related: `docs/roadmap.md` (M7), `docs/design/hld.md` (F-xx), ADR-0005, ADR-0009, ADR-0012, ADR-0019, ADR-0022, ADR-0025, ADR-0033, ADR-0035, ADR-0037, ADR-0050

This looks at six items: a playback bug, printing, a vault archive for moving and backing up notes, more kinds of rendered blocks, documents (PDFs) as notes, and an import from Yojimbo. For each: what exists, what it takes, the risks, and a size (S: days, M: about a week, L: more than a week). The proposal for the roadmap is at the end.

## 1. Bug: music plays without sound

**Seen:** on the Mac, after some time, Play showed the tune as playing but nothing sounded; after quitting and starting the app it worked again.

**What the code does** (`ui/src/score.ts`, `play`): it marks the tune as playing first, then loads the piano samples (`synth.init`), renders the tune (`synth.prime`) and starts it. Since 2026-11-12 it replaces an audio context that is not `running` (after the Mac slept or the output changed); 0.9.0 and 0.9.1 have that.

**Likely causes**, from reading abcjs 6.7.2 (both fit "restarting fixes it", as both live in the web page's memory):

1. **abcjs never retries a sample that failed once.** `load-note.js` keeps the promise of every sample in a global cache (`sounds-cache.js`), also when it rejects, and `create-synth.js` counts a cached entry as loaded. A sample whose loading or decoding failed once (for instance `decodeAudioData` on a context that was being closed or was interrupted) stays failed until the page is loaded again. In `placeNote` a note whose rendering fails is dropped without a word ("Just drop the note"), so a tune can play as silence.
2. **Priming can hang.** `prime` resumes a `suspended` context, and suspends and resumes an `interrupted` one, before it resolves. If the web process's audio output is broken (output device gone, audio daemon restarted), that promise may never resolve. The bar then shows the tune as playing (it is marked before `init`), and nothing sounds.

**Proposed fix (S):**

- Mark a tune as playing only once it has started, and show "Loading…" until then.
- A time limit on `init` and `prime` (a few seconds), and a check after `start` that `context.currentTime` moves. If either fails: close the context, drop failed samples from abcjs's cache, try once more, and otherwise say that no sound could be played.
- Drop rejected entries from abcjs's sample cache. The cache is not exported, so this needs a small patch of abcjs (`pnpm patch`) or our own sample loading in front of it.
- Write what happened (context state, sample rate, load and prime times, failed samples) to Settings › Diagnostics, so the next time gives evidence and not a guess.

**Belongs in M7**, as a bug found in the beta.

**Found later (2026-12-05):** the sound goes every time the Mac has slept. It is a WebKit bug (bug 276687): the shared audio output stays stopped while every context says it runs, until a context that alone holds it is suspended and resumed. The fix and what was tried are in `docs/roadmap.md` under "Music without sound".

## 2. Printing

**What exists:** every PDF export already goes through the print path. On the Mac, `WKWebView`'s print operation saves to a file (ADR-0022). On the iPhone, `UIPrintPageRenderer` does the same (ADR-0037). Afterwards `lopdf` adds the links, page numbers and table of contents (ADR-0029). Today the user exports a PDF and prints that.

**Proposal:** File › Print… (⌘P) on the Mac, and Print in the Export menu on the iPhone. Both make the PDF exactly as the export does, from the note, the selected notes or a book note, into a temporary folder, then hand it to the system:

- **Mac:** `PDFDocument.printOperation(for:scalingMode:autoRotate:)` with the print panel shown. The panel offers the printer, copies, pages, and "Save as PDF" too. The paper size comes from Page Setup (`NSPrintInfo.shared`) and not from the export dialog.
- **iPhone:** `UIPrintInteractionController` with the PDF file. AirPrint and its panel come from the system.

**Why not print the web view directly:** the page numbers, contents page and PDF links are added after WebKit has printed. Printing the PDF gives the same pages as the export, with no second layout to keep right.

**Size: S** (one command, one binding per platform in `schnipsle-apple`, the menu item, the strings, a manual section). **Risk:** low; the hard part (pages) exists. A small ADR is still needed for where Print sits and which paper size wins.

## 3. Vault archive: move notes to another vault, and back up

**What exists:**

- The zip layout of the export (2026-11-16) packs exported notes, which are converted (HTML and so on), not the vault's files.
- The Markdown import keeps a note's text and front matter but gives every note a new `id` (§12.1). Its history stays behind, and a second import makes duplicates instead of updates.

So today there is no way to move notes between vaults without losing identity and history.

**Proposal: a Schnipsle archive is a small vault in a zip file.** Export › "Schnipsle archive" writes, for the notes chosen (one, a selection, a tag folder, a smart folder, or the whole vault):

- `notes/…`: the note files byte for byte, front matter included;
- `attachments/…`: only the attachments those notes link to, with their sidecars;
- optionally `.notesapp/history/<id>/` for those notes (a switch, on by default for a whole-vault archive);
- `.notesapp/vault.yaml`: a new vault id; `smart-folders.yaml` for a whole vault;
- a small manifest `.notesapp/archive.yaml`: the source vault's id and name, the date, what was chosen, and the app version.

Unzipped, it is a valid vault that the app opens as it is (N-01). For a backup, nothing more is needed to restore.

**Import of an archive** (a new source in File › Import…, through the existing pipeline, ADR-0012 and ADR-0019):

- **Keeps the `id`, `created` and `modified`**, unlike the other sources.
  - The same `id` with the same text: skipped.
  - The same `id`, changed only in the archive: updated, the old text going into the history first.
  - Changed on both sides: kept as a conflict, as §4 handles two files with one `id`.
- **Attachments** are content-addressed (§6), so merging is copying the ones missing.
- **History snapshots** are immutable files named by time (§7), so merging is copying the ones missing.
- **Smart folders** are added under their name, numbered if the name is taken.
- Dry run, report, import log and undo as for every import.

**Backup:** a whole-vault archive with history (and trash, optionally) is the backup. A reminder ("last archive 30 days ago") or a scheduled archive into a chosen folder could come later; Time Machine and iCloud already cover much of it on the Mac.

**iPhone:** exporting an archive works there as every export does (share sheet, Files). Importing an archive could be the first import on the iPhone, as it needs no conversion; today the roadmap keeps import on the Mac.

**Size: M.** It needs:

- a format note (the archive manifest, format.md §12 for the source `schnipsle-archive`, keeping ids);
- an ADR;
- fixtures (an archive, a vault before and after);
- the exporter layout and the import adapter.

The data-safety work (N-04) is the main cost: an import that keeps ids must never overwrite a note changed elsewhere.

## 4. More rendering in notes

**What exists:** fenced blocks `abc` and `chordpro` are rendered in the editor (ADR-0031, ADR-0032). For exports the web view renders each block to SVG, and Rust cleans the SVG before it goes into the document (ADR-0033). This is a general mechanism: any renderer that runs in the web view and gives SVG can join it. Each new block type is a format change (format.md §5, ADR, fixtures), as `abc` and `chordpro` were. The blocks stay plain Markdown that other tools show as code or render themselves (GitHub renders Mermaid).

| Kind      | Library and licence                                                                          | Runs offline on Mac and iPhone                                                                                                       | Size (to measure)                                                     | Fit                                                                                                                                                                                                                                                                                                                               | Size of work             |
| --------- | -------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------ |
| Mermaid   | `mermaid`, MIT                                                                               | Yes, in the web view                                                                                                                 | Large JS bundle; load on demand like abcjs                            | Very good: the most asked for; SVG out. Labels must be SVG text (`htmlLabels: false`), as the export's SVG cleaner drops `foreignObject`                                                                                                                                                                                          | M                        |
| Vega-Lite | `vega`, `vega-lite`, BSD-3-Clause                                                            | Yes                                                                                                                                  | Medium                                                                | Good: SVG out. Needs Vega's CSP-safe expression interpreter, as the app's content-security policy has no `unsafe-eval`. Data inline, or from a CSV attachment through `read_linked_file`; never from the web (N-02)                                                                                                               | M                        |
| D2        | `@terrastruct/d2` (D2 compiled to WebAssembly), MPL-2.0, allowed by `deny.toml`              | Yes, in a web worker                                                                                                                 | Large (a Go program as WASM); measure first, especially on the iPhone | Good diagrams, but heavy. Desktop-only through the `d2` program is the fallback                                                                                                                                                                                                                                                   | M, after a size spike    |
| MusicXML  | OpenSheetMusicDisplay (OSMD), BSD-3-Clause, on VexFlow, MIT. Verovio is LGPL, so not allowed | Engraving yes. Playback: OSMD's own player is for sponsors only; the open `osmd-audio-player` (MIT) is no longer maintained          | Medium                                                                | MusicXML files are long XML, so better as an attachment shown inline (`![Score](../attachments/…/x.musicxml)`) than as a block in the text. Playback could reuse the app's abcjs synthesizer and piano samples: it already plays a list of note events (`setUpAudio` tracks), which can be built from OSMD's model. Needs a spike | L                        |
| R         | R is GPL; webR (R as WebAssembly) is GPL too, very large, and loads packages from the web    | No. Cannot be in the app (ADR-0005, App Store), so desktop only, through `Rscript` as an external program, as with Pandoc (ADR-0025) | —                                                                     | Running code from a note is a security question: a synced or imported note must never run code by itself. It would need an explicit "Run" per block, the output stored as an attachment so the iPhone and exports show it. The iPhone could never run it                                                                          | L, and a security review |

**Recommendation:**

1. Mermaid and Vega-Lite first, together, with the "rendered block" mechanism of ADR-0033 made general (one registry of block renderers for the editor and the export).
2. D2 after a spike on size and speed.
3. MusicXML as its own item after the spike on playback.
4. R not planned. If wanted later, as "run a block on the Mac" with stored output, its own ADR and a security review.

## 5. Documents in the vault (Yojimbo's PDF archive, in Schnipsle)

**The idea:** each PDF (scan, image, any file) gets a note of its own. The note has a title, tags, dates and the comments, and the file is an attachment it shows. This fits the format as it is:

- notes are files with `id`, `created` and tags (§4, §5.3);
- attachments are content-addressed, so a file added twice is stored once (§6);
- tag folders and smart folders give Yojimbo's tag collections.

What is missing:

### 5.1 Showing a PDF in the note (M)

- **Syntax:** `![Invoice 2024-03](../attachments/ab/ab12….pdf)`, the image syntax for a PDF, means "show it here". A plain link (`[…](….pdf)`) stays a link. This is valid CommonMark; other tools show a broken image or a link. It needs a note in format.md §5.5 and an ADR (Obsidian's `![[file.pdf]]` is not CommonMark, so not this).
- **In the editor:** a preview of the first page with the page count, which can be opened to all pages inline and to the full system viewer (Quick Look on both platforms).
- **Two ways to draw the pages, to settle in a spike:**
  - **pdf.js** (Apache-2.0) in the web view: the same on Mac and iPhone, pages drawn on demand.
  - **PDFKit** (already a dependency of `schnipsle-apple`) drawing page images natively.

  My leaning: pdf.js for the pages in the note, and PDFKit for text and list thumbnails.

  Settled by the spike of 2026-12-10 (`docs/spikes/documents-pdf.md`, ADR-0062, proposed): PDFKit draws the pages in the note too; pdf.js is left out.

- **On the iPhone** links to files cannot be opened yet (`open_with_system` returns an error there), so the inline view or Quick Look is needed there anyway.
- **Exports:**
  - In a PDF export, the attached PDF's pages could follow the note (`lopdf` is already in the exporter).
  - In HTML and zip exports, the file is copied as the zip layout copies attachments.

### 5.2 Finding a document by its text (M)

- Scans are only useful in an archive if their text can be searched.
- PDFKit gives a PDF's text layer (`PDFDocument.string`) on the Mac and the iPhone. Scanners that OCR write one, and 907 of the owner's 949 Yojimbo PDFs have text.
- PDFs without text need OCR: Vision (`VNRecognizeTextRequest`) runs on the device on both platforms. That is a later step.
- **Where the text lives is a decision:**
  - The index is per device (ADR-0009). With about 2 GB of PDFs in iCloud, the iPhone keeps most of them dataless (ADR-0050), so it cannot extract their text without downloading everything.
  - Hence the proposal: store the extracted text once, in the vault, as a sidecar next to the attachment (`<sha256>.pdf.txt`, beside the existing `.yaml` sidecar). Every device indexes it without the PDF.
  - That is a format change (format.md §6, ADR, fixtures), and an additive one.

### 5.3 Adding documents (S–M)

- Drop or choose many files at once: one note per file. The title comes from the file name, `created` from the file's date, and the tags from a field like the import's "Add tags" (ADR-0043) or from the tag folder shown.
- This is close to an import: the same pipeline gives a dry run and undo.
- On the iPhone later: scanning with the document camera (VisionKit) straight into a new note.

### 5.4 Size of the vault

About 2 GB of PDFs in the iCloud vault is fine for the Mac. On the iPhone files download when opened (ADR-0050 covers dataless files; the download on the iPhone needs checking). The performance work (N-03) measured 10,000 notes, not gigabytes of attachments. A check with a large vault is part of this item.

## 6. Import from Yojimbo

**Why from the store:** Yojimbo's export loses the tags. The importer would read Yojimbo's library directly, on the Mac only, read-only, like the Apple Notes import (ADR-0019).

**What the owner's library looks like** (looked at read-only on 2026-12-04, counts only, no contents read):

- **Location and storage:** `~/Yojimbo/Database.bbyojimbostorage`, a Core Data SQLite store (`Contents/Database/Database.sqlite`, with WAL), Yojimbo 4.7. Large files live beside it in `.Database_SUPPORT/_EXTERNAL_DATA/` (919 files, 1.9 GB).
- **Items:** 1,260 in `ZITEM`: 949 PDF archives, 221 bookmarks, 72 web archives, 9 notes, 7 images, 2 serial numbers.
  - 21 are in Yojimbo's trash.
  - None is encrypted.
  - 568 have comments; 3 are flagged.
- **Tags:** 164 in `ZTAG`, with 1,814 assignments (`Z_15TAGS`) on 1,122 items.
  - 13 tag names contain spaces.
  - 6 are digits only, which are not tags by §5.3 (a tag needs a letter).
  - Folders are not used; there are 3 tag collections.
- **File contents** (`ZBLOB`): a leading byte `01` means the bytes follow in the row; `02` means a 37-character file name in `_EXTERNAL_DATA` follows.
  - PDFs are stored as plain PDF files.
  - Web archives are binary plists (Safari `.webarchive`).
  - Notes are binary plists, probably an archived attributed string.
  - Images are JPEG or GIF.
- **Text Yojimbo extracted** (`ZBLOBSTRINGREP`): there for 1,012 items (8 MB), including 907 of the PDFs.
- **Dates:** Core Data seconds since 2001-01-01, from 2006 to 2025.
- **Identity:** `ZUUID` serves as `source_id`, for re-import (§12.3).

**Mapping proposal:**

| Yojimbo                | Schnipsle                                                                                                                                                                                                                            |
| ---------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| PDF archive, image     | A note per item: the name as title heading, the comments as text, the file as an attachment shown inline (5.1), the tags on the final tag line                                                                                       |
| Note                   | A note; text from the archived attributed string (decoded with `NSKeyedUnarchiver` in `schnipsle-apple`, then through the HTML importer's conversion)                                                                                |
| Web archive            | A note with the source URL, the `.webarchive` attachment kept as it is, and a PDF made from it through the print path, shown in the note and searched, so the iPhone can show it too                                                 |
| Bookmark               | A note with the URL and comments; a switch per kind of item in the dialog lets them be skipped. The owner cleans up the obsolete ones in Yojimbo first                                                                               |
| Serial number          | Skipped and reported: licence keys do not belong in plain files synced to iCloud                                                                                                                                                     |
| Tags                   | Source tags as rule 5 of §12.1 does (spaces become `-`). Tags made only of digits get a prefix chosen in the dialog, `year` by default: `2019` → `#year/2019` (in the owner's library they are all years; in others they may not be) |
| Flagged                | A tag such as `#flagged`                                                                                                                                                                                                             |
| Tag collections        | Smart folders (only 3: their predicates are archived `NSPredicate`s, simpler to make again by hand)                                                                                                                                  |
| Trash, encrypted items | Skipped and reported (the owner's library has no encrypted items)                                                                                                                                                                    |
| Dates                  | `created` from `ZDATECREATED`, `modified` from `ZDATEMODIFIED`                                                                                                                                                                       |
| Text Yojimbo extracted | The text sidecar of 5.2, so search works at once without extracting again                                                                                                                                                            |

**How it reads:** it copies `Database.sqlite`, `-wal` and `-shm` to a temporary folder and opens the copy read-only, so a running Yojimbo is never disturbed and recent changes in the WAL are seen. External files are read in place. `rusqlite` is already a dependency.

**Size: M**, after 5.1 to 5.3. Without them an import gives notes with PDF links and no view and no search. The schema is Yojimbo's private format and may change between versions; the importer should check the model version and refuse what it does not know.

## 7. Quick capture (added 2026-12-05)

**Asked for by the owner:** make a note quickly from the clipboard, from a file in the Finder, or from a web page, without first going through the app's own flow. Yojimbo does this with its Quick Input panel, its Drop Dock, a Services menu item and bookmarklets. Once Yojimbo is retired, Schnipsle has to take that over.

**What exists:**

- New Note (⌘N) makes an empty note.
- Pictures can be pasted or dropped into a note (F-02).
- There is no handling of files opened with the app, no URL scheme, no global shortcut and no share extension.

**One core function for every way in:** `Vault::capture` in `schnipsle-core` takes an optional title, text, a URL, files and tags. It writes one note with its attachments, as format.md §10 says:

- the files are stored as attachments (§6); a PDF or picture is shown with the image syntax (decision 2 below) and other files are linked;
- the URL becomes a link under the title;
- the tags go on a final tag line, as for imports.

Captured notes also get an inbox tag (`#inbox` by default, a setting), so they can be sorted later. Each way in below only collects what to capture and calls that function. A captured note is an ordinary note, so the format does not change.

**Ways in, in the order proposed:**

| Way                      | What it does                                                                                                                                                                                                                                                                     | Where                       | Size                                                                                       |
| ------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------- | ------------------------------------------------------------------------------------------ |
| New Note from Clipboard  | A menu item and shortcut that takes what the clipboard holds: text, a URL, pictures, or files copied in the Finder                                                                                                                                                               | Mac; a button on the iPhone | S                                                                                          |
| Files given to the app   | Files dropped on the note list or the Dock icon, or opened with Open With › Schnipsle, each become a document note (5.3). Tauri reports them as `RunEvent::Opened`, with document types declared in the Mac's `Info.plist`                                                       | Mac                         | S                                                                                          |
| Quick entry panel        | A global shortcut, chosen in Settings, opens a small panel over any app with a title, text, tags and dropped files. Save writes the note and closes the panel; the main window stays as it is. `tauri-plugin-global-shortcut`                                                    | Mac                         | M                                                                                          |
| Services                 | "New Schnipsle Note" in the Services menu of every app and in the Finder's Quick Actions: the selected text, or the selected files. Declared with `NSServices` in `Info.macos.plist`, with a service provider in `schnipsle-apple`                                               | Mac                         | S–M                                                                                        |
| A `schnipsle://new` link | Takes `title`, `text`, `url` and `tags`. Works as a bookmarklet in any browser, and from Shortcuts, Alfred or Raycast. Any web page could open such a link, so it never saves on its own: it opens the quick entry panel filled in, and the user saves. `tauri-plugin-deep-link` | Mac, and the iPhone         | S–M                                                                                        |
| Share extension          | "Schnipsle" in the share sheet of Safari, the Finder, Files, Photos and other apps. The extension runs apart from the app and cannot reach the vault, so it writes what it gets into an inbox folder of an app group; the app files it into the vault the next time it runs      | iPhone and Mac              | M–L: an extension target in the hand-patched Xcode project, an app group, App Store review |

The Tauri plugins are under MIT or Apache-2.0.

**Data safety:** what is captured is written at once (panel, clipboard, Services), or kept in the app group's inbox until it is in the vault (share extension). It is never held only in memory. A capture that cannot be written stays in the panel with a message: as with ADR-0042, no text is dropped.

**Security:** the link and the share extension take content from other programs. It is stored as text and files and never run. A link never writes without the user's Save.

**Proposal:** put it in M8, after Documents, since captured files become document notes. Order:

1. the clipboard and files given to the app;
2. the quick entry panel with its global shortcut;
3. Services;
4. the link;
5. the share extension last; it is the iPhone's way in, for scans from Files and pages from Safari.

It needs requirement F-25, an ADR (the ways in, the inbox tag, the link's parameters and why it never saves on its own), and a section in the manual.

## Proposal for the roadmap

| Where                          | Item                                                                                                                                        | Size | Why there                                                                     |
| ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------- | ---- | ----------------------------------------------------------------------------- |
| **M7 (1.0)**                   | Playback without sound: robust start, retry, diagnostics (1)                                                                                | S    | A bug found in the beta                                                       |
| **M7 (1.0)**, in a 0.9.2 beta  | Print on the Mac and the iPhone (2)                                                                                                         | S    | Expected of a note app; reuses the PDF path; reads only, so no risk to data   |
| **M8 – Archive and documents** | Schnipsle archive: export and import keeping ids, backup (3)                                                                                | M    | Safe moving and backing up of a vault, before it holds 2 GB of scanned papers |
|                                | Documents: PDFs shown in notes, many files added at once, PDF pages in PDF exports (5.1, 5.3)                                               | M    | The core of the Yojimbo use                                                   |
|                                | Text of documents in search, through a text sidecar (5.2); OCR later                                                                        | M    | An archive of scans is only useful if it can be searched                      |
|                                | Quick capture: clipboard, files given to the app, a quick entry panel, Services, a `schnipsle://` link, then a share extension (7)          | M–L  | Takes over Yojimbo's quick input when it is retired                           |
|                                | Yojimbo import (6)                                                                                                                          | M    | The owner's 949 PDFs and 164 tags                                             |
| **M9 – Diagrams**              | General rendered blocks; Mermaid and Vega-Lite (4)                                                                                          | M    | Asked for, permissive licences, the export path exists                        |
|                                | D2, after a spike on size (4)                                                                                                               | M    | Heavy WASM                                                                    |
|                                | MusicXML engraving, playback after a spike (4)                                                                                              | L    | Fits the music work; playback unsolved                                        |
| **Later** (as now)             | Note links and backlinks (F-12), German UI, import on the iPhone (an archive import could come first), OCR of scans, scanning on the iPhone |      |                                                                               |
| **Not planned**                | R in notes (4): GPL, desktop only, code run from notes                                                                                      |      | Reconsider only with an explicit run and a security review                    |

Each M8 and M9 item needs a requirement in `hld.md` (new F-19 onwards), an ADR, and format.md changes with fixtures where it says so above.

## Decisions (2026-12-04)

The owner took every recommendation:

1. **Print is in 1.0**, in a 0.9.2 beta. It only reads notes, so it puts no data at risk, and the beta weeks test it.
2. **A PDF is shown with the image syntax** `![name](….pdf)`; a plain link stays a link. The same syntax serves later kinds of files (MusicXML, audio, video).
3. **The text of a document is stored once in the vault**, as a sidecar beside the attachment, written only if missing. Attachments never change (§6), so the text never goes stale; the iPhone searches every document without downloading it; OCR text goes to the same place later. Readers that do not know the sidecar ignore it (§1), so the format stays 1.
4. **Yojimbo:**
   - Bookmarks are imported with their URL and comments, after the owner has cleaned them up in Yojimbo. The dialog has a switch per kind of item.
   - Web archives keep their `.webarchive` file and get a PDF made from it, which is shown and searched.
   - Serial numbers are skipped and reported.
   - Tags made only of digits get a prefix chosen in the import dialog, `year` by default (`2019` → `#year/2019`). In the owner's library they are all years; in other libraries they may not be, so the prefix is a choice and not fixed.
5. **One vault** holds notes and documents, about 2 GB in iCloud, so one search and one set of tags covers both. M8 measures such a vault on the Mac and the iPhone.
6. **R is not planned.** It cannot be in the app (GPL), would run on the Mac only, and runs code from notes. Charts from data are covered by Vega-Lite.
7. **Quick capture** (added 2026-12-05, §7) joins M8, after Documents.

## Changed later (2026-12-07)

1.0 is released after M8, perhaps with some items of M9, and no longer at the end of M7. The rows marked "M7 (1.0)" above are in the 0.9.x betas; the betas go on as 0.9.x until 1.0 (`roadmap.md`, Release 1.0).
