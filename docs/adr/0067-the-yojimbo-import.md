# ADR-0067: The Yojimbo import

- Status: Accepted
- Date: 2026-12-21
- Deciders: Willi Kraml
- Related: F-22, F-21, ADR-0012, ADR-0019, ADR-0022, ADR-0043, ADR-0062, ADR-0063, ADR-0064, [format.md §6](../format.md#6-attachments), [§12](../format.md#12-imports), `docs/design/next-features.md` §6

## Context

The owner keeps scanned papers, web archives and bookmarks in Yojimbo 4.7 and wants to retire it once Schnipsle can hold them (M8). Documents are shown in notes (ADR-0062), their text is searched (ADR-0063), and quick capture took over Yojimbo's ways in (ADR-0064). What is missing is the library itself. Yojimbo's own export loses the tags, so the import reads Yojimbo's store, on the Mac only, as the Apple Notes import reads Notes' data (ADR-0019).

On 2026-12-04 the owner decided how the items map (`docs/design/next-features.md` §6 and its decisions). A second look at the owner's library on 2026-12-21 (structure and counts only, no contents) added these facts:

- The store is `~/Yojimbo/Database.bbyojimbostorage/Contents/Database/Database.sqlite`, with its WAL. It is a Core Data SQLite store whose metadata names the model `YojimboData-v7` (`NSStoreModelVersionIdentifiers`, `OGDatabaseVersion` 7). Yojimbo may be running while the import reads.
- There are 1,289 items: 977 PDF archives, 221 bookmarks, 72 web archives, 10 notes, 7 images and 2 serial numbers. 26 of them are in Yojimbo's trash, none is encrypted, 4 are flagged, and none has a label (Yojimbo's 7 default labels exist but are unused). 19 names are used by more than one item.
- An item's file is a row of `ZBLOB`. Its first byte is `01` when the bytes follow in the row, or `02` when a 36-character file name in `.Database_SUPPORT/_EXTERNAL_DATA/` follows. There are 920 external files.
  - PDFs are plain PDF files; 7 start with a UTF-8 byte order mark before `%PDF`.
  - Web archives are Safari `.webarchive` files. 10 are empty: 8 in the trash and 2 not.
  - Notes are keyed archives of an `NSAttributedString`, with fonts, paragraph styles, lists and links, but no attachments.
  - Images are JPEG or GIF.
- There are 169 tags and 1,862 assignments on 1,147 items. 13 tags have spaces, 6 are made only of digits (years), one is `ver#` and one is `#`.
- Yojimbo's extracted text (`ZBLOBSTRINGREP`) exists for 1,033 files. It has no page breaks, so it is one block per file, while format.md §6 keeps a PDF's text page by page.
- Dates count seconds since 2001-01-01. They run from 2006 to 2026.

## Decision

**A new import source, `yojimbo`, reads a copy of Yojimbo's store through the shared pipeline (dry run, import log, re-import, undo). Each item becomes one note in `notes/Yojimbo/`, and its file becomes an attachment shown in the note. Serial numbers, encrypted items and Yojimbo's trash are skipped and reported.**

1. **Reading.** The import reads the library the user picks (`~/Yojimbo` is suggested):
   - It copies `Database.sqlite` with its `-wal` and `-shm` files to a temporary folder and opens the copy read-only with `rusqlite`. The library is never written, and a running Yojimbo is not disturbed.
   - It checks the copy with `PRAGMA quick_check` and copies once more if that fails. If the second copy also fails, it asks the user to quit Yojimbo.
   - Files in `_EXTERNAL_DATA` are read in place. A missing one is reported, and its item is imported without the file.
2. **Only a known model.** The import goes ahead only if the store's metadata names `YojimboData-v7` and the store has the tables and columns it reads. Otherwise it refuses before the dry run and names the version it found. A later Yojimbo model needs a change here, not a guess.
3. **Placement and identity.** Each item becomes a note in `notes/Yojimbo/`, as format.md §12.1 rule 2 places imports; Yojimbo has no folders. Names follow format.md §3, so the 19 shared names get `-2`, `-3`, ….
   - `source` is `yojimbo`, and `source_id` is the item's `ZUUID`.
   - `created` comes from `ZDATECREATED` and `modified` from `ZDATEMODIFIED`.
   - Re-import and undo follow format.md §12.3 and §12.4 unchanged.
4. **The body of a note** is in the order a captured note uses (ADR-0064 rule 1). Each part comes only if the item has it:
   - `# Name`, the item's name;
   - the URL (a bookmark's `ZURLSTRING`, a web archive's `ZSOURCEURLSTRING`) as `<https://…>` on a line of its own;
   - the item's text: Yojimbo's comments, and for a note its text (rule 6);
   - the file, linked as when it is added to a note: a PDF or a picture with `![name](…)`, a web archive as in rule 7;
   - the final tag line (rule 8).
