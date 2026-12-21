# Import fixtures

Sample exports for the importers (format.md §12, ADR-0012, ADR-0019). All text, names, IDs and attachments are invented. Only the structure follows real exports: Apple Notes on macOS 27.0.1 in German, 137 notes in 3 folders, plus `apple-notes-metadata.json` for 679 notes; Simplenote, 463 notes plus 166 in its trash. The HTML pages and Markdown notes are made up, with the kinds of files browsers and other editors save. The expected notes for each sample come with the adapters.

## `pipeline/`

Golden files for the pipeline itself (`crates/import/tests/pipeline.rs`). Each case gives a batch as JSON, the form an adapter hands over. `expected/` holds:

- `plan.json`: the report after the import;
- `notes/`: the notes written;
- `attachments.txt`: the attachments stored;
- `import-log.yaml`: the log, with snapshot names, which carry the real time, replaced by `<snapshot>`.

The test clock is 2026-10-29T10:00:00Z, and ids count up. Run the tests with `SCHNIPSLE_BLESS=1` to rewrite `expected/` after a deliberate change, then review the diff.

- `basic/`: placement, collisions, folder and source tags, NFC and line endings, one attachment shared by two notes, unreadable attachments, dates missing or not understood, a duplicate `source_id`, front matter of another tool, an empty note.
- `reimport/`: a second import after one note was edited here and another deleted. One note is updated, one added, and four are skipped (changed here, not newer, no modification time, missing).

## `apple-notes/export/`

What Notes writes with Ablage › Exportieren als › Markdown for notes selected in one folder, saved into a Finder folder per Notes folder, plus `apple-notes-metadata.json` from `scripts/apple-notes-metadata.js`.

The export as Notes writes it:

- Every line ends with two spaces, except table rows and the empty line before a table. A file ends right after its last line. An empty note is just `"  \n"`.
- There is no front matter, no ID and no date. The file times are the time of the export.
- The title is the first line. It can be `# Title`, `## Title`, plain text, `**bold**` or a link.
- Notes' own tags are already in the text (`#recipe #baking`).
- Attachments are in `Attachments/<UUID>.<ext>` next to the notes and are linked as images, PDFs too. The alt text is the file name, `PDF`, or text Notes recognized in the picture.
- Other quirks:
  - stray U+2028 at the end of some lines;
  - `++underlined++`;
  - checklists as `- [ ]` (the real export had no ticked items);
  - tables;
  - numbered and `*` lists;
  - `>` quotes.
- The file name is the note's name without `:`, `"` and `/`. Notes itself shortens long names with U+00A0 and `…`, so the metadata `name` ends that way too.

The cases:

| File | Metadata | What it tests |
| --- | --- | --- |
| `Radio/Antenna tuner.md` | p101, nested folder `Amateurfunk & Radio` › `QRP Kits` | Table, U+2028, PNG attachment, `++…++`. Placement follows the Notes folder, not `Radio`; folder tag `#Amateurfunk-Radio/QRP-Kits` |
| `Radio/Field day checklist.md` | p102 | Checklist |
| `Radio/Keyer firmware … bench ….md` | p103, name shortened with `…` | `:` and `"` missing from the file name; `#define`/`#include` in plain text become tags (listed in the report) |
| `Songs/Morning song.md` | p201; p202 has the same name in `Recently Deleted` | Plain-text title; chords `C#m` are not tags; the snippet picks p201 |
| `Mixed/Pizza dough.md` | p301 and p302: same name, same folder | The export holds only one of them. The snippet picks p301, and the report lists p302 as not exported |
| `Mixed/Bread rolls.md` | p303, folder `Notes`, smart folder `✱ Recipes` | `##` title, PDF and HEIC attachments, OCR alt text; smart folders give no tag |
| `Mixed/Club history the first ten years.md` | p401 `Club history: the first ten years` | Bold first line, `:` dropped in the file name |
| `Mixed/Trip planning 2026-03-14 0930.md` | p402 | Link as first line; `:` dropped in the file name |
| `Mixed/Empty note.md` | p403, empty snippet | Empty note |
| `Mixed/Old shopping list.md` | none | No match: keeps the export time and its export folder; `source_id` `export:Mixed/Old shopping list.md` |
| (not exported) | p404, p405 locked | Notes that were not exported or are locked are not imported; locked notes are listed in the report |

`Mixed/` stands for an export made from the smart folder `✱ Recipes`, which mixes notes from several Notes folders.

`apple-notes/expected/` is what the adapter and the pipeline make of it (`crates/import/tests/apple_notes.rs`), in the layout of `pipeline/` above. The test copies the export to a folder `Schnipsle-Import` and gives its files the time 2026-10-28T22:15:00Z, the time of the export, which only the unmatched file keeps. What the adapter does to the text:

- two spaces at a line end are kept only where they break a line inside a paragraph, so the note renders as before without the noise;
- U+2028 at a line end is dropped, inside a line it becomes a line break;
- attachments that are not pictures (the PDF) are linked, not shown as images;
- blank lines at the end are dropped;
- the rest stays as Notes wrote it, `++underlined++` too.

## `simplenote/`

`simplenote-export.zip` is laid out like the zip Simplenote writes:

- `source/notes.json` holds the data;
- each active note is also a `.txt` file at the top level, and each trashed note one in `trash/`;
- some file names are CP437 without the UTF-8 flag (`Grüße an alle.txt`, which is not in `notes.json`).

The adapter reads only `source/notes.json`, also given unpacked as `notes.json`.

