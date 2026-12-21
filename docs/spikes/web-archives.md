# Spike: a PDF from a web archive, with no network

- Date: 2026-12-21
- Question (ADR-0067 rule 7): can WebKit's print path (ADR-0022) draw a Safari `.webarchive` page by page, using only what the archive holds and loading nothing from the network?
- Answer: yes, with a content rule list made for each archive.

## How it was tried

A Swift program on macOS 27 (Xcode 27.2). It loaded the archive's bytes into a `WKWebView` that is never shown, with `load(_:mimeType:"application/x-webarchive", characterEncodingName:baseURL:)` and JavaScript off. It then printed through `NSPrintOperation` to a file, as `schnipsle_apple::print_pdf` does: A4, 28-point margins, fitted to the width.

The test archive was made with `plistlib`. Its main page and two of its resources (a PNG and a style sheet) had `http://127.0.0.1:8765/` addresses. The page also asked for a style sheet, a script, a picture and a frame that were not in the archive. A small server on that port logged every request.

## Findings

| Run                                                                         | Requests to the server                         | Pictures in the PDF                                     |
| --------------------------------------------------------------------------- | ---------------------------------------------- | ------------------------------------------------------- |
| No rules                                                                    | 3 (the missing style sheet, picture and frame) | the archived picture, and the missing one's placeholder |
| One rule, block `.*`                                                        | none                                           | none: the archived picture was blocked too              |
| Block `.*`, then `ignore-previous-rules` for each address the archive holds | none                                           | the archived picture                                    |

- Content rules also apply to resources that WebKit takes from the archive, so blocking everything blocks the archive's own pictures. The rule list therefore blocks everything and then lets through exactly the archive's addresses: `^` + the escaped address + `$`, one rule per resource. An address in the archive is served from the archive, so this lets nothing reach the network.
- The list is compiled for each archive (`WKContentRuleListStore`). With 5 to 37 rules it compiled in milliseconds.
- Three of the owner's web archives (0.4 to 1.6 MB) gave PDFs of 1 to 3 pages, with their pictures, in 0.27 to 0.35 s each, from load to printed file. The 72 archives of the library take about 25 s.
- With JavaScript off, a page that builds its content with scripts shows only what its HTML holds. JavaScript stays off: an archive is a page from the web.

## For the build

- `schnipsle_apple::print_pdf` gets a second kind of page: a web archive's bytes, loaded with the MIME type above and the rule list made from the archive's `WebMainResource` and `WebSubresources` addresses.
- A failed load, a failed print or no file means no PDF. The note then keeps the web archive alone (ADR-0067 rule 7).
