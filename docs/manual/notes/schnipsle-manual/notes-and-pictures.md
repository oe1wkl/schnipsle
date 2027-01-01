---
id: 01M8EAJZW03EE3QFV9HZ0DKC6T
created: 2026-11-27T23:00:00+01:00
modified: 2026-12-31T10:00:00+01:00
---

# Notes and pictures

## Writing a note

**New** (⌘N on the Mac) starts a note with the heading "New note", and puts the cursor below it. Change the heading to the note's title and write on.

There is no Save button. Schnipsle saves a moment after you stop typing, and when you leave the note; the status line under the note says "Saved" with the time. If a note cannot be saved, for example because the vault's folder has gone, the note stays open and the status line says why, so nothing you typed is lost.

The note's title is its first heading, or else its first line. When you leave a note whose title has changed, Schnipsle renames its file to match: "Shopping list" is saved as `shopping-list.md`. A name that is taken gets a number (`shopping-list-2.md`); no file is ever replaced.

How to write headings, lists, tasks, tables and links is in [Markdown](markdown.md).

## The list of notes

The list shows the notes of the vault, or those of the tag, smart folder or search you picked; the line above it says which, and **Show all** goes back to all notes. The menu above the list sorts them by **Recently changed**, **Recently created** or **Title**, or oldest first by **Least recently changed** or **Least recently created**; a search can also be sorted by **Relevance**, and a smart folder keeps an order of its own. Below each title are the date of the last change, or the time if it was today, and the first words of the note, or in a search the words found. Sorted by creation, the list shows the date each note was created instead. That date stays the same when a note is changed, also when you rename or merge a tag in many notes at once. The date of the last change is the one in the note's front matter, so an imported note keeps its old date; a note without one goes by the date of its file. On the Mac, rest the pointer on a note to see its file and both dates. On the iPhone, ‹ goes back from a note to the list.

- 📌 marks a pinned note. **Pin** in the bar under a note pins it, and pinned notes come first in every list. **Unpin** takes it back. Pinning writes `pinned: true` into the note's front matter and does not count as a change.
- A cloud marks a note that is in iCloud but not on this device yet. Pick it, and Schnipsle asks iCloud for it and opens it when it is here. See [Sync with iCloud](sync-with-icloud.md).

## The outline of a note

**Outline** under the note, or **View › Outline** (⇧⌘O) on the Mac, lists the headings of the open note, the deeper ones further in. Tap or click one to go to it; if its section is folded (see below), it opens. The heading of the section you are in is in colour, and the list opens there.

**Fold All** and **Unfold All** at the top of the list hide and show all sections at once, also on the iPhone.

The outline is made from the text each time, so it is always up to date, and nothing is added to the note. Headings inside a quote or a list are not in it.

## Folding sections

In a long note you can fold away the sections you are not working on. The arrow **›** after a heading hides everything below it, up to the next heading of the same level or higher, and shows it again; a folded heading is followed by "…". On the Mac the arrow of an open section shows when you point at the heading; on the iPhone and iPad it is always there.

- **View › Fold Section** (⌥⌘←) folds the section the cursor is in, and used again the one around it. **View › Unfold Section** (⌥⌘→) opens the folded heading the cursor is on.
- **View › Fold All Sections** (⇧⌥⌘←) leaves only the headings and the text below the title, as an overview of the note. A section you then open shows its own subsections still folded. **View › Unfold All Sections** (⇧⌥⌘→) shows everything again.

Folding changes only what you see: the file stays as it is, and exports, prints and searches include the hidden text. A section opens by itself when something in it is found or changed. If you select text from above a folded section to below it and delete it, the hidden text goes too; ⌘Z brings it back.

Folds are not kept: a note opens with all its sections shown.

## Find and replace in a note

On the Mac, **Edit › Find › Find in Note…** (⌘F) opens a bar above the open note; on the iPhone and iPad, tap **Find** under the note. Type what you look for: every place is marked, the bar says how many there are, and the note shows the first one from where the cursor was.

- **‹** and **›** go to the previous and the next place, as do **⇧⌘G** and **⌘G**, or **Shift-Return** and **Return** in the field.
- **Aa** finds the text only as you typed it, with its upper and lower case. **ab** finds only whole words, so `mast` is not found in "master".
- Accents and umlauts count: `schon` does not find "schön". The search field above the list ignores them.
- The Markdown is searched, so an address behind a link, a table or a score is found too; the note then shows its Markdown there. The lines between `---` at the start of a note are left out, as Schnipsle keeps the note's `id` and dates there.

**Replace…** in the bar, or **Edit › Find › Find and Replace…** (⌥⌘F), shows a second field. **Replace** changes the place shown and goes to the next; **Replace All** changes every place in this note. With the second field empty, the text found is deleted. ⌘Z takes a replacement back, and all of Replace All in one step; on the iPhone and iPad, **Undo** in the bar under the note does.

**Done** or **Esc** closes the bar. What you looked for stays for the next note. To find notes instead, use the [search field](query-language.md).

## The bar under a note

| Button  | What it does                                                                       |
| ------- | ---------------------------------------------------------------------------------- |
| Pin     | Lists the note first; Unpin takes it back                                          |
| History | Shows the earlier versions of the note ([History and trash](history-and-trash.md)) |
| Export  | On the iPhone: exports the note ([Export](export.md))                              |
| Find    | On the iPhone and iPad: finds and replaces text in the note                        |
| Outline | Lists the headings of the note, to go to one                                       |
| Insert  | Adds pictures, PDFs or other files to the note                                     |
| Music   | Adds a score, or changes the one at the cursor ([Music](music.md))                 |
| Delete  | Moves the note to the trash; Undo brings it back                                   |
| Source  | Shows the note as Markdown; Preview shows it formatted again                       |

