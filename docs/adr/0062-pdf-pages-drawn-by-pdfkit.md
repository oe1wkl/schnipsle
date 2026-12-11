# ADR-0062: PDF pages in notes, drawn by PDFKit

- Status: Accepted
- Date: 2026-12-10
- Deciders: Willi Kraml
- Related: F-21, N-02, N-05, ADR-0005, ADR-0007, ADR-0015, ADR-0021, ADR-0033, ADR-0050, [spike](../spikes/documents-pdf.md)

## Context

A PDF linked with the image syntax (`![name](….pdf)`) is shown in its note, and a plain link stays a link (decided 2026-12-04, `docs/design/next-features.md` §5.1). The note shows the first page with the page count, all pages on request, and Quick Look gives the full view, on the Mac and the iPhone. Later a PDF export puts the attached PDF's pages after the note. The vault is to hold about 2 GB of scanned papers, most of them only in iCloud on the iPhone (ADR-0050).

Two ways to draw the pages were compared in a spike (`docs/spikes/documents-pdf.md`), on the Mac and in the iOS simulator, with a 100-page scan of 102 MiB, 1000 pages of text, a JPEG 2000 page and a hostile PDF:

- **pdf.js 6.5.438 in the web view.** First page 103–294 ms on the Mac and 190–476 ms in the simulator. The whole file goes into the web content process: the scan peaked at 808 MiB there on the Mac and 529 MiB in the simulator, a risk on an iPhone, whose system ends a web content process above its limit. A JPEG 2000 scan is drawn blank unless its WebAssembly decoder is shipped and the CSP allows `'wasm-unsafe-eval'`. It adds 1.7–3.7 MB to the web part, needs its legacy build for iOS 16, and its standard fonts include GPL-2.0 fonts. It draws in the page that holds the app's commands. It would run on every platform.
- **PDFKit on the native side**, each page handed to the web view as a PNG or JPEG. First page 61–94 ms in the simulator with JPEG (PNG costs 40–75 ms more to encode), the three processes no larger after the scan's first page than before it; every kind of scan drawn, no change to the CSP, nothing added to the bundle. Apple only.

Neither ran PDF JavaScript, followed a link or reached the network. Both draw text equally sharp at the device's pixels.

## Decision

PDFKit draws a PDF's pages on the native side, and the note shows them as pictures. pdf.js is not part of the app.

1. **Which links:** an image whose destination resolves to a file in the vault ending in `.pdf` (case ignored) is shown as a PDF; every other link to a PDF stays a link. The rule goes into format.md §5.5, with fixtures, when this is built. A PDF added to a note (dropped, pasted or chosen) is linked with the image syntax, as a picture is, so it shows; taking away the `!` leaves a link (asked for by the owner on 2026-12-10, after trying it).
2. **Drawing** (`schnipsle-apple`, through `objc2-pdf-kit` and `objc2-core-graphics`, ADR-0015):
   - `PDFDocument` opens the file; `drawWithBox:toContext:` draws a page's crop box into a bitmap of the width asked for, on white; ImageIO encodes it.
   - JPEG (quality 0.85) for a page that draws a picture, PNG for the others, told from the page's resources. Settled when built (2026-12-10): a picture is an image XObject named by the page, inherited from the page tree, or in a form up to three deep, with 8 bits or more per component, not an image mask, and at least a quarter of the page's area in pixels at 72 per inch. A logo stays PNG, and so does a one-bit scan, which PNG keeps sharp and small. Tested with PDFs the tests write (`pdf_pages.rs`).
   - A page is drawn at most 3072 pixels wide and with at most 12 million pixels; a very tall page is drawn narrower.
   - Every call runs inside an autorelease pool, on the command's own thread; nothing waits on the main thread, on the Mac or the iPhone.
3. **Commands** (`src-tauri`, `async`): `pdf_info(notePath, link)` gives the page count and each page's size; `pdf_page(notePath, link, page, width)` gives one page as picture bytes. Both resolve the link as `read_linked_file` does, and a file that is not on the device is refused with `NotDownloaded` before anything reads it.
4. **In the editor** (ADR-0007): a block widget from a `StateField`, as scores have:
   - the first page at the column's width times the device pixel ratio, the page count, "All pages" and "Quick Look";
   - each page's height reserved from `pdf_info`, so the editor's heights are right before a picture arrives;
   - all pages, on request, as `<img loading="lazy">` with object URLs, kept per open note like pictures, released when another note opens;
   - on the line being edited the Markdown shows, with the widget after it, as for pictures.