5. **Kinds of items.**

   | Yojimbo | Note |
   | --- | --- |
   | PDF archive | A document note: the PDF as an attachment, byte for byte (also with a byte order mark), shown in the note (ADR-0062) |
   | Image | A document note with the picture, shown in the note |
   | Note | A note with its text (rule 6) |
   | Web archive | A note with the source URL, the `.webarchive` kept, and a PDF made from it (rule 7) |
   | Bookmark | A note with the URL and the comments |
   | Serial number, password | Skipped and reported: licence keys and passwords do not belong in plain files synced to iCloud |
   | Encrypted item | Skipped and reported |
   | In Yojimbo's trash | Skipped and reported |

   The dialog has a switch for each of the five kinds that are imported, all on by default, so bookmarks, for example, can be left out. An item whose file is empty (2 web archives) is imported without it and reported.
6. **Notes' text.** `schnipsle-apple` reads the archived `NSAttributedString` with `NSKeyedUnarchiver` and writes it as HTML through `NSAttributedString`'s own HTML writer. The HTML importer's conversion (`htmd`) then turns that into Markdown, so links, lists and emphasis are kept. Fonts, colours and tab stops are not kept. If the HTML cannot be made, the plain string is used and the report says so.
7. **Web archives.** The `.webarchive` is stored as an attachment, unchanged, and linked as `[name.webarchive](…)`. A PDF is made from it through the print path of the PDF export (ADR-0022) and shown in the note with `![name](….pdf)`, so the iPhone, which cannot open a web archive, shows and searches it too.
   - The web view loads the archive's data (`application/x-webarchive`) with every network load blocked, so the import never fetches from the web (N-02). Anything the archive does not contain stays missing.
   - If no PDF can be made, the note keeps the web archive alone, and the report says so.
   - This step needs a short spike before it is built: does WebKit's print path draw a loaded web archive, page by page, with network loads blocked?
8. **Tags.** The final tag line holds the tags the user adds to the import (format.md §12.1 rule 5, ADR-0043), then the item's Yojimbo tags, then `#flagged` for a flagged item.
   - Yojimbo tags are source tags, normalized like a folder level (§12.1 rule 4): `Ham Radio` becomes `#Ham-Radio`, `ver#` becomes `#ver`, and `#` gives no tag.
   - A tag made only of digits gets a prefix from the dialog, `year` by default, so `2019` becomes `#year/2019`. The prefix must make a tag by §5.3, or the dialog refuses it, as it refuses added tags. An empty prefix leaves such tags out.
   - Each tag Yojimbo has but that gives no tag is reported once, with the number of items it is on.
9. **Text of documents.** The text file beside an attachment (format.md §6) is written by the import, before the note, only if there is none:
   - For a PDF, including one made from a web archive, the text comes from PDFKit page by page (`schnipsle_apple::pdf_text`), so search snippets name the right page (ADR-0063).
   - Only where PDFKit finds no text is Yojimbo's extracted text used, as one page. In the owner's library this covers scans that Yojimbo had text for.
   - This amends the decision of 2026-12-04, which took Yojimbo's text for every document. Yojimbo's text has no page breaks, so every hit would be reported on page 1.
10. **Not imported:** Yojimbo's labels (none is used; a label in use is reported), its tag collections (3; their rules are archived `NSPredicate`s, simpler to set up again as smart folders by hand), its view and open counts, and the encryption key. The report names each of these that the library has.
11. **Format.** format.md §12.1 rule 1 gets the row `yojimbo` | `Yojimbo` | the item's `ZUUID`, and a rule that a document note's body follows rule 4. The fixtures get a small Yojimbo store with one item of each kind, made by a script from an empty `YojimboData-v7` schema, with no data from the owner's library.

## Options considered

| Option | Pros | Cons |
| --- | --- | --- |
| Read a copy of the store (chosen) | Tags, comments, dates and flags are kept; a running Yojimbo is not disturbed; the WAL's recent changes are seen | Yojimbo's private schema, so only a known model version is read |
| Yojimbo's export, then the Markdown or HTML import | No private schema | The export loses tags, which are how the library is organized |
| AppleScript through Yojimbo | Yojimbo's own view of the data | Slow for 1,300 items, needs Yojimbo running and Automation access, and files still come from the store |
| Yojimbo's text for every document (2026-12-04) | No PDFKit pass at import | One page per document, so search snippets name the wrong page |
| One note per web archive without a PDF | Simpler; no spike | The iPhone can neither show nor search a web archive |

## Consequences

- Positive: The library comes in with its tags, comments, dates and flags; documents are shown and searched on the Mac and the iPhone at once; a second import updates only what changed in Yojimbo and is still unchanged here; undo works as for every import.
- Negative: The import knows one Yojimbo model only. Making a PDF from 72 web archives makes the import slower, and some pages may lack what the archive did not keep. Fonts and colours of Yojimbo's notes are lost.
- Follow-up work:
  - the spike on web archives (rule 7);
  - format.md §12.1 and the fixtures (rule 11);
  - `schnipsle-import`'s Yojimbo adapter, the archived string in `schnipsle-apple`, and File › Import… with the kinds and the prefix;
  - the manual's import chapter;
  - a run with the owner's library: dry run, import, re-import, undo.
