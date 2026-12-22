# Vault File Format Specification

- Format version: **1** (draft)
- Spec revision: 0.25, 2026-12-21 (§12.1 the source `yojimbo`, rule 5 source tags as levels, rule 8 Yojimbo's items; 0.24: §7 `capture_tag` in `settings.yaml` names the tag captured notes get; 0.23: §6 the text of an attachment in a sidecar `<file>.txt`, §13 archives carry it; 0.22: §5.5 an image whose destination is a PDF shows the PDF in the note; 0.21: §12.4 rule 5 entries of one run with the same `id` are told apart by their paths; 0.20: §13.3 rule 11 an archive's entries outside `notes/`, `attachments/` and `.notesapp/`, and a `__MACOSX/` folder beside its folder, are skipped and named, not refused; 0.19: §13 archives, with `archive.yaml` in §1 and the source `schnipsle-archive` in §12.2; 0.18: §4 `id` and `created` written back when a change made elsewhere removes them; 0.17: §12.1 rule 5 tags added to every note of an import, §12.2 `tags` in the import log; 0.16: §7 how `settings.yaml` is written; 0.15: §5.7 rule 6 names the vault default `chord_notation`; 0.14: §5.2 a first heading of any level gives the title; 0.13: §12.4 rule 4 notes an undo cannot change; 0.12: §12.1 rule 7 the source's title as a heading; 0.11: §12.1 rule 6 notes from the source's trash; 0.10: §12 imported notes, import log, re-import and undo; 0.9: §9 reading and writing smart folders; 0.8: §7 retention settings; 0.7: §5.5 relative links are kept working when a note moves; 0.6: §8 `original_path` is relative to the vault root; 0.5: §8 trash names for notes without `id` and for collisions; 0.4: §5.3 refined by the first implementation, §5.6 music notation, §5.7 lyrics with chords)
- Status: Draft — becomes normative when M1 ships
- Related: ADR-0004, ADR-0008, ADR-0009, ADR-0011, ADR-0013, ADR-0014, ADR-0012, ADR-0016, ADR-0017, ADR-0018, ADR-0019, ADR-0020, ADR-0026, ADR-0030, ADR-0039, ADR-0044, ADR-0061, ADR-0062, ADR-0063

The key words MUST, MUST NOT, SHOULD, SHOULD NOT and MAY are used as described in RFC 2119.

This document defines how a vault is stored on disk. Any tool that follows it can read and write notes interchangeably with the app.

## 1. Vault

A vault is a directory containing a `.notesapp/vault.yaml` file. Its layout:

```text
<vault>/
  notes/                         note files (§3), MAY contain subdirectories
  attachments/                   content-addressed attachments (§6)
  .notesapp/
    vault.yaml                   vault identity and format version (§2)
    settings.yaml                user settings shared across devices
    smart-folders.yaml           saved searches (§9)
    history/<note-id>/           version snapshots (§7)
    trash/                       deleted notes (§8)
    import-log/                  one file per import run (§12)
    archive.yaml                 only in an archive (§13)
```

- Implementations MUST ignore unknown files and directories, and MUST NOT delete them.
- Per-device data (search index, thumbnails, UI state) MUST NOT be stored in the vault (ADR-0009).
- Files and directories whose names start with `.` inside `notes/` MUST be ignored, except `.notesapp/` at the vault root.

## 2. `vault.yaml`

```yaml
format: 1                     # integer, REQUIRED
id: 01JA7Q5Y0Z8H3K2M6N4P9R1S2T  # ULID, REQUIRED, never changes
name: My Notes                # display name, OPTIONAL
created: 2026-10-13T21:10:00+02:00
```

- A reader that finds `format` greater than it supports MUST open the vault read-only and tell the user.
- A format change that older readers cannot handle MUST increase `format` and MUST come with a migration and an ADR.

## 3. Note files

- Extension `.md`, encoding UTF-8 without BOM, line endings LF. Readers MUST accept CRLF and BOM and SHOULD preserve them when rewriting unchanged lines.
- Text SHOULD be Unicode NFC-normalized. Writers MUST NOT change the normalization of text the user did not edit.
- The file name is cosmetic. Writers SHOULD derive it from the title (lowercased, spaces to `-`, unsafe characters removed, max 80 characters) and MUST resolve collisions by appending `-2`, `-3`, … . Readers MUST identify notes by `id` (§4), never by file name or path.
- A note file consists of an OPTIONAL front-matter block (§4) followed by the body (§5).
- A `.md` file without front matter is a valid note. The app adds front matter the first time it writes the note, never just by reading it.

## 4. Front matter

YAML 1.2, between a first line `---` and the next line `---`.