5. **Quick Look** opens the PDF in the system's viewer: `QLPreviewPanel` on the Mac (`objc2-quick-look-ui`, main thread), `QLPreviewController` on the iPhone, shown by the Swift plugin as the share sheet is. Built 2026-12-11: the block's **Quick Look** button, also for a PDF that needs a password, whose password Quick Look asks for. On the Mac a small controller is put into the window's responder chain once, behind the window, as the panel shows what the first object there that accepts to control it gives; the panel's Open with Preview replaces the block's Open button of the first build.
6. **Files only in iCloud** (ADR-0050): the widget shows the file's name and size with "Download", asks iCloud for the file (`download`), and draws when the file is reported there. Nothing waits for a download inside a command. Built 2026-12-11, with two differences: the size is left out, as a placeholder does not give it on every system; and as the watcher reports notes only, not attachments, the note asks for the PDF's page sizes again every two seconds for up to five minutes after the download is asked for, a check that reads nothing while the file is not there, and shows "Download" again if it gives up.
7. **Exports** (ADR-0021): in a PDF the attached PDF's pages follow the note, added with `lopdf`, on the Mac and the iPhone; for the other formats the exporter can draw pages as pictures with the same Rust code, without the web view. What each format gets is decided with the export rules.
8. **Other platforms** (N-05): Linux, Windows and Android get their own renderer behind the same two commands when they come: PDFium (BSD-3-Clause) through `pdfium-render` (MIT OR Apache-2.0), or Android's `PdfRenderer`. pdf.js is the fallback there, in a sandboxed `<iframe>` without the app's commands.

## Options considered

| Option | Pros | Cons |
| --- | --- | --- |
| **PDFKit pages as pictures** (chosen) | Fastest first page; the file never enters the web view, so large scans cost little memory there; every kind of scan drawn; no CSP change and no bundle growth; no new licences; exports draw pages in Rust on both platforms; the parser stays out of the page that holds the app's commands; Quick Look uses the same engine | Apple only, so other platforms need another renderer; the parser runs in the app's process (as Quick Look's does); pages are pictures, so their text cannot be selected in the note; PNG pages cost tens of ms to encode |
| pdf.js in the web view | One renderer for every platform; vector redrawing at any zoom; a text layer could make text selectable | 1.7–3.7 MB more web code, a legacy build for iOS 16; GPL-2.0 fonts among its standard fonts; the whole file in the web content process (529–808 MiB peak for the 102 MiB scan); JPEG 2000 and JBIG2 only with WebAssembly and `'wasm-unsafe-eval'` in the CSP; a canvas per page to manage; draws in the page that holds the app's commands; exports need the web view to draw pages |
| pdf.js in a sandboxed `<iframe>` | As pdf.js, without access to the app's commands | All the costs of pdf.js, plus passing bytes in and pictures out between frames |
| `QLThumbnailGenerator` only | Drawn in a system process; may give a first page for a file not yet downloaded | Thumbnails only, no "all pages"; not tried |

## Consequences

- Positive:
  - A scanned archive of gigabytes is shown on the iPhone without loading a whole PDF into the web view.
  - The bundle, the CSP and the licence list stay as they are.
  - Exports and the note use the same drawing.
- Negative:
  - Text in a shown PDF cannot be selected or found in the note; Quick Look can, and the text sidecar (the next roadmap item) makes it searchable.
  - Each platform beyond Apple's needs its own renderer.
  - A PDFKit flaw would reach the app's process, which is not sandboxed on the Mac. PDFKit is the system's own PDF parser, which Quick Look and Spotlight already run on these files, and it is updated with the system.
- Follow-up work:
  - format.md §5.5 (which links are shown), fixtures, and the manual.
  - The commands, the widget, Quick Look on both platforms, the download placeholder.
  - The rule for JPEG or PNG, with fixtures.
  - Measured on a real iPhone, and the native path in the Mac app (left open by the spike).
  - Password-protected PDFs: a placeholder, the password left to Quick Look.
