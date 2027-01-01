---
id: 01M8EAJZW0RG5YX4GV23M7X05W
created: 2026-11-27T23:00:00+01:00
modified: 2026-12-31T16:35:00+01:00
---

# Export

An export turns notes into documents for people who do not use Schnipsle: a web page, a PDF to print or send, a file for a word processor, or an e-book. The notes themselves stay as they are. A Schnipsle archive, below, is different: it keeps the notes as they are, as a backup or to take them to another vault.

## Starting an export

- **On the Mac:** **File › Export…**.
- **On the iPhone:** **Export** in the bar under a note exports that note; **Export** above the list exports the notes the list shows.

The dialog first asks which notes: the open note, or all notes in the list. The list can show a tag folder, a smart folder or a search, so to export all your recipes, pick their tag folder first. Notes in the trash are left out.

The open note is saved before it is exported.

## A note as a book

A note that links to other notes can be exported as a book: the note is the title page, followed by a table of contents and the notes it links to, in the order of their links. In the dialog, choose **This note as a book**, which says how many notes the book holds. This manual's title page, [Schnipsle manual](schnipsle-manual.md), is such a note: export it as a book, and the whole manual becomes one document to print, or an e-book.

- **The title page** shows the note centred, on a page of its own without a page number. Lines and list items that hold nothing but links to the book's notes are left out, as the table of contents takes their place, and so is a heading that held nothing else. The rest stays, such as a subtitle, a picture, the author or a date.
- **The order** is that of the links: each note comes once, where it is first linked. Links inside the notes add no notes to the book, and links to the web or to attachments are not part of it.
- **The table of contents** always follows the title page, and the pages are numbered.
- **One file per note** names the files in the order of the book: `00 Schnipsle manual`, `01 Getting started`, and so on.
- **Left out** are links to notes in the trash, to notes that are not there, and to a title that several notes have. The report names them.

Any note can be a book; nothing marks it as one. A tag such as `#book` keeps your book notes together in a tag folder, as this manual's title page shows.

### Collecting the notes

You need not type the links. Let the list show the notes for the book: a tag folder, a smart folder or a search, sorted as you like. Then choose **File › Make a Book…** on the Mac, or **Book…** above the list on every device.

- **A new book** is a note with the title you give it, a link to every note in the list, in the list's order, and the tag `#book`. It does not get the tag of the notes it links to, so it does not turn up among them.
- **Add to a book** adds the notes a book does not link to yet, after the last one in its list. The dialog says how many that are. What the book has already stays as it is, in your order. Use it again when more notes get the tag: a book does not do that by itself. It offers the notes with the tag `#book`.

The notes themselves are not changed. The links lead to their files, so they keep working when a note gets another title; the book's text shows the title from the day of collecting, and the export the title the note has now.

### Arranging the book

To put the notes in order, open the book note and choose **Arrange…** under it, or **Edit › Arrange…** on the Mac. The links are shown as a list: drag one by its ≡ to where it belongs, and choose **Done**. **Undo** takes all of it back in one step, and **Cancel** changes nothing.

- **Parts:** write headings into the book note, such as `## Part 1`. They show up in the list, and you can drag links under them, also under a heading that has none yet. The headings themselves stay where they are.
- **What moves** are list items that hold nothing but links to notes, with everything nested under them. Other text stays where it is.
- **With the keyboard,** go to a ≡ with **Tab** and move the link with **↑** and **↓**.

**Arrange…** is there for every note with at least two such links, not only for books. For a single line you do not need it: on the Mac, or with a keyboard on an iPad, **⌥↑** and **⌥↓** move the line with the cursor.

## Formats

| Format                  | Good for                                                                |
| ----------------------- | ----------------------------------------------------------------------- |
| HTML                    | a web page, to open in any browser or put on a website                  |
| PDF                     | printing and sending; looks the same everywhere                         |
| OpenDocument text (ODT) | editing further in LibreOffice, Pages or Word                           |
| Word (DOCX)             | editing further in Word; Mac only, needs Pandoc                         |
| EPUB                    | reading as an e-book in Books or on an e-reader; Mac only, needs Pandoc |

Word and EPUB are made by Pandoc, a free program that Schnipsle uses if it is on your Mac; it is not part of Schnipsle. Install it, for example with Homebrew (`brew install pandoc`), and the two formats appear in the dialog. [Settings](settings.md) shows which Pandoc is used, and lets you choose another.

ODT, Word and EPUB name the free Noto fonts, Noto Sans for the text and Noto Sans Mono for code, but do not carry them. Where they are not installed, the program that opens the file shows a font of its own; to see the documents as meant, install Noto Sans and Noto Sans Mono from Google Fonts. PDF carries the fonts it uses.

## A Schnipsle archive

A Schnipsle archive holds no documents but the notes themselves: their files as they are, with the attachments they link to, in one zip file. Keep one as a backup of your vault, or take notes to another vault with it. Choose **Schnipsle archive** as the format.