The tags of the note are shown in the bar as well, each with a **×** that removes it from the note ([Tags and smart folders](tags-and-smart-folders.md)).

On the left the bar says how many words the note has and how long it takes to read; see "Counting words" below.

On the iPhone and iPad, **Undo** shows in the bar after a button changed the note: after a picture was inserted, a task ticked or a tag removed. Tap it to take that change back. Shaking the phone undoes typing, but not such changes. On the Mac, ⌘Z and **Edit › Undo** take back both.

## Counting words

The bar under a note shows its number of words and the time to read them, at 200 words a minute. Select some text, and it counts only that; on the iPhone and iPad this count shows above the keyboard while the keyboard covers the bar. A word is anything between two spaces with a letter or a digit in it.

| Part of the note                                                          | What counts                                                                                                    |
| ------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------- |
| Text, headings, lists, tables                                             | Every word, also a tag inside a sentence; not the Markdown marks, nor the address behind a link                |
| A score (`abc`)                                                           | Its title (`T:`), composer (`C:`) and lyrics (`w:` and `W:`); not the notes or the other fields                |
| A song with chords (`chordpro`)                                           | Its title, subtitle, artist, composer, lyricist and lyrics; not the chords, tabs, comments and names of verses |
| Any other code block                                                      | Everything in it                                                                                               |
| Pictures and HTML                                                         | Nothing                                                                                                        |
| The lines between `---` at the start, and a last line of nothing but tags | Nothing                                                                                                        |

Syllables divided for singing are one word: `auf-ge-gan-gen` in the lyrics of a score counts as "aufgegangen". For scores and songs, these are the same words the search finds a note by.

## Pictures

There are three ways to put a picture into a note:

- paste it (⌘V), for example a screenshot or a picture copied from another app;
- drop it onto the note, from Finder or another app;
- tap **Insert** and pick one or more pictures; on the iPhone from your photos, the camera or the Files app.

The picture goes where the cursor is. Schnipsle shows it in the note, and on the line with the cursor you see its Markdown in front of it, which you can change: the text in square brackets describes the picture, for VoiceOver and for exports. **Quick Look**, in the corner of a picture when the pointer is on it (always on the iPhone), shows it large in the system's viewer.

This is a picture made for this manual:

![The lake in the morning](../../attachments/82/826812b6f31983eb0222c945957536e05d68d44018d5f87701131ecb799afec4.png)

### Where pictures are kept

Schnipsle copies each picture into the folder `attachments` of the vault and names the copy after its content, such as `attachments/82/8268…ec4.png`; a file beside it notes the picture's original name. The same picture pasted twice, or into two notes, is kept once. The note links to the copy with a path from the note's own file (`../attachments/…`), so the note shows it in any Markdown editor that opens the vault.

Removing a picture from a note removes only the link. The picture stays in `attachments`, as an earlier version of the note in its history, or another note, may still show it.

Pictures that are next to a note in the folder `notes`, linked by a path from the note, are shown too, for example in notes imported from another app.

### Other files

Drop a recording, a spreadsheet or any other file onto a note, or pick it with **Insert**, and Schnipsle keeps it in `attachments` as well, with a link to it in the note: `[budget.numbers](../attachments/…)`. On the Mac, ⌘-click on the link opens the file in the app it belongs to.

A file of plain text, such as a `.txt` or `.md` file or a program's source, can go into the note as its text instead. Schnipsle asks: **Insert Text** puts the text where the cursor is, **Attach as Link** keeps the file and links it, as above. Text and Markdown go in as they are; other text, such as `main.c`, goes into a code block named after its language, so that it stays as it was written. Text files larger than a megabyte are always linked.

### PDFs in a note

Paste or drop a PDF onto a note, and Schnipsle keeps it in `attachments` like a picture and shows it in the note, linked like a picture with an exclamation mark in front: `![Invoice March](../attachments/…pdf)`. You see its first page with its name and the number of pages. **All pages** shows every page, one below the other, and **First page only** goes back to the first. **Quick Look** shows the PDF in the system's viewer, where you can read it large, search its text and share it; on the Mac it can open the PDF in Preview from there. Without the exclamation mark the PDF stays a link, `[Invoice March](../attachments/…pdf)`, which ⌘-click opens on the Mac.

The Mac and the iPhone draw the pages themselves; the PDF stays as it is, and the text of its pages cannot be selected in the note. Search finds the PDF's text, though: see [Query language](query-language.md). A PDF that is only in iCloud shows its name with **Download**, and its pages once it is on the device. One protected by a password shows its name, and Quick Look asks for the password.

A PDF export, a printout and an EPUB can hold all pages of the PDFs your notes show; see [Export](export.md).

Pictures in HEIC, the format of the iPhone's camera, are kept as they are. Exports turn them into JPEG, as most programs other than Apple's cannot show HEIC. See [Export](export.md).

## Trying it out

[Example: A walk by the lake](example-a-walk-by-the-lake.md) is a note with a picture and tags. Change it as you like: it is your copy of the manual.

#schnipsle_manual
