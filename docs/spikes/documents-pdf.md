# Spike: a PDF in its note, pdf.js against PDFKit

- Branch: `spike/documents-pdf` (prototype in commit `2895f76`, not for `main`)
- Started: 2026-12-09
- Decides: how a note shows a PDF linked with the image syntax (M8, Documents, F-21): pdf.js in the web view, or pages drawn by PDFKit on the native side
- Status: **concluded 2026-12-10: PDFKit draws the pages, the web view shows them as pictures; pdf.js is left out.** Proposed in [ADR-0062](../adr/0062-pdf-pages-drawn-by-pdfkit.md). Measured on the Mac and in the iOS simulator; the native path in the Mac app and a real iPhone are still open

## Question

A PDF linked as `![name](….pdf)` is shown in its note: the first page with the page count, all pages on request, Quick Look for the full view, on the Mac and the iPhone (decided 2026-12-04, `docs/design/next-features.md` §5.1). Two ways to draw the pages:

1. **pdf.js** (Mozilla, Apache-2.0) in the app's web view: the same code on every platform.
2. **PDFKit** on the native side (`schnipsle-apple`, through `objc2`), handing each page to the web view as a picture.

For each: size and licence; time to the first page and memory for a large scan and a long text; whether a PDF can run code or reach the web (N-02) and what the CSP must allow; sharpness; how it fits the live preview and the exports; iOS; files only in iCloud (ADR-0050).

## What was built

On the branch `spike/documents-pdf`, with the scripts in `spike/documents-pdf/` (its README says how to run them):

- **Test PDFs**, all invented:
  - `scan.pdf`: 100 A4 pages, each a 300 dpi colour JPEG with noise and no text layer, as a scanner writes them; 102 MiB, about 1 MiB a page.
  - `text.pdf`: 1000 A4 pages of text in two embedded fonts; 3.2 MiB.
  - `small.pdf`: one page with text, a vector chart and a picture; 23 KiB.
  - `jpx.pdf`: one page whose picture is JPEG 2000 (`/JPXDecode`), as some scanners write it; 0.5 MiB.
  - `hostile.pdf`: one page that tries everything listed under "Can a PDF run code or reach the web" below.
- **PDFKit pages** (`crates/apple/src/pdf_pages.rs`): `PDFDocument` opens the file, `drawWithBox:toContext:` draws a page into a Core Graphics bitmap of the width asked for, on white, and ImageIO encodes it as PNG or JPEG (quality 0.85). `pdf_info` gives the page count and every page's size. `crates/apple/examples/pdf_pages_spike.rs` times this alone.
- **A harness in the app** (`ui/dev/pdf-spike.html`, `ui/src/dev/pdf-spike.ts`, `src-tauri/src/spike_pdf.rs`): when the app starts with `SCHNIPSLE_SPIKE_PDF` set, it opens this page instead of the vault and, for one PDF:
  1. draws the first page at the editor's column width (up to 736 CSS px) times the device pixel ratio, and logs the time until it is on screen;
  2. draws page 1 again at twice that size and saves both, for sharpness;
  3. draws pages 2–20 and keeps them ("all pages on request");
  4. draws up to 200 pages, keeping only the last three, as scrolling would;
  5. releases everything.

  After each step it logs the memory of the app, of the web view's content process and of its GPU process (`proc_pid_rusage`, the pids from WebKit's private `_webProcessIdentifier` and `_gpuProcessIdentifier`).
  - `pdfjs`: the bytes come through a command (as `read_linked_file` gives pictures today), pdf.js 6.5.438 parses them in its worker and draws each page into a canvas.
  - `pdfjs-wasm`, `pdfjs-nowasm`: as `pdfjs`, with pdf.js's WebAssembly decoders or their JavaScript stand-ins served from the app.
  - `native-png`, `native-jpeg`: a command returns the page from `pdf_pages.rs`, shown as an `<img>` with a blob URL (as pictures are shown today).

- **Where:** the Mac release app (`pnpm tauri build --no-bundle`), one launch per approach and PDF, on a MacBook Air M5 with macOS 27.2.1 and a 2× display; and the iPhone 18 Pro simulator with iOS 27.0 (3×, column 368 CSS px), the Rust code built for release, the page from the dev server.