- **What goes in:** the open note, the notes in the list, or **the whole vault**, which this format offers as a third choice. The whole vault is every file in it: notes, attachments, smart folders, settings and the logs of imports, but no hidden files.
- **With the history:** the earlier versions of the notes ([History and trash](history-and-trash.md)), and the attachments they link to. On for the whole vault, off for notes.
- **With the trash:** for the whole vault, and on.
- **The name** is what you chose and the day, such as `My Notes 2026-12-08.zip`. The zip holds one folder of that name.
- **Unpacked**, that folder is a vault, which **Open Vault…** opens ([Vaults and files](vaults-and-files.md)). It gets an identity of its own, so it is never taken for the vault it came from.
- **Files only in iCloud** are downloaded first, and the dialog says how many it waits for. If iCloud does not deliver them, the archive is not written, and the dialog names them: an archive never leaves a file out without saying so.
- **Links** to notes and files the archive does not hold stay as written. The report lists them.

To bring the notes into another vault, or back into this one, import the archive on the Mac: **File › Import…**, from **Schnipsle archive** ([Import](import.md)). Notes the vault has already are recognised, and nothing there is replaced unless it is an earlier version of the archive's.

## Choices

- **Files:** several notes go into **one document**, each note on a new page (in EPUB, a new chapter), or into **one file per note**, in a folder or a zip archive. Links between the notes lead from file to file where the format allows; in PDF they become plain text, and the report says so. HTML can take copies of the notes' attachments along.
- **Page size:** A4 or Letter, for PDF, ODT and Word.
- **Start with a table of contents:** lists the notes at the start of one document, each with the page it starts on and a link to it. It turns on page numbers.
- **Page numbers:** for PDF, ODT and Word.
- **Pages of attached PDFs:** for PDF, EPUB and printing, if a note shows a PDF; on at first. See “PDFs in an export” below.
- **Keep the line of tags at the end of a note:** without it, the last line of tags is left out, as it is meant for Schnipsle, not for readers.
- **Add the ABC source under each score:** for musicians who want the notation as text, too.

## Saving or sharing

- **Export…** (on the Mac) asks where to save. An export into the vault is refused, so it does not turn up among your notes.
- **Share…** sends the export without saving it first: by Mail or Messages, by AirDrop, to another app, or, on the iPhone, into the Files app or to a printer.

A file whose name is taken in the folder gets a number. Nothing is ever replaced.

## What the export shows

The documents show your notes as Schnipsle shows them:

- headings, lists, tasks (as ☐ and ☑), tables, quotes, code and footnotes;
- pictures, inside the file; pictures in HEIC, HEIF or TIFF are turned into JPEG or PNG, which other programs can show, and in Word and ODT, photos taken on their side are turned upright;
- scores engraved, and song sheets with the chords over the lyrics, transposed as the note says ([Music](music.md));
- the note's title and dates in the document's properties.

The front matter is left out. Formulas are shown as written, as code.

## PDFs in an export

A note can show a PDF ([Notes and pictures](notes-and-pictures.md)). What becomes of it depends on the format:

- **PDF and printing:** the pages of the PDF follow the note, as they are, so their text can still be selected and searched. Where the note shows the PDF there is its name and page count, a link to the first of its pages. They count for the page numbers, but show no number of their own.
- **EPUB:** the pages follow the note as pictures. Their text cannot be selected or made larger, but VoiceOver can read it if the PDF has any.
- **HTML with copies of attachments:** the first page as a picture; click it to open the PDF.
- **A single HTML file, ODT and Word:** the first page as a picture, with the name and page count.

Turn off **Pages of attached PDFs** to get only the first page as a picture in PDF, EPUB and print too, for example when a note shows a long manual you do not want to print. A PDF that a note only links to, without the exclamation mark, is not added.

Some PDFs cannot be added: those that need a password, damaged ones, and those that would bring one document over 1 GB of PDFs, or 200 MB on the iPhone and iPad. The report names them and why. PDFs only in iCloud are downloaded first; if one does not arrive, the export goes on without it, and the report says so.

Some PDFs open without a password but forbid copying. Of those, a PDF file or an EPUB gets only the first page, as anyone could copy the pages from there. A printout gets all pages if the PDF allows printing.

Web links in the PDF still work, and what was filled into a form is shown. Links from page to page inside the PDF, bookmarks and scripts are left out.

## The report

After an export, Schnipsle lists what is different in the export from the notes, each with the note it is in, which a click opens:

- a picture that was not found, of which the description is shown instead;
- a picture on the web, shown as a link (except in HTML);
- an attachment that is not a picture, of which only its link's text is in the document, except in HTML with copies of attachments;
- a PDF of which only the first page or the name is in the document, and why;
- a link to a note that is not in the export, which becomes plain text;
- a link of a book note that the book leaves out, and why;
- a score that could not be engraved, which is shown as its ABC source.

After an archive, the report says how many notes it holds and how large it is, and lists the links that lead to what it does not hold.

On the Mac, **Show in Finder** shows the export. The report can share it, too.

## Printing

- **On the Mac:** **File › Print…** (⌘P).
- **On the iPhone:** **Print…** in the export dialog, beside **Export**.

Printing asks the same as an export: which notes (also a note as a book), the page size, page numbers, a table of contents for several notes, the line of tags and the ABC source. It makes the same pages as a PDF export and hands them to the system's print panel, where you choose the printer, the number of copies and the pages, and see a preview. If the printer's paper is smaller than the page size, the pages are scaled down to fit.

Nothing is saved: the PDF made for printing goes away with the next export or print. If something in the print is different from the notes, such as a picture that was not found, Schnipsle lists it afterwards, as after an export.

#schnipsle_manual
