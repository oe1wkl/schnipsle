# ADR-0063: The text of documents, stored once beside the attachment

- Status: Accepted
- Date: 2026-12-11
- Deciders: Willi Kraml
- Related: F-09, F-15, F-21, F-22, N-03, ADR-0009, ADR-0050, ADR-0061, ADR-0062, format.md §6

## Context

PDFs show in their notes (ADR-0062). A document archive is only useful if search finds what is written in the documents: invoices by their number, letters by a name in them. The vault is to hold about 2 GB of PDFs (`docs/design/next-features.md` §5.4), most of them in the owner's Yojimbo library, whose import (F-22) brings 949 PDFs, 907 of them with text.

- The search index is per device and rebuilt from the vault (ADR-0009). An index can only hold a PDF's text if the device can read the PDF.
- On the iPhone most of those PDFs stay in iCloud, not downloaded (ADR-0050). Getting their text there would mean downloading 2 GB, which the app never does by itself.
- PDFKit gives a PDF's text layer (`PDFPage.string`) on the Mac and the iPhone. Scanners that recognise text write one. PDFs without text need OCR (Vision), a later step.
- An attachment never changes: its name is the SHA-256 of its content (format.md §6). The text of a file is therefore fixed too.

On 2026-12-04 the owner decided to store the text once in the vault, as a sidecar beside the attachment, written only if missing (`next-features.md`, Decisions 3). This ADR settles the details.

## Decision

**The text of an attachment is stored once, in a sidecar `attachments/<h0h1>/<sha256-hex>.<ext>.txt` beside it. Every device indexes the text from there, without the attachment. A note is found by the text of the attachments it links to.**

1. **The file.** `<sha256-hex>.<ext>.txt` next to the attachment and its `.yaml` sidecar, e.g. `attachments/d7/d772….pdf.txt`. It holds the text and nothing else: UTF-8 without a byte order mark, NFC, lines ending in LF, pages separated by a form feed (U+000C). For a PDF, the text of each page is what PDFKit gives for it.
2. **Written once.** A text file is written only if there is none, atomically and coordinated (format.md §10), and never changed afterwards. An attachment that has no text gets no text file: a writer never writes an empty one (or one of only whitespace and form feeds), so a later way, such as OCR, can still write it. If two devices each write one before they see the other's, either copy is kept: both are the text of the same file.
3. **Where the text comes from.** Now: a PDF's text layer, through PDFKit, on the Mac and the iPhone. Later: OCR for PDFs and pictures without text, and the text an import's source extracted (Yojimbo's, F-22). The file does not say where its text came from.
4. **When the app writes it.**
   - Right after a PDF is added to a note (dropped, pasted or imported), in the background.
   - After the index sync, for each PDF a note links to that has no text file: in the background, one file at a time, and only if the file is on this device. A PDF is never downloaded for its text (ADR-0050). The index remembers, per device, which files it has read, so a PDF without text, or one that is locked, is read once per device.
5. **Search.** A note, in the trash too (F-15), is found by the text of the attachments it links to, whether it shows them (format.md §5.5) or links to them, as if that text were part of the note. A hit only in an attachment's text ranks below one in the note's own text. Its snippet comes from the attachment's text and is labelled with the link's text, such as "Rechnung Huber.pdf". The index keeps the attachments' text in a column of its own. When a text file appears, written here or arriving from another device, the notes that link to its attachment are indexed again.
6. **Archives and exports.** An archive (format.md §13) carries text files as it carries the `.yaml` sidecars: with their attachment, and on import copied only if the vault has none. The HTML, zip and PDF exports leave them out.
7. **Deleting.** Whoever deletes an attachment (§6) deletes its sidecars with it.
8. **The format stays 1.** Readers that do not know the text file ignore it (format.md §1). format.md 0.23 adds the rules to §6. The fixtures in `tests/fixtures/format/6-document-text/` show a vault with an invoice's text file, a drawing without one, and what a search over it finds.

## Options considered

| Option | Pros | Cons |
| --- | --- | --- |
| Text file beside the attachment (chosen) | Every device searches every document without downloading it; each file is read once for the whole vault; OCR and imports write to the same place; any editor or `grep` reads it; the format stays 1 | The vault grows by the text (Yojimbo's: 8 MB for 1,012 items); Spotlight on the Mac lists the text files beside their PDFs |
| Text only in each device's index | Nothing new in the vault | The iPhone could not search documents it has not downloaded; every device reads every PDF again |
| Text in the note (below the PDF, or in the front matter) | One file per document | Changes the user's text; long notes; the text shows in the editor, in the history and in diffs; conflicts when two devices add it |
| One file of text for the whole vault (`.notesapp/…`) | One place | Two devices writing it at once conflict in iCloud; it grows without end and has to be rewritten whole |
| Another extension, such as `.pdf.text`, or a hidden name | Spotlight would not list the text a second time | Editors and other tools would not open it as text; iCloud and backups may treat hidden files differently. The owner chose `.txt` (2026-12-04) |

## Consequences

- Positive:
  - Search on the iPhone finds the text of every document in the vault, downloaded or not.
  - A PDF is read once for the whole vault, by the first device that has it, not by every device.
  - The Yojimbo import brings its 907 texts along, so search works at once.
  - OCR later writes to the same place, with no change to the format.
- Negative:
  - The vault grows by the text, a few percent of the PDFs' size.
  - Spotlight on the Mac finds a word both in a PDF and in its text file.
  - A PDF whose text layer is poor (bad OCR by a scanner) keeps that text, since the file is never replaced. Replacing it, such as by OCR on request, would need a rule of its own.
  - Schnipsle 0.9.3 and earlier, importing an archive with text files, leave them out and name each in the report as an attachment that does not match its name (§13.3 rule 7). Nothing else is lost: the PDFs are read again on a device that has them.
- Follow-up work:
  - Core: reading and writing text files (`Vault::attachment_text`, `Vault::write_attachment_text` with rules 1 and 2), the index schema with the attachments' text and the files read, the index sync that reads it and indexes the notes again, and search with the new ranking and snippets.
  - `schnipsle-apple`: a PDF's text through PDFKit, page by page; a test against this ADR's fixture.
  - `src-tauri`: the background reading after an add and after the index sync; the watcher for text files.
  - Archive export and import with the text files.
  - The manual's chapter on search, the changelog and the roadmap.