## Results

### Size and licence

|                    | pdf.js 6.5.438                                                                                                                                                                                                                                                    | PDFKit                                                                                           |
| ------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| In the app         | 444 KB (134 KB gzip) in the page and a 1.27 MB worker, minified. The modern build targets current browsers and uses, among others, `Uint8Array.fromBase64`, `Promise.try` and `Math.sumPrecise`; for iOS 16 and 17 there is the legacy build (538 KB and 1.33 MB) | About 250 lines of Rust; PDFKit, Core Graphics and ImageIO are part of the system                |
| For scans          | Its WebAssembly decoders: JPEG 2000 221 KB, JBIG2 104 KB, colour profiles 97 KB                                                                                                                                                                                   | Built in                                                                                         |
| For some text PDFs | 169 CMaps (1.6 MB) for fonts that are not embedded, CJK above all; 0.8 MB of standard fonts                                                                                                                                                                       | Built in                                                                                         |
| Licences           | Apache-2.0; OpenJPEG BSD-2-Clause, PDFium's JBIG2 BSD-3-Clause, qcms MIT, Adobe's CMaps BSD-3-Clause. **The standard fonts include Liberation under GPL-2.0 with a font exception**, which ADR-0005 rules out                                                     | System frameworks; `objc2-core-graphics` (Zlib OR Apache-2.0 OR MIT) is already in the lock file |

Today's web part is about 1.2 MB of JavaScript, so pdf.js would more than double it (2.1 MB with the decoders, 3.7 MB with the CMaps).

### Time to the first page and memory: Mac

pdf.js in the app (release build):

| PDF                      | First page on screen | Of which                                     | Each further page | Memory after the first page (app + web + GPU) | Peaks app / web / GPU |
| ------------------------ | -------------------- | -------------------------------------------- | ----------------- | --------------------------------------------- | --------------------- |
| small, 1 page            | 103 ms               | parse 47 ms (worker start), draw 20 ms       | 13–17 ms (again)  | 204 MiB (144 before)                          | 32 / 207 / 66 MiB     |
| text, 1000 pages         | 108 ms               | parse 39 ms, draw 33 ms                      | 18–19 ms          | 224 MiB (142 before); 491 with 20 pages kept  | 34 / 422 / 75 MiB     |
| scan, 100 pages, 102 MiB | 294 ms               | bytes through the command 82 ms, draw 143 ms | 103–113 ms        | 565 MiB (143 before); 733 with 20 pages kept  | 234 / 808 / 191 MiB   |

