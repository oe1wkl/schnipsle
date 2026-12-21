---
id: 01M8EAJZW0N8XSTV3YEPT2TDT1
created: 2026-11-27T23:00:00+01:00
modified: 2026-12-21T18:00:00+01:00
---

# Import

**File › Import…** on the Mac brings notes from other apps into the open vault: from Apple Notes, Simplenote, web pages saved as HTML, Markdown files from other editors, and Yojimbo. It also brings notes from another vault, or a backup, in a Schnipsle archive. The iPhone has no import; notes imported on the Mac reach it through iCloud.

An import never changes the source, never replaces a note you changed in Schnipsle, and can be undone.

## How an import goes

1. Choose the app under **From**, and read the steps shown for it.
2. Optionally, write tags into **Add tags**, such as `#import/2026-11`. Every imported note gets them, so you find the whole batch in one tag folder and can sort it out from there. A Schnipsle archive takes no tags.
3. Choose the folder or file to import (**Choose folder…**, **Choose file…** or **Choose zip file…**).
4. Schnipsle reads it and lists every note with what it would do: **New**, **Update**, **Copy beside** (only from an archive) or **Skipped**, and where the note would go, or why not. Nothing is written yet.
5. **Import** writes the notes, with a progress bar. Afterwards the list shows each note, and a click opens it. Imported notes can be searched at once.

Each note keeps the dates it had in the other app, where the app exports them. The notes are written into a folder of their own inside `notes`, named after the app, such as `notes/Simplenote`. The folders a note was in become tags, on a line at the end of the note: a note from the folder "Radio" in "Projects" gets `#Projects/Radio`. Tags from **Add tags** and tags the other app keeps go on the same line. A tag the text has already is not added again.

A line in an imported note that would turn into a tag by mistake, such as `#define LED 13` in a piece of code that is not marked as code, is pointed out in the list.

Choosing a folder inside the open vault, or one that holds it, is refused.

## Importing again

Import the same export again later, and Schnipsle brings only what is new:

- notes it imported before are updated if they are newer in the export and you have not changed them here;
- notes you changed here since are kept as they are, and the list says so;
- notes you deleted here since are not brought back.

After an import was undone, importing the same export again brings its notes back.

## From Apple Notes

Apple Notes exports notes as Markdown, but leaves out when they were written and which folder they were in. So the import takes two steps:

1. In Notes, open a folder, select its notes (⌘A) and choose **File › Export as › Markdown**. Save them into a folder of their own inside one folder for the import, such as "Schnipsle-Import". Do this for each folder you want.
2. In Schnipsle, choose that folder. With **Read dates and folders from Notes**, Schnipsle reads them from Notes; macOS asks once whether it may. Nothing in Notes is changed. Reading takes about half a minute for a few hundred notes.

Without the dates and folders, every note gets the time of the export, and a later import with them would add the notes a second time. So let Schnipsle read them.

Locked notes are not exported by Notes. Nor are notes with the same title as another note in their folder; the list names them, so you can rename them in Notes and export again.

## From Simplenote

In Simplenote, choose **File › Export Notes** (in the web app: **Settings › Tools › Export Notes**). It saves a zip file; choose it as it is, without unpacking it.

Notes keep their dates and pins. Simplenote's tags become tags at the end of each note, unless the text has them already. Notes in Simplenote's trash go into the trash here.

## From HTML files

Choose a folder of web pages (`.html`, `.htm`), such as pages saved from a browser, or a single page. Each page becomes a note, named after its first heading or its title, and its subfolders become tags. Pictures saved with a page or held in it are copied into the vault, as are files it links to in the folder; pictures and links on the web stay links.

## From Markdown files

Choose a folder of Markdown files (`.md`), such as notes from another editor, or a single file. Each file becomes a note as it is, its front matter included, and its subfolders become tags. A `title` in the front matter becomes the note's heading. Hidden folders, such as `.obsidian`, are left out. Pictures and files the notes link to in the folder are copied into the vault.

Songs in ChordPro (`.cho`, `.crd`, `.chopro`, `.chordpro`) become notes with their title and the song as a song sheet ([Music](music.md)).

To use a folder of Markdown notes as it is, without copying it, open it as a vault instead: see [Vaults and files](vaults-and-files.md).

## From Yojimbo

Choose Yojimbo's folder, the folder "Yojimbo" in your home folder; Schnipsle suggests it. It reads a copy of the library, so Yojimbo may stay open, and it changes nothing in it. Only libraries of Yojimbo 4.7 are read; another version is refused before anything happens.

Each item becomes a note in `notes/Yojimbo`, with its name as the heading, its comments as the text, and its dates:

- a PDF or a picture is shown in the note, and its text is searched ([Notes and pictures](notes-and-pictures.md));
- a note keeps its text with its links, lists and emphasis, but not its fonts and colours;
- a web archive is kept as it is, and a PDF is made of it and shown in the note, so the iPhone shows it too. Making the PDF loads nothing from the web: what the archive did not keep stays missing;
- a bookmark has its address.

Yojimbo's tags go on the tag line at the end of the note, and a flagged item gets `#flagged`. Tags made only of digits, such as `2019`, are no tags in Schnipsle, so they go below another tag: with **Years go below** set to `year`, as it is at first, `2019` becomes `#year/2019`. Leave the field empty to leave such tags out. The list names Yojimbo tags that give no tag.

Under **Import**, choose the kinds of items you want: PDFs, pictures, notes, web archives and bookmarks. Serial numbers are never imported, as they do not belong in plain files synced to iCloud, nor are encrypted items and Yojimbo's trash. Labels and tag collections stay in Yojimbo; make smart folders for what the collections showed ([Tags and smart folders](tags-and-smart-folders.md)).

Making the PDFs of web archives takes a moment while the import reads the library.

## From a Schnipsle archive

Choose the zip file that **Schnipsle archive** in the export dialog wrote ([Export](export.md)), or the folder unpacked from it. Unlike the other imports, the notes come in as they are: with their dates, at the paths they had in their vault, and without tags added. Their attachments come along, as do the earlier versions and smart folders the archive holds.

Schnipsle recognises a note this vault has already, even if it was moved or renamed:

- the same note is skipped;
- if the version here is an earlier one of the archive's, the note is updated, and the version here goes into its history first;
- if the archive's version is an earlier one of the note here, the note is skipped;
- if both changed, the archive's version goes beside the note as a copy. The note then shows both versions to choose from, as when it was changed on two devices ([Sync with iCloud](sync-with-icloud.md));
- a note that is in the trash here stays there. Restore it and import again to compare it with the archive's version.

Notes in the archive's trash that this vault does not know go into the trash here. Earlier versions, attachments and smart folders are only added, never replaced; a smart folder whose name is taken gets a number. Files outside the notes, attachments and history, such as a text file kept in the vault's folder, are not imported, and the list names them. An archive with a file that would land outside its folder, or with a link to another place, is refused as a whole.

Importing the same archive again brings nothing twice.

## Undoing an import

**File › Imports…** lists the imports into the open vault, newest first, each with the tags it added and what it brought in. **Undo…** first shows what undoing would do:

- notes the import added go to the trash;
- notes it updated get their version from before the import back, from the history;
- notes you have changed here since stay as they are.

After an archive, the copies it put beside notes go to the trash as well. The earlier versions, attachments and smart folders it added stay, as do the notes it put into the trash.

**Undo import** then does that, and marks the import as undone. Nothing is deleted for good: the notes are in the trash ([History and trash](history-and-trash.md)).

Each import is recorded in the vault, in `.notesapp/import-log`.

#schnipsle_manual
