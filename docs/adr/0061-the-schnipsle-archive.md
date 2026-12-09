# ADR-0061: The Schnipsle archive: a vault in a zip file, imported with its ids

- Status: Accepted; rule 14 amended on 2026-12-08: files outside `notes/`, `attachments/` and `.notesapp/` are skipped and named, no longer refused, so a whole-vault archive with unknown files (rule 4) can be imported; so is the `__MACOSX/` folder that Finder's Compress adds beside the archive's folder. Rule 13 amended on 2026-12-09: undo tells a run's notes with one `id` apart by the paths it wrote them to, so a copy in the trash is not taken for a note deleted here
- Date: 2026-12-08
- Deciders: Willi Kraml
- Related: F-20, N-01, N-04, ADR-0006, ADR-0009, ADR-0011, ADR-0012, ADR-0019, ADR-0042, ADR-0049, ADR-0050, ADR-0053, format.md §4, §6–§9, §12, §13

## Context

Notes cannot yet move between vaults without losing what makes them the same note. The export writes converted files (HTML, PDF and so on), not the vault's files. The Markdown import keeps the text but gives every note a new `id` (format.md §12.1), so the history stays behind, and a second import of the same notes makes duplicates. A vault also has no backup of its own: Time Machine and iCloud Drive keep copies of its files, but not one file that can be stored elsewhere and brought back.

M8 adds documents to the vault: about 2 GB of scanned papers in the owner's vault. The roadmap puts the archive first, so the vault has a backup before it holds them (`docs/design/next-features.md` §3, decided 2026-12-04). That analysis proposed a small vault in a zip file, imported keeping `id`, `created` and `modified`. Three things were left open:

1. How the import decides that a note was changed only in the archive, which may replace the note in the vault, and when it was changed on both sides, which must keep both. `modified` cannot decide it: settling a conflict stamps a new one (ADR-0053), and two devices' clocks differ.
2. What a whole-vault archive holds beyond notes, attachments and history.
3. The file name and where the import is offered.

## Decision

**An archive is a vault in a zip file, with a manifest.** Unpacked, it opens as a vault (N-01). Imported, its notes keep `id`, `created`, `modified` and their files byte for byte, and its history and attachments are added to the vault's. Nothing in the vault is ever replaced unless the vault's version is known to be an earlier version of the archive's. format.md §13 holds the normative rules. In short:

### Export (Mac and iPhone)

1. **What is chosen:** in the export dialog, "Schnipsle archive" is a format beside HTML, PDF and the others. It is offered for this note, the notes in the list (a tag folder, a smart folder, a search) and the whole vault. A book note's export as a book (ADR-0049) does not apply. Links to notes that are not in the archive stay as written, and the report counts them.
2. **What goes in:**
   - the chosen notes at their paths under `notes/`, byte for byte;
   - every attachment they link to, with its sidecar;
   - a new `.notesapp/vault.yaml` and the manifest `.notesapp/archive.yaml`.
3. **Two switches:**
   - **With history:** the snapshots of the chosen notes and the attachments those snapshots link to. On for the whole vault, off otherwise.
   - **With the trash:** the notes in the trash and their attachments. Offered and on for the whole vault only.
4. **The whole vault** is every file of the vault, unknown files included (format.md §1), except:
   - hidden files: names starting with `.`, other than `.notesapp/`;
   - the history and the trash, if their switch is off.

   So `settings.yaml`, `smart-folders.yaml` and the import logs are in it, and the backup restores by unpacking. `vault.yaml` gets a new `id`, so an unpacked backup beside its vault is never taken for the same vault (ADR-0009).
5. **Files only in iCloud** (dataless, ADR-0050) are downloaded first. A file that cannot be read stops the export, with its name. An archive never leaves a file out without saying so.
6. **The archive is a `.zip`** named after what was chosen and the date, e.g. `My Notes 2026-12-08.zip`. It holds one folder of that name, as a zip export does. It is written to a temporary file beside the target and renamed when complete. Files that are compressed already are stored, not compressed again (PDFs, images, history snapshots). Zip64 is used where it is needed: more than 65,535 entries, or a file over 4 GB. The export refuses a target inside the vault, as the import refuses input from inside it: a later whole-vault archive would otherwise contain the earlier one.

### Import (Mac first)

7. **Where:** File › Import… gets the source "Schnipsle archive". It takes the zip file, or a folder unpacked from one. The folder must have the manifest; a vault without one is not an archive. The import goes through the pipeline of ADR-0012 and ADR-0019:
   - a dry run first, with its report;
   - the import log;
   - undo.
8. **Written byte for byte:**
   - Notes keep their front matter and text. There are no `source` or `source_id` keys, no tags added to the import, and no title heading (§12.1 rules 1, 3, 5 and 7 do not apply).
   - A note moved to another vault and back is then the same file.
   - The one exception is a note without an `id`, a file another program put in the vault. It gets front matter with a new `id`, as the app adds when it first writes a note (§3).
9. **Each note, found by its `id`, is:**
   - **added** if the vault has no note and no trashed note with that `id`. It goes at its path in the archive, with `-2`, `-3`, … if that path is taken (§3).
   - **skipped as the same** if the vault's note has the same content, ignoring `modified` and `pinned` (ADR-0053).
   - **updated** if the vault's version is an earlier version of the archive's, and the archive's text is not in the vault's history. The vault's version is an earlier one when its text is in the archive's history of that note, or equals what the last archive import that is not undone wrote for it. The vault's version goes into the history first. The note keeps its file, and the log has `replaced`.
   - **skipped as newer here** if the archive's text is in the vault's history of that note, and the vault's text is not in the archive's.
   - **kept as both** in every other case, for instance when each text is in the other side's history. The archive's version is written beside the vault's note as a copy with the same `id`, which the app already shows as another version to choose from (format.md §4, ADR-0042, ADR-0053), as the manual update does. A copy with that content already there is not written again.
   - **skipped as in the trash here** if only the vault's trash has the `id`. The note stays deleted; the user can restore it and import again.