PDFKit alone, at the same 1472 px (example program; without the command and the picture's decoding in the web view):

| PDF              | First page, PNG      | First page, JPEG   | Each further page PNG / JPEG | Size of a page PNG / JPEG | Process memory, peak |
| ---------------- | -------------------- | ------------------ | ---------------------------- | ------------------------- | -------------------- |
| small            | 51 ms (encoding 47)  | 9 ms               | 49 / 8 ms                    | 239 / 510 KiB             | 32 MiB               |
| text, 1000 pages | 50 ms (encoding 47)  | 9 ms               | 49 / 9 ms                    | 316 / 615 KiB             | 39 MiB               |
| scan             | 150 ms (drawing 75)  | 73 ms (drawing 63) | 141 / 73 ms                  | 2.0 MiB / 809 KiB         | 118 MiB              |
| JPEG 2000 page   | 294 ms (drawing 204) | 213 ms             | –                            | 2.7 MiB / 761 KiB         | 118 MiB              |

The first PDFKit call in a process takes 37–84 ms more (the framework loads); counting the 1000 pages and their sizes takes 27 ms. The native path inside the Mac app could not be measured: the display went to sleep (see pitfall 2).

### Time to the first page and memory: iOS simulator

The simulator runs on the Mac's processor, so its times are not an iPhone's; they compare the approaches.

| PDF              | pdf.js                 | PDFKit, PNG | PDFKit, JPEG |
| ---------------- | ---------------------- | ----------- | ------------ |
| small            | 227 ms                 | 121 ms      | 74 ms        |
| text, 1000 pages | 190 ms                 | 92 ms       | 91 ms        |
| scan, 102 MiB    | 476 ms                 | 189 ms      | 94 ms        |
| JPEG 2000 page   | 224 ms, **blank page** | 319 ms      | 265 ms       |
| hostile          | 236 ms                 | 111 ms      | 61 ms        |

Each further page, with 20 kept: text 19 ms (pdf.js), 31 ms (PNG), 10 ms (JPEG); scan 149, 85 and 46 ms.

Memory, the peak during a run (app / web content / GPU process):

| PDF              | pdf.js              | PDFKit, PNG        | PDFKit, JPEG       |
| ---------------- | ------------------- | ------------------ | ------------------ |
| text, 1000 pages | 47 / 290 / 106 MiB  | 76 / 373 / 65 MiB  | 76 / 277 / 65 MiB  |
| scan, 102 MiB    | 229 / 529 / 155 MiB | 128 / 227 / 65 MiB | 126 / 225 / 65 MiB |

After the first page of the scan, the three processes together held 400 MiB with pdf.js and 170 MiB with PDFKit, as much as before it was opened. pdf.js holds the whole file in the web content process, and every kept page as a canvas bitmap; PDFKit reads what a page needs from the file, and the web view holds only pictures, which WebKit decodes and drops itself.

### Can a PDF run code or reach the web (N-02)

`hostile.pdf` has JavaScript on opening (`app.alert`, `getURL`, `launchURL`, `submitForm`), a document script, a web address opened with the page, a web link, a link that launches Calculator, a form field with calculation and format scripts, and a picture whose data is a web address. Every address points to a small server on the Mac that logs each request.

- **Neither ran anything.** pdf.js (in the simulator app) and PDFKit (in the simulator app and alone on the Mac) drew the page; no alert or `window.open` reached the page, no request reached the server, nothing was launched.
- **pdf.js 6** has no `eval` or `new Function` left in its page code or worker (the old `isEvalSupported` option is gone). PDF JavaScript lives only in its scripting sandbox (`pdf.sandbox.mjs` with QuickJS), which only the pdf.js viewer loads. Links stay dead as long as the annotation layer is not used.
- **Where the parser runs** differs:
  - pdf.js parses in a worker, which has no access to the app's commands, but draws in the page that holds the app's UI and `__TAURI_INTERNALS__`. A pdf.js bug that runs script there could use every command, deleting notes included. CVE-2024-4367 (pdf.js before 4.2.67) was such a bug, through font code compiled with `new Function`; the app's CSP, which blocks `eval` (checked in the release app), would have stopped that path.
  - PDFKit parses in the app's process, which is not sandboxed on the Mac. It is the parser that Quick Look and Spotlight already run on the same files, and it is updated with the system. The full view needs it anyway, as Quick Look is PDFKit.
- **What the CSP must allow**, checked in the release app on the Mac (Tauri adds hashes to `script-src`): `eval`, WebAssembly and `blob:` workers are all refused. pdf.js's worker from the app's own files loads. pdf.js draws a JPEG 2000 page only with its WebAssembly decoder (checked in the simulator; with `useWasm: false` the page stays blank), so pdf.js for scans needs `'wasm-unsafe-eval'` in `script-src`. PDFKit needs no change: pictures from `blob:` URLs are allowed today.

### Sharpness

Both draw at the device's pixels, so on a Retina display the text is as sharp as the display allows: page 1 of the text PDF at 1472 px, from pdf.js and from PDFKit, is the same when compared at 4× magnification. PDFKit's JPEG at 0.85 shows faint ringing around the letters; PNG shows none.

Zoomed, both are pictures of the column width and need a new drawing; twice the size is four times the pixels (page 1 of the scan from pdf.js as PNG: 2.2 MB at 1× and 6.8 MB at 2×). The note is not zoomed on the iPhone; the zoomable full view is Quick Look, which draws vectors.

### The live preview

Pictures are inline widgets today (`ImageWidget`, a `ViewPlugin`), with the bytes loaded once per note into object URLs (`createImageCache`). Many pages need a block widget from a `StateField`, as scores, song sheets and tables already have (`score.ts`, `song.ts`), whichever approach draws.

- **PDFKit:** each page is an `<img>`, so the widget is close to `ImageWidget` and `ScoreWidget`:
  - `pdf_info` gives every page's size at once (1000 pages in 27 ms), so the widget reserves each page's height before any picture loads, and CodeMirror's height map is right (`estimatedHeight`, as `ScoreWidget` keeps it).
  - All pages on request are `<img loading="lazy">`; WebKit loads, decodes and drops them as they scroll.
  - When CodeMirror throws the widget's DOM away and builds it again, cached object URLs make that instant.
- **pdf.js:** a canvas per page keeps its bitmap whether it is visible or not (20 kept pages of text: about 270 MiB more on the Mac). The widget would need its own virtualisation and release (`canvas.width = 0`), a document object kept per note across widget rebuilds, and drawing again after each rebuild. pdf.js also draws only in animation frames (pitfall 2).

### Exports (ADR-0021, ADR-0033)

- **PDF:** the attached PDF's own pages follow the note, added with `lopdf` (already in the exporter); vectors and text stay. This is the same for both approaches, as it does not draw anything, and works on iOS too.
- **HTML, ODT, DOCX, EPUB:** where a picture of the first page (or of every page) is wanted, PDFKit draws it in Rust during the export, on the Mac and the iPhone, with no web view. With pdf.js the app's web view would have to draw the pages before the export and hand them over, as it engraves scores (ADR-0033): more moving parts for a picture.

### iOS

- PDFKit through `objc2` worked in the simulator from `async` commands on Tauri's worker threads: no Swift plugin call, nothing on the main thread. Each call needs an autorelease pool (pitfall 1).
- pdf.js worked in the simulator (iOS 27.0) with the modern build. iOS 16 and 17 need the legacy build; not tried, as no iOS 16 simulator is installed.
- pdf.js holds the whole file in the web content process (the 102 MiB scan peaked at 529 MiB in the simulator). On an iPhone the system ends a web content process above its limit and the web view goes blank; large scans are a risk there. pdf.js could load byte ranges through a custom protocol instead, at more work. PDFKit maps the file and reads what a page needs.
- **Quick Look** is needed by both: on the iPhone `QLPreviewController`, shown by the Swift plugin as it shows the share sheet (`vault_access().share`, a waiting plugin call from an `async` command); on the Mac `QLPreviewPanel` through `objc2-quick-look-ui` on the main thread, as `share_files` runs. The bindings exist (`objc2-quick-look`, `objc2-quick-look-ui`, `objc2-quick-look-thumbnailing`, Zlib OR Apache-2.0 OR MIT). Not built in this spike.

### Files only in iCloud (ADR-0050)

Both approaches need the whole file on the device: pdf.js its bytes, PDFKit the file; iCloud downloads files whole.

- `Vault::read_linked_file` checks only for an iOS placeholder (`.Name.icloud`). A dataless file on the Mac exists, so its coordinated read would download the whole PDF inside the command and wait. PDFKit opening it would wait the same way.
- So the widget asks first, as the note list does for notes: if the file is dataless or a placeholder, it shows the name, the size and "Download", calls `schnipsle_apple::download`, and draws when the presenter or watcher reports the file.
- With PDFKit, `QLThumbnailGenerator` might give the first page of a file that is not downloaded, from the file provider's thumbnails. Not tested: it needs a folder in iCloud Drive, as the ignored test in `download.rs` does.

## Pitfalls found

1. **An autorelease pool around every PDFKit call.** On a thread without a run loop, as Tauri's command threads are, what PDFKit and Core Graphics autorelease stays until the thread ends: about 10 MiB a page, 2.1 GiB after 200 pages in the example program. With `objc2::rc::autoreleasepool` the process stayed at 8–27 MiB (118 MiB at the peak, drawing a scan).
2. **pdf.js draws only in animation frames**, and WebKit sends none to a window that is covered or while the display sleeps: `page.render()` never finishes, and neither did `img.decode()` for a blob URL. Measurements need the window in front (the harness keeps it on top) and the display on; `load` is the event to wait for on a picture. In the app this only delays drawing until the note is seen.
3. **pdf.js draws a JPEG 2000 page blank without its WebAssembly decoder**, with nothing but a console warning ("Dependent image isn't ready yet"). Its JavaScript stand-ins did not help (`useWasm: false`).
4. **The release CSP refuses WebAssembly, `eval` and `blob:` workers**, while `tauri ios dev` applies no CSP at all (the page at `tauri://localhost` could run `eval` and WebAssembly). Code that depends on the CSP must be tried in a release build.
5. **pdf.js's `standard_fonts` include GPL-2.0 fonts** (Liberation, with a font exception). Ship none of them, or only the BSD-licensed Foxit ones.
6. **pdf.js's modern build does not run on iOS 16**; the legacy build does, a little larger.
7. **PNG costs time:** 40–75 ms to encode a page at 1472 px, against 6–10 ms for JPEG. JPEG is twice as large for a page of text (615 against 316 KiB) and rings faintly around letters; for scans it is half the size of PNG and as good.
8. **Xcode 27.2 without the iOS 27.2 simulator:** `pnpm tauri ios build --target aarch64-sim` fails ("Xcode Simulator SDK 27.2 is not installed") and `pnpm tauri ios dev` opens Xcode instead of building. With `pnpm tauri ios dev` left running, `xcodebuild -scheme schnipsle_iOS -destination id=<an iOS 27.0 simulator>` builds the app, and `xcrun simctl launch` with `SIMCTL_CHILD_…` variables starts it with an environment.
9. **pdf.js takes over the `ArrayBuffer`** given to `getDocument` (it moves to the worker), so its length reads 0 afterwards.

## Recommendation for the ADR

PDFKit draws the pages on the native side, and the web view shows them as pictures; pdf.js is not shipped.

- **Core and shell:** two commands, `pdf_info(note, link)` (page count and page sizes) and `pdf_page(note, link, page, width)` (the picture), resolving the link as `read_linked_file` does and refusing dataless files with `NotDownloaded`. Drawing in `schnipsle-apple` (`pdf_pages.rs` of the spike, with the autorelease pool), on the command's thread.
- **Picture format:** JPEG (0.85) for pages that draw a picture, PNG for the others; Core Graphics can tell from the page's resources. To be settled with fixtures when built.
- **Widget:** a block widget from a `StateField`, with the first page, "n pages", "All pages" and "Quick Look"; each page's height reserved from `pdf_info`; all pages as lazy `<img>`s.
- **Quick Look:** `QLPreviewPanel` on the Mac (`objc2-quick-look-ui`), `QLPreviewController` on the iPhone (the Swift plugin).
- **Files only in iCloud:** a placeholder with "Download", never a read that waits.
- **Exports:** the attached pages after the note in a PDF with `lopdf`; pictures of pages for the other formats from the same Rust code.
- **Other platforms (N-05):** when Linux, Windows or Android come, the same two commands get another renderer (PDFium, BSD-3-Clause, through `pdfium-render`, MIT OR Apache-2.0; Android's `PdfRenderer`). pdf.js stays a fallback there, best in a sandboxed `<iframe>` without the app's commands.

Why: the first page comes faster (simulator: 61–94 ms with JPEG against 190–476 ms), a large scan costs less than half the memory and none of the file sits in the web view, JPEG 2000 and JBIG2 scans need no WebAssembly and no change to the CSP, the bundle does not grow and no font licence needs checking, the exports draw pages in Rust on both platforms, and the PDF parser stays out of the page that holds the app's commands. What it costs: Apple only, so other platforms need another renderer behind the same commands; the parser runs in the app's process, as Quick Look's does; pages are pictures, so text in the note cannot be selected (Quick Look can, and the text sidecar of the next roadmap item makes it searchable).

## Open

- **The native path in the Mac app:** `run-mac.sh` with the display on, about five minutes; the example program covers PDFKit's own time.
- **A real iPhone:** times, PDFKit's peak, and whether the 102 MiB scan under pdf.js ends the web content process.
- **iOS 16:** neither approach tried (no simulator for it).
- **Password-protected PDFs:** not tried; PDFKit reports them (`isLocked`), so the widget can show a placeholder and leave the password to Quick Look.
- **`QLThumbnailGenerator`** for the first page of a file that is not downloaded.