`simplenote/expected/` is what the adapter and the pipeline make of the zip (`crates/import/tests/simplenote.rs`), in the layout of `pipeline/` above, plus `trash/`: the trashed note and its record, with the time of deletion replaced by `<deleted>`. Line endings become LF and the text NFC; otherwise it stays as Simplenote has it, a missing final line break too. The empty note is named `note`, the pipeline's name for a note without a title.

| Note (first line) | What it tests |
| --- | --- |
| `Lake trip` | `pinned: true`, CRLF |
| `Club song` | `markdown: true` with emphasis |
| `Repeater list` | `tags: ["radio", "Ö-Club"]`. `#radio` is already in the text, so only `#Ö-Club` goes on the final line |
| `Pizza dough` | `tags: [""]` (an empty tag, as in the real export, gives no tag); same title as an Apple note |
| `Keyer sketch` | `#define`, `#include` in plain text |
| `Café list` | NFD text (e + U+0301), written NFC; `publicURL` |
| (empty) | Empty `content` |
| `No line break at the end` | No final line break |
| trashed `Old idea` | `trashedNotes` go to the trash (§8) |

## `html/`

`pages/` is a folder chosen for an HTML import (`crates/import/tests/html.rs`). The test copies it to a folder `Saved pages` and gives its files the time 2026-10-28T22:15:00Z, which becomes the notes' dates.

| File | What it tests |
| --- | --- |
| `Pizza dough.html` | Leading `<h1>` wins over `<title>`; `<style>` and `<script>` left out; checkboxes, `<s>`, a `data:` PNG, `<br>`, `<hr>`; a link to another page and one to the web stay as written |
| `Recipes/Bread rolls.htm` | No heading, so the `<title>` (spread over two lines) becomes `# Bread rolls (Semmeln)`; a picture in `Bread rolls_files/` and a PDF in `Manuals/` (link with a space) become attachments; nested list; folder tag `#Recipes` |
| `Recipes/Bread rolls_files/frame.html` | A page in a browser's picture folder is not imported |
| `Radio/QRP Kits/Antenna tuner (old).html` | Windows-1252 without a declared encoding (`€`, `„Grüße“`); table; `#include` in a code block is no tag; a missing local picture is reported, a picture on the web stays a link; folder tag `#Radio/QRP-Kits` |
| `Notes/Shopping.html` | No title, no heading: the first line names the note |
| `Notes/Empty page.html` | Empty: named after the file |
| `Notes/Japanese.html` | Declares Shift_JIS: reported and not imported |
| `Notes/.hidden.html`, `Notes/readme.txt` | Hidden files and files that are not HTML are left out |

`html/expected/` is what the adapter and the pipeline make of it, in the layout of `pipeline/` above.

## `markdown/`

`notes/` is a folder chosen for a Markdown import (`crates/import/tests/markdown.rs`). The test copies it to a folder `Old notes` and gives its files the time 2026-10-28T22:15:00Z, which becomes the notes' dates.

| File | What it tests |
| --- | --- |
| `Welcome.md` | A picture in `images/` and a PDF in `docs/` (link with a space) become attachments; a link to another note and one to the web stay as written; a missing picture is reported |
| `Projects/Tuner.md` | Front matter of another tool kept (`title` names the note and becomes its heading, `created` is kept, `tags`, `aliases`, `pinned`); the same picture again, stored once; `#include` in a code block is no tag; folder tag `#Projects` |
| `Projects/Copied note.md` | Front matter with an `id`, `source` and `source_id` from elsewhere: all three are replaced, and the report says so for the id |
| `Songs/Abendlied.cho` | ChordPro with CRLF: `{title}` becomes the heading; a ```` ``` ```` in a comment makes the fence four backticks long |
| `Songs/campfire-round.chordpro` | ChordPro without a title: named after the file |
| `Old/Grüße.md` | Windows-1252: read as such and reported |
| `.obsidian/workspace.md`, `readme.txt` | Hidden folders and files that are not Markdown are left out |

`markdown/expected/` is what the adapter and the pipeline make of it, in the layout of `pipeline/` above.

## `yojimbo/`

A made-up Yojimbo 4.7 library for the Yojimbo import (ADR-0067, `crates/import/tests/yojimbo.rs`). Nothing in it comes from a real library except the shape of the tables.

- `schema.sql`: Yojimbo's tables (data model `YojimboData-v7`) as its store creates them, without their indexes, read from a real store on 2026-12-21 without its rows.
- `library.sql`: the rows. The store's metadata names the model; the files are in `ZBLOB` (`01` and the bytes, or `02` and a file name in `_EXTERNAL_DATA`), with Yojimbo's text of them in `ZBLOBSTRINGREP`. The dates count seconds from 2001-01-01.
- `library/_EXTERNAL_DATA/`: the two files too large for the row: a PDF and a web archive.
- `web-archive.pdf`: what the test's helper returns as the PDF of the web archive. The note archive in the library is a placeholder that the test's helper ignores; it returns fixed HTML instead. Reading a real archive is tested in `schnipsle-apple`.

The items: a PDF stored beside the store (flagged, two tags, comments over two lines), a PDF in the row (a year tag), a GIF (the tag `ver#`), a note (the tag `#`, which gives no tag), a web archive with its source URL, an empty web archive, a bookmark (flagged), a serial number, a PDF in Yojimbo's trash, an encrypted PDF, a PDF whose file is missing, and a second PDF with a name already used. One item has a label, and there is one tag collection.

The test makes the store in a temporary folder from the two SQL files and copies `library/` beside it. `expected/` is as for the other adapters, with `texts/` for the text files written beside attachments: here the test has no reader of PDFs, so each is Yojimbo's text.