| Key | Type | Required | Meaning |
| --- | --- | --- | --- |
| `id` | ULID string | yes (once written by the app) | Permanent identity |
| `created` | RFC 3339 timestamp with offset | yes | Creation time |
| `modified` | RFC 3339 timestamp with offset | yes | Last content change |
| `pinned` | boolean | no | Pinned in lists |
| `source` | string | no | Import origin: `apple-notes`, `simplenote`, `html`, `markdown`, … (§12.1) |
| `source_id` | string | no | Identifier in the source system, for re-import and duplicate detection (§12.1) |

- Unknown keys MUST be preserved unchanged (other tools may add their own).
- `tags` MUST NOT be interpreted by format version 1 (tags are inline only, ADR-0008); if present it is preserved as an unknown key.
- If a change made elsewhere removes the `id` of a note (another editor drops the front matter), the app SHOULD write back the `id` and `created` the note had, changing only the front matter, unless another note or a note in the trash carries that `id` now. Otherwise the note gets a new `id` at its next write, and its history (§7) is no longer reachable from it.
- If two files carry the same `id`, the reader MUST treat this as a conflict (e.g. a copied file), keep both, and assign a new `id` to the file with the later `created`, after asking or logging.

## 5. Body

### 5.1 Dialect

CommonMark 0.31.2 plus these GitHub Flavored Markdown extensions: tables, task list items, strikethrough, extended autolinks. Additionally recognized:

- Footnotes (`[^1]`).
- Wiki links `[[Title]]` or `[[Title|label]]` (§5.4).
- Math `$…$` and `$$…$$`, rendered only, stored as is.
- Fenced code with language `mermaid`, rendered as a diagram.
- Fenced code with language `abc`, rendered as music notation (§5.6).
- Fenced code with language `chordpro`, rendered as lyrics with chords (§5.7).

Raw HTML is stored as is but rendered through a sanitizer.

### 5.2 Title

The title is the text of an ATX heading of any level (`# Title`, `## Title`) if it is the first non-empty block; otherwise the first line of the body, trimmed to 120 characters; otherwise the file name without extension.

### 5.3 Tags

A tag is recognized by this rule, applied to the NFC-normalized visible text of the note (expressed as a regular expression in Unicode mode; `\p{L}` = letter, `\p{N}` = digit):

```text
(?<![\p{L}\p{N}_&/#])#([\p{L}\p{N}_-]+(?:/[\p{L}\p{N}_-]+)*)
```

with these additional conditions:

1. The captured name MUST contain at least one letter (`#123` is not a tag).
2. A name of exactly 3 or 6 hexadecimal digits that contains at least one digit is a colour code, not a tag (`#00f`, `#a0b1c2`). Names made of letters only stay tags, so words like `#add`, `#cafe` or `#decade` work; the price is that `#fff` is a tag.
3. Tags are not recognized inside code spans, fenced or indented code blocks (including `abc` and `chordpro` blocks), HTML blocks, HTML tags and their attributes, link destinations (so `page#section` is not a tag), image descriptions, math, or the front matter. Text between inline HTML tags (`<span>#x</span>`) is visible text and can carry tags; so can link text and headings.
4. A line starting with `#` followed by a space or end of line is a heading, not a tag.
5. A trailing `/` or `-` is not part of the tag (`#radio/` → `radio`).
6. An escaped hash `\#` is never the start of a tag; this is how a literal `#word` is written.

Normalization for grouping: NFC, then Unicode lowercase mapping. The display form is the most frequent original spelling in the vault.

Hierarchy: `/` separates levels. A note tagged `#a/b/c` also matches queries for `#a/b` and `#a`.

Examples (each row is a unit test in `crates/core/src/tags.rs`):

| Text | Tags |
| --- | --- |
| `Antenna test #radio #projects/tuner` | `radio`, `projects/tuner` |
| `# Heading` | none |
| `Colour #00ff00 and issue #123` | none |
| `Grüße an #Österreich` | `österreich` (display `Österreich`) |
| `` `#notatag` `` | none |
| `https://example.com/page#anchor` | none |
| `C# and F#` | none (`#` not followed by a tag character) |
| `#cw_training, #m32.` | `cw_training`, `m32` |
| `Ideas to #add for the #decade` | `add`, `decade` |
| `Not a tag: \#literal` | none |

### 5.4 Links between notes

- `[[Title]]` links by title; `[[Title|label]]` shows `label`.
- On save, the app MAY rewrite an ambiguous or renamed link to `[[Title|label]]` only if the user confirms; it MUST NOT rewrite links silently.
- The app additionally records `title → id` in the index, so renamed notes can be offered as link targets. Format version 1 does not store ids in links.

### 5.5 Images and attachments in the body

Attachments are referenced with ordinary Markdown links or images using a path **relative to the note file**:

```markdown
![Schematic](../attachments/3f/3f9a0c…e1.png)
[Datasheet](../attachments/b2/b27d…90.pdf)
```

Readers MUST resolve these relative to the note's directory. The link text SHOULD hold the original file name or a description.