10. **The archive's trash:** a trashed note whose `id` the vault does not know goes into the vault's trash, with its `original_path`.
11. **History and attachments only grow.**
    - Snapshots are immutable and named by time (§7). The import copies every snapshot the vault lacks, for every note of the archive. A snapshot whose name is taken by other content is stored under the next `-n` name.
    - Attachments are named by their content (§6). The import copies every attachment the vault lacks, and its sidecar. An existing file is never replaced. An attachment whose content does not match its name is left out and reported.
12. **Smart folders:**
    - A smart folder whose `id` the vault already has is skipped.
    - Any other is added, with ` 2`, ` 3`, … appended if its name is taken.
    - `settings.yaml`, `vault.yaml` and the archive's import logs are not imported: the vault's own settings stay.
13. **The log and undo:** the run writes an import log (§12.2). It has source `schnipsle-archive`, and each entry's `source_id` is the note's `id` (for a note without one, `path:` and its path in the archive). Undo is §12.4:
    - added notes and copies go to the trash;
    - updated notes get the version that was replaced;
    - where several entries share an `id` (a copy and the note it was written beside, rule 9), each entry's note is the one at the path the run wrote it to, wherever the `id` is found. A note at another of these entries' paths, or in the trash from there, belongs to that entry. Without this, undo took a copy that it had just moved to the trash for a note deleted here, and reported "in the trash" where its dry run had said "gone"; with the app's index it could even keep a copy as the other entry's note, changed here.

    Notes the import put into the trash, copied snapshots and copied attachments stay. They hold no text that is not elsewhere, and removing them would delete files the import cannot tell apart from the vault's own.
14. **Safety of the zip:**
    - If an entry lies outside the archive's folder (absolute paths, `..`) or is a symbolic link, the import stops before writing anything and names it. The one exception is a `__MACOSX/` folder beside the archive's folder: Finder's Compress adds it when an unpacked archive is zipped again. Its entries are not read, and the report names the folder.
    - An entry in the folder but not under `notes/`, `attachments/` or `.notesapp/`, such as an unknown file of a whole-vault archive (rule 4), is not read. The import goes on, and its report names the entry.
    - Entries are read straight from the zip, so a 2 GB archive needs no unpacked copy.

## Options considered

**How the archive is stored:**

| Option | Pros | Cons |
| --- | --- | --- |
| A: the vault's files in a zip, with a manifest (chosen) | Opens as a vault when unpacked (N-01); one file for Files, mail and the share sheet; merging reuses the rules of §6 and §7 | A zip of 2 GB takes a while to write; needs zip64 for large vaults |
| B: export as Markdown, then import (today) | Exists | New ids, no history, duplicates on the second import |
| C: a format of our own (one JSON or SQLite file) | Fast to read | Needs the app to read it; breaks N-01 |
| D: a folder, not a zip | Nothing to pack | Not one file on the iPhone or for mail; the import accepts an unpacked archive anyway |
| E: our own extension (`.schnipsle`, a zip inside) | Double-click imports; "Open in Schnipsle" on the iPhone | Finder does not unpack it; hides that it is a zip. Can be added later as a second name |

**How the import tells which side changed:**

| Option | Pros | Cons |
| --- | --- | --- |
| A: the versions in the histories, and the last import's log (chosen) | Right whenever either side's history or the log knows the other's text; on doubt keeps both | A note moved out without its history, changed there and brought back comes back as a copy beside it |
| B: the later `modified` wins | Simple | Clocks differ, settling stamps `modified` (ADR-0053); can replace text the user wrote |
| C: keep both whenever the texts differ | Never wrong | A note edited in the archive and brought back always needs a choice |

## Consequences

- **Positive:**
  - Notes move between vaults with their identity and history.
  - The whole vault has a one-file backup that restores by unpacking, or by importing into a new vault.
  - An import never replaces text that is not stored as an earlier version: the replaced version is in the history, and a doubtful case keeps both.
- **Negative:**
  - Attachments and snapshots an import copied stay after its undo. Removing attachments no note uses is left for later.
  - An archive changed on both sides adds copies that the user settles one by one.
  - Notes moved out without their history (the default for a selection), changed elsewhere and brought back come back as copies beside them. The history in the archive is what tells the import that the vault's text is an earlier version.
  - Archives from a newer format are refused until the app is updated (§13.2).
- **With this ADR:** format.md 0.19 §13 (rule 11 amended in 0.20; §12.4 rule 5 added in 0.21), and fixtures in `tests/fixtures/format/13-archive/`, checked against each other by `crates/import/tests/archive_fixtures.rs`.
- **Follow-up work:**
  - The exporter, in `crates/export` (writing the zip as it goes, not in a staging folder, so a 2 GB vault does not need 2 GB more space).
  - The importer, in `crates/import`.
  - A section in the manual, `notes/schnipsle-manual/export.md` and `import.md`.
  - The data-safety tests (N-04) extended with archive imports into a vault changed in between.
  - Later, if wanted:
    - a reminder of the last backup;
    - an archive written to a chosen folder on a schedule;
    - the import on the iPhone, where it would be the first import;
    - our own extension.