A writer that moves a note to another folder SHOULD rewrite the relative link destinations in it that resolved before the move, so they resolve to the same files afterwards, and MUST store the previous version as a snapshot (§7) first. URLs, absolute paths, note links (§5.4) and links that did not resolve MUST stay as written (ADR-0016).

**PDFs shown in the note.** An image whose destination is a relative path to a file whose name ends in `.pdf`, compared without regard to case after a `?query` or `#fragment` is removed and the path is percent-decoded, shows that PDF in the note (ADR-0062):

```markdown
![Rechnung März](../attachments/3f/3f9a0c….pdf)
```

Readers that can draw PDFs SHOULD show its pages in place of the image; the app shows the first page with the page count, and all pages on request. Readers that cannot MAY show it as a link to the file. A link to a PDF (`[…](….pdf)`), a PDF at a URL or an absolute path, and Obsidian's `![[….pdf]]` stay as they are. A PDF that is not there, or not yet downloaded, is shown as such, never as an error in the note. The file is an ordinary attachment (§6); the note's text is not changed by showing it.

### 5.6 Music notation

Music is written in **ABC notation**, standard 2.1 ([abcnotation.com/wiki/abc:standard:v2.1](https://abcnotation.com/wiki/abc:standard:v2.1)), inside a fenced code block whose info string is `abc`:

````markdown
```abc
X:1
T:Kanon
C:Johann Pachelbel
M:4/4
L:1/4
Q:1/4=60
K:D
V:S name="Sopran"
f2 e2 | d2 c2 | B2 A2 | B2 c2 |
w:Lob und Dank sei dir, o Herr
V:A name="Alt"
d2 c2 | B2 A2 | G2 F2 | G2 A2 |
```
````

Rules:

1. One block holds one or more tunes; each tune starts with an `X:` line. If the first non-empty line of the block is not `X:`, readers MUST behave as if `X:1` preceded it, so short fragments like `K:G` + one line of notes are valid.
2. The block content is stored exactly as written. Writers MUST NOT reformat, transpose or normalize ABC on save.
3. Supported for rendering in format version 1: header fields `X T C M L Q K V P W w` and `%%` directives understood by the renderer; multiple voices (`V:`), lyrics under notes (`w:`) and after the tune (`W:`), chord symbols in quotes (`"Am"`), repeats, ties, slurs, tuplets, grace notes and decorations. Unsupported constructs MUST be shown, not dropped: the renderer shows a warning and the block falls back to its source text.
4. Sharps on notes are written `^F` in ABC, but `#` still appears in key fields (`K:F#`) and chord symbols (`"F#m"`). Because tags are never recognized inside fenced code (§5.3, rule 3), music blocks never create tags.
5. **Indexing:** the text of `T:` (titles), `C:` (composer), `w:` and `W:` (lyrics) lines MUST be added to the full-text index, so a note is found by the title or lyrics of a song it contains. Note content is not indexed.
6. **Info-string options** (OPTIONAL, space-separated after `abc`): `transpose=<semitones>` (display and playback only, file unchanged) and `nosource` (hide the source in read-only views). Unknown options MUST be ignored.
7. Larger scores (MusicXML `.musicxml`/`.mxl`, MIDI `.mid`, LilyPond `.ly`, PDF) are stored as attachments (§6) and linked; format version 1 does not render them inline.

### 5.7 Lyrics with chords

Songs with chord symbols over the lyrics are written in **ChordPro** ([chordpro.org](https://www.chordpro.org/chordpro/chordpro-directives/)) inside a fenced code block whose info string is `chordpro`:

````markdown
```chordpro
{title: Abendlied}
{artist: Trad.}
{key: G}
{capo: 2}

{start_of_verse}
Der [G]Mond ist aufge[D]gangen,
die [G]goldnen Sternlein [C]pran[D]gen
{end_of_verse}

{start_of_chorus}
[Em]Lalala [C]lala, [D7]lala [G]la
{end_of_chorus}

{comment: Repeat chorus twice}
```
````

Rules:

1. A chord is written in square brackets directly before the syllable it belongs to: `[Am]`, `[F#m7]`, `[C/E]`, `[Bb]`, `[H7]`. The renderer places it above that syllable. A bracket group with no following text is shown as a chord-only line.
2. Supported directives in format version 1 (long and short form): `title` (`t`), `subtitle` (`st`), `artist`, `composer`, `lyricist`, `key`, `capo`, `tempo`, `time`, `comment` (`c`), `comment_italic` (`ci`), `start_of_verse`/`end_of_verse` (`sov`/`eov`), `start_of_chorus`/`end_of_chorus` (`soc`/`eoc`), `chorus` (repeat the last chorus), `start_of_bridge`/`end_of_bridge` (`sob`/`eob`), `start_of_tab`/`end_of_tab` (`sot`/`eot`), `transpose`. Section directives MAY carry a label: `{start_of_verse: Strophe 2}`. Unknown directives MUST be kept in the file and shown as a dimmed line, never dropped.
3. Lines starting with `#` inside the block are ChordPro comments and are not rendered. As for all fenced code, they never create tags (§5.3, rule 3).
4. **Chord names:** root `A`–`G` (and `H` for the German B, see rule 6), optional `#` or `b`, optional quality and extensions, optional `/` bass note. Anything else in brackets is shown as written and not transposed.
5. **Transposition:** `{transpose: n}` in the block, an info-string option `transpose=<n>`, or the viewer's transpose control shift displayed chords by n semitones. The file is never rewritten unless the user explicitly chooses "Apply transposition", which then rewrites the chord brackets and keeps the old version in the history (§7). Sharps or flats in the result follow the target key.
6. **Note naming:** an info-string option `notation=german` displays and transposes with German names (`H` = B, `B` = B♭); default is `notation=english`. The setting can also be a vault default in `settings.yaml`: `chord_notation: german` (or `english`); any other value counts as English, and a block's `notation=` wins (ADR-0030).
7. **Info-string options** (OPTIONAL, space-separated after `chordpro`): `transpose=<semitones>`, `notation=english|german`, `nochords` (show lyrics only, e.g. for singers), `nosource`. Unknown options MUST be ignored.
8. **Indexing:** `title`, `subtitle`, `artist`, `composer`, `lyricist` and the lyric text without chord brackets MUST be added to the full-text index. Chord names are indexed separately so the query `has:chord` and the filter `chord:Am` work.
9. Whole files with the extension `.cho`, `.crd`, `.chopro` or `.chordpro` are imported as notes containing one `chordpro` block, with `title` used as the note title.

## 6. Attachments

- Stored at `attachments/<h0h1>/<sha256-hex>.<ext>`, where `<h0h1>` are the first two hex digits of the SHA-256 of the file content and `<ext>` is the lowercased original extension.
- Identical content is stored once.
- Original metadata MAY be stored in a sidecar `attachments/<h0h1>/<sha256-hex>.<ext>.yaml` (`name`, `mime`, `added`).
- The text of an attachment MAY be stored in a sidecar `attachments/<h0h1>/<sha256-hex>.<ext>.txt`, so that a device can search it without the attachment (ADR-0063):
  1. It holds the text and nothing else: UTF-8 without a byte order mark, NFC, lines ending in LF, pages separated by a form feed (U+000C). For a PDF, the text of each page is the page's text layer.
  2. It MUST be written only if there is none (§10), and MUST NOT be changed afterwards: the attachment does not change, so neither does its text. A writer MUST NOT write one without text (empty, or only whitespace and form feeds); an attachment without text gets none, so that a later way, such as OCR, can still write one. If two writers each wrote one before seeing the other's, either MAY be kept.
  3. The text MAY come from the attachment's own text (a PDF's text layer), from OCR, or from the program the attachment was imported from (§12.1).
  4. Readers SHOULD find a note by the text of the attachments it links to (§5.5), shown or not, ranked below its own text. A text file that is not valid UTF-8 MAY be ignored.
- An attachment MAY be deleted only if no note in `notes/`, no snapshot in `history/` and no note in `trash/` references it. Its sidecars are deleted with it.

## 7. Version history

- Snapshots are stored as `.notesapp/history/<note-id>/<timestamp>.md.zst`, where `<timestamp>` is UTC in the form `YYYYMMDDTHHMMSSZ` (with `-n` suffix on collision).
- Content is the complete note file (front matter and body) compressed with zstd.
- Snapshots are immutable; they are only removed by the retention policy or by the user.
- Retention policy: keep all snapshots for 7 days, then the last snapshot of each UTC day until 90 days, then the last of each ISO week. Both periods are configurable in `settings.yaml` as whole numbers of days (ADR-0017):

  ```yaml
  history_keep_all_days: 7
  history_keep_daily_days: 90
  ```

  A missing or invalid value means its default; a daily period shorter than the first is extended to it.

- Captured notes (ADR-0064) get a tag that marks them as not yet sorted. `settings.yaml` names it as `capture_tag`, a tag by §5.3 written without `#`, `inbox` by default: `capture_tag: Eingang`. An empty value (`capture_tag: ""`) means no such tag; a value that is not a tag means the default.

- Writing `settings.yaml` (ADR-0039): a writer changes only the line of each top-level key it sets, together with any lines indented under it, and keeps a `# comment` after the old value. All other lines MUST stay as they are: comments, keys it does not know and their order. A key the file lacks is added at the end; a key set back to its default MAY be removed. The file is written as §10 says. Settings of one device (a program's path, the update check) MUST NOT be written here (§1). Examples: `tests/fixtures/format/7-settings/`.

## 8. Trash

- Deleting a note moves its file unchanged to `.notesapp/trash/<note-id>.md` and writes `.notesapp/trash/<note-id>.yaml` with `deleted` (timestamp) and `original_path`, relative to the vault root (e.g. `notes/projects/tuner.md`).
- A note without a valid `id` is moved unchanged as well, under a newly generated ULID instead of `<note-id>`. If the name is already taken in the trash (e.g. two files with the same `id`), `-2`, `-3`, … is appended, as for note files (§3).
- Restore moves it back to `original_path` (or into `notes/` if that path is taken or does not lie inside `notes/`, resolving collisions as in §3) under the same `id`. Restoring never replaces an existing file.
- The trash is emptied only by explicit user action or a user-configured period. Default: never.

## 9. Smart folders

`.notesapp/smart-folders.yaml`:

```yaml
format: 1
folders:
  - id: 01JA7R0B2C3D4E5F6G7H8J9K0L
    name: Open radio tasks
    query: '#radio has:task -#done'
    parent: null              # id of a parent smart folder, or null
    sort: modified-desc       # modified-desc | modified-asc | created-desc | created-asc | title-asc
```

The query syntax is defined in the user manual: [Query language](manual/notes/schnipsle-manual/query-language.md).

1. `id` (a ULID for new folders), `name` and `query` are REQUIRED, non-empty strings. A missing `parent` means `null`; a missing `sort` means `modified-desc`.
2. The order of `folders` is the display order among folders with the same parent.
3. A `parent` that names no folder, or that leads back to the folder itself through other parents, MUST be shown as the top level. A `sort` value a reader does not know MUST be shown as `modified-desc`. Both values MUST be kept as written until the user changes them. `created-asc` was added on 2026-12-22 (ADR-0069); readers from before show it as `modified-desc` by this rule.
4. Entries without the required keys, entries that are not maps, and entries repeating an earlier `id` MUST NOT be shown, and MUST be kept unchanged in their place.
5. Unknown keys, at the top level and in entries, MUST be preserved. Comments and formatting MAY be lost when a writer rewrites the file.
6. A file with `format` greater than the reader supports MUST be shown but MUST NOT be changed. A file that is not YAML, or whose `folders` is not a list, MUST NOT be overwritten.
7. A writer changes the file by reading it, applying the user's change and writing the result under §10. If the file changed since it was read, the writer MUST apply the change again to the new content instead of replacing it (ADR-0018).

## 10. Writing rules

- Writes MUST be atomic: write to a temporary file in the same directory, flush, then rename over the target.
- On Apple platforms writes MUST use file coordination.
- Before overwriting, a writer MUST check that the file's content hash still equals the one it last read; otherwise it MUST treat the situation as a conflict (ADR-0006) and keep both versions.

## 11. Conformance tests

Fixtures in `tests/fixtures/format/` cover every MUST rule in this document, in particular all tag examples in §5.3 and the music rules in §5.6 (fragment without `X:`, multi-voice score, lyrics indexing, `#` inside an `abc` block) and §5.7 (chord placement, every directive, transposition in both note namings, unknown directives preserved; golden files in `tests/fixtures/format/5.6-index/`, `5.7-index/` and `5.7-render/`). The import log rules of §12.2–§12.4 are covered by `tests/fixtures/format/12-import-log/` (a finished run, a re-import, an undone run with a kept note, an interrupted run, a newer format, and in `one-id-twice/` a vault with a run that wrote two notes with one `id`, one deleted and one in the trash); sample exports for §12.1 are in `tests/fixtures/import/<source>/`. PDFs shown in a note (§5.5) are covered by `tests/fixtures/format/5.5-pdf/`, and the text of attachments (§6) by `tests/fixtures/format/6-document-text/` (a PDF with its text file, one without text and without one, and what a search finds). The archive rules of §13 are covered by `tests/fixtures/format/13-archive/` (manifests, an unpacked archive, and a vault before and after its import). A change to this spec without matching fixtures is incomplete.

## 12. Imports

How notes from other apps are written into the vault, and the log that makes an import repeatable and undoable (ADR-0012, ADR-0019).

### 12.1 Imported notes

1. An imported note is an ordinary note (§3–§5). Its front matter gets `id` (new), `created` and `modified` (from the source where it has them, otherwise the time of the import), `source` and `source_id`:

   | `source` | Folder | `source_id` |
   | --- | --- | --- |
   | `apple-notes` | `Apple Notes` | the note's `id` from `apple-notes-metadata.json` (ADR-0019), e.g. `x-coredata://…/ICNote/p1356`; for a file without a match `export:` followed by its path in the export, e.g. `export:Baking/Pizzateig.md` |
   | `simplenote` | `Simplenote` | the note's `id` in `notes.json` |
   | `html` | `HTML` | the file's path relative to the folder chosen for the import |
   | `markdown` | `Markdown` | the file's path relative to the folder chosen for the import |
   | `yojimbo` | `Yojimbo` | the item's `ZUUID` in Yojimbo's store (ADR-0067) |

   Paths in `source_id` use `/` and are NFC-normalized.
2. The note is written to `notes/<Folder>/` followed by the source's folders (for Apple Notes the note's folder in Notes), with a file name as in §3. Example: `notes/Apple Notes/Brot und Germgebäck/pizzateig.md`.
3. The text of the note is the source's text converted to Markdown. Changes beyond the conversion are limited to: line endings to LF, NFC normalization, attachments stored under §6 with their links rewritten (§5.5), a heading with the title the source gives the note (rule 7), and a final tag line (rule 5) with the tags the user added to the import.
4. **Folder tags.** Each folder level of the source gives one tag level: its name, NFC-normalized, with every character that §5.3 does not allow in a tag name replaced by `-`, runs of `-` collapsed to one and `-` at either end removed. Levels that end up empty are left out. Nested folders give one tag with `/` between the levels: `Radio` › `QRP Kits` → `#Radio/QRP-Kits`. If the result is not recognized as a tag by §5.3 (e.g. `#2024` or `#a0b1c2`), the folder gives no tag.
5. Tags the user added to the whole import, folder tags and tags the source keeps outside the text (Simplenote `tags`) are written on one final line, in this order, separated by spaces, after an empty line: `#import/2026-11 #Radio/QRP-Kits #ÖVSV`. A tag the text already carries, or that comes earlier on the line (§5.3, compared after normalization), is not repeated. A source tag is normalized like a folder level (rule 4) and left out if the result is not a tag. A source MAY give a tag as several levels, each normalized like a folder level and joined with `/`, like nested folders: Yojimbo's tags made only of digits go below a prefix the user chooses (`2019` → `#year/2019`, rule 8). Tags the user adds MUST each be a tag by §5.3 as a whole; an implementation refuses others before the dry run rather than changing them (ADR-0043). A note that gets no such tags gets no final line.
6. **Notes in the source's trash** (Simplenote `trashedNotes`) are imported like the others and then moved to the trash (§8), with `original_path` where they were written. The log lists them as `added` with that path; a re-import finds them missing (§12.3 rule 3), and undo leaves them where they are (§12.4 rule 3). A note imported before that the source has since moved to its trash is treated as in §12.3 and is never moved to the trash by an import.
7. **Title.** If the source names the note outside its text (an HTML page's `<title>`, a Markdown file's front-matter `title`, a ChordPro file's `{title}`, §5.7 rule 9) and the text does not start with a level-1 heading, `# <title>` is put at the top of the body, after the front matter, followed by an empty line, so the note shows that title (§5.2). A front-matter `title` stays in the front matter. A leading level-1 heading wins over the source's name (ADR-0020).

8. **Yojimbo** (ADR-0067). Each item becomes one note; items in Yojimbo's trash, encrypted items, serial numbers and passwords are not imported, and the report counts them. The body has, in this order and each only if the item has it, separated by empty lines: `# <name>`; the item's URL as `<https://…>` on a line of its own; its comments; a note's text; its file, linked as when it is added to a note (a PDF or a picture with `![name](…)`); and the final tag line (rule 5). A web archive's note shows a PDF made from it, then links the `.webarchive`, which is stored unchanged. The final tag line has, after the tags the user added, the item's Yojimbo tags in the order of their names, then `#flagged` for a flagged item. A text file beside an attachment (§6) gets Yojimbo's text of it only if the attachment has no text of its own.

### 12.2 Import log

Each import run that writes notes has one file `.notesapp/import-log/<run-id>.yaml`, where `<run-id>` is a ULID created when the run starts:

```yaml
format: 1
id: 01JB2C3D4E5F6G7H8J9K0K1M2N   # equals the file name
source: apple-notes              # as in §12.1, or schnipsle-archive (§13.3)
input: Schnipsle-Import          # name of the chosen file or folder, for display
tags:                            # tags added to every note (§12.1 rule 5), without `#`; only if any
  - import/2026-11
started: 2026-10-29T10:15:00+01:00
finished: 2026-10-29T10:15:42+01:00   # missing while the run is still writing
undone: null                     # time of the undo, or null
notes:
  - source_id: x-coredata://1377F3B4-5733-4698-AF6B-FB430E3F3051/ICNote/p1356
    id: 01JB2C3E0F1G2H3J4K5K6M7N8P   # the note's id (§4)
    path: notes/Apple Notes/Brot und Germgebäck/bierkruste.md
    action: added                # added | updated
    source_modified: 2025-09-15T07:55:31Z   # the source's modification time, if it has one
    hash: 5f0c…e2                # SHA-256 (lowercase hex) of the file as written
  - source_id: '4f7a54ed11e9425db36b31f42f83db46'
    id: 01JB2C3E7Q8R9S0T1V2W3X4Y5Z
    path: notes/Simplenote/kein-netz-songtext.md
    action: updated
    source_modified: 2026-06-18T21:09:29.104Z
    hash: 9a41…07
    replaced: 20261029T091500Z   # the snapshot (§7) of the version this run replaced
```

1. `format`, `id`, `source`, `started` and `notes` are REQUIRED; `tags` is OPTIONAL; in each entry `source_id`, `id`, `path`, `action` and `hash` are. Timestamps are RFC 3339 with offset; `replaced` names a snapshot in `.notesapp/history/<id>/` without its extension.
2. `notes` lists every note the run wrote, in the order written. Notes the run skipped are not listed (the dry-run report shows them).
3. A writer MUST create the log before writing the first note and MUST add each entry no later than the note is written; it MAY add entries in batches ahead of writing their notes. It sets `finished` when the run ends. A reader MUST therefore accept entries whose note does not exist or differs from `hash`, and MUST treat a log without `finished` like a finished one.
4. `path` is where the note was written, relative to the vault root. Notes are found by `id` (§3); the path is only a hint.
5. Unknown keys, at the top level and in entries, MUST be preserved. A log with `format` greater than the reader supports MUST NOT be changed or undone, and its entries MUST NOT be used for re-import. A log that is not YAML MUST NOT be overwritten.
6. Logs are kept until the user removes them. Removing a log only removes the ability to undo that run and to update its notes by re-import.

### 12.3 Re-import

1. A note from the source matches the latest entry with the same `source` and `source_id` in a log that is not undone (entries with `kept: true` in undone logs count, §12.4). Without a match the note is added.
2. With a match, the note in the vault (found by the entry's `id`) is replaced only if its current content hash equals the entry's `hash` **and** the source's modification time is later than the entry's `source_modified`. The replaced version MUST first be stored as a snapshot (§7), and the write MUST follow §10. The note keeps its `id`, `created` and file name; the run logs it as `updated` with `replaced`.
3. In every other case (changed in the vault, no newer source, note missing, or no modification time in the source) the note is skipped, and the report says why.

### 12.4 Undo

Undoing a run goes through its log in reverse order. For each entry, with the note found by `id`:

1. If the note's content hash differs from `hash`, the note is kept, and the entry gets `kept: true`.
2. Otherwise, an `added` note is moved to the trash (§8); an `updated` note gets the version in snapshot `replaced` back, after its current version is stored as a snapshot.
3. A missing note is left as it is.
4. A note that cannot be moved to the trash or given its previous version back, e.g. because snapshot `replaced` is no longer in the history (§7), is kept as in rule 1, and the undo reports why.
5. Where several entries of the run have the same `id` (an archive's copies, §13.3 rules 2.6 and 3), a note at another of these entries' `path` is that entry's note, not this one's, and so is a note in the trash (§8) whose `original_path` is that `path`. An entry whose note is gone is therefore missing (rule 3), even if a copy with its `id` is in the trash, put there before the undo or by it.

Then `undone` is set to the time of the undo. An undone run cannot be undone again. Undo never deletes text: every version it removes is in the trash or the history.

## 13. Archives

A Schnipsle archive holds notes of a vault with their attachments and, if chosen, their history, in one zip file, so they can move to another vault or be kept as a backup (ADR-0061). Unpacked, it is a vault (§1).

### 13.1 Layout

1. An archive is a zip file holding one folder, named as the archive's file without its extension. Entry names use `/` and are encoded in UTF-8 (the zip's language encoding flag set); file names are kept as they are in the vault. Zip64 is used where it is needed.
2. The folder is a vault:

   ```text
   <name>/
     notes/…                 the chosen notes, each at its path in the vault
     attachments/…           the attachments (§6) they link to, with their sidecars (`.yaml`, `.txt`)
     .notesapp/
       vault.yaml            a new id (§2)
       archive.yaml          the manifest (§13.2)
       history/<note-id>/    the chosen notes' snapshots (§7), if chosen
       trash/                the vault's trash (§8), whole vault only, if chosen
       smart-folders.yaml    whole vault only (§9)
       settings.yaml         whole vault only (§7)
       import-log/           whole vault only (§12.2)
   ```

3. Notes, snapshots, trashed notes and attachments MUST be stored byte for byte as they are in the vault. `vault.yaml` MUST have a new `id`.
4. The attachments are those a note, a snapshot or a trashed note in the archive links to (§5.5, resolved relative to the note's path in the archive). A whole-vault archive holds every file of the vault (unknown ones included, §1) except hidden files (names starting with `.`, other than `.notesapp/`) and, if not chosen, the history and the trash.
5. A writer that cannot read a file the archive should hold (e.g. one not downloaded from iCloud) MUST stop and name it; it MUST NOT write an archive without it.
6. A writer MUST write the archive to a temporary file and rename it when complete, and MUST NOT write it inside the vault it archives.

### 13.2 Manifest

`.notesapp/archive.yaml`:

```yaml
format: 1
created: 2026-12-08T10:15:00+01:00   # when the archive was written
app: Schnipsle 0.9.3                  # what wrote it, for display
vault:                                # the vault the notes come from
  id: 01JA7Q5Y0Z8H3K2M6N4P9R1S2T
  name: My Notes
chosen: tag                           # vault | notes | tag | smart-folder | search
name: radio                           # the tag (without `#`), smart folder or search; only for those
history: true                         # snapshots included
trash: false                          # trash included
notes: 42                             # number of notes in notes/
```

1. `format`, `created` and `vault.id` are REQUIRED; the other keys are OPTIONAL and for display only.
2. A zip or folder without `archive.yaml`, or whose `archive.yaml` is not YAML or lacks a required key, is not an archive: it MUST NOT be imported as one.
3. An archive whose `format` is greater than the reader supports MUST NOT be imported. Unpacked, it is still a vault, read under §2.
4. Unknown keys MUST be ignored.

### 13.3 Importing an archive

Importing an archive (a zip file as in §13.1, or a folder unpacked from one) writes its notes, history and attachments into the vault. It goes through the dry run, the import log and undo of §12, with these rules instead of §12.1 and §12.3.

1. **Notes are written byte for byte.** The import MUST NOT add `source` or `source_id`, a tag line or a title heading, and MUST NOT change the front matter, except as rule 4 says.
2. **Matching:** each note of the archive's `notes/` is matched by its `id` (§4). Two texts count as the same if they are equal but for the front matter's `modified` and `pinned` (ADR-0053). "In the history of a note" means equal to a snapshot in `history/<id>/` of that side. Then, in this order:
   1. No note in the vault and none in its trash has the `id`: the note is **added** at its path in the archive, with `-2`, `-3`, … if the name is taken (§3).
   2. The vault's note is the same: **skipped**.
   3. Only the vault's trash has the `id`: **skipped**; the report says it is in the trash.
   4. The vault's note is an earlier version of the archive's, and the archive's note is not in the vault's history: the note is **updated**. The vault's note is an earlier version if it is in the archive's history of the note, or if its content hash equals the `hash` of the latest entry with that `id` in a log of source `schnipsle-archive` that is not undone. The note's current version MUST first be stored as a snapshot (§7), the write MUST follow §10, and the note keeps its file. The log entry has `action: updated` and `replaced`.
   5. The archive's note is in the vault's history, and the vault's note is not in the archive's history: **skipped**, as newer in the vault.
   6. Otherwise the note is **kept as both**: the archive's file is written beside the vault's note, in the same folder, with `-2`, `-3`, … added to its name, as a copy with the same `id` (§4, ADR-0042, ADR-0053). The log entry has `action: added`. If a file with that `id` and the same text is there already, the note is skipped instead.
3. **Several files with one `id` in the archive:** the first by ADR-0053's order is matched as above; each other one is kept as both (rule 2.6).
4. **A note without a valid `id`** (a file another program put in the vault) gets front matter as when the app first writes a note (§3): a new `id`, and `created` and `modified` set to the time of the import. That is the only change made to it. It is then added as in rule 2.1. Its log entry's `source_id` is `path:` followed by its path below the archive's `notes/`. It is skipped if the latest entry with that `source_id`, in a log of source `schnipsle-archive` that is not undone, is there.
5. **The archive's trash:** a trashed note whose `id` neither the vault's notes nor its trash has is moved into the vault's trash with its `.yaml` (§8). The log lists it as `added`, and undo leaves it there (§12.1 rule 6).
6. **History:** for every note of the archive and of its trash with a valid `id`, each snapshot the vault's `history/<id>/` lacks is copied. A snapshot whose name is taken by different content is stored under the next free `-n` name (§7). Snapshots are never replaced.
7. **Attachments:** each attachment the vault lacks is copied with its sidecars (§6); a sidecar is copied only if the vault lacks it. An existing file MUST NOT be replaced. An attachment whose content does not match its name (§6) MUST NOT be copied, and the report names it.
8. **Smart folders:** a folder of the archive's `smart-folders.yaml` whose `id` the vault has is skipped; any other is added at the end, with ` 2`, ` 3`, … appended to its name if the name is taken, written under §9 rule 7. The archive's `vault.yaml`, `settings.yaml` and `import-log/` MUST NOT be imported.
9. **Log:** the run's import log (§12.2) has `source: schnipsle-archive`, `input` the archive's name, and in each entry `source_id` equal to the note's `id` in the archive (rule 4 for a note without one). It has no `tags`.
10. **Undo** follows §12.4, which tells notes with the same `id` apart by the paths the run wrote them to (rule 5). Copied snapshots and attachments, and notes the import moved into the trash, stay.
11. **Safety:** entries whose names are absolute, contain `..` or lie outside the archive's folder, and symbolic links, MUST NOT be read. If any is present, the import MUST stop before writing and name it. Entries below a top-level `__MACOSX/` folder, which Finder's Compress adds beside the folder, are the exception: they MUST NOT be read, the import goes on, and its report MUST name the folder. Entries in the folder but outside `notes/`, `attachments/` and `.notesapp/`, such as unknown files of a whole-vault archive (§13.1 rule 4), MUST NOT be read either; the import goes on, and its report MUST name them.
