# ADR-0071: Attached PDFs in exports

- Status: Accepted
- Date: 2026-12-31 (proposed 2026-12-30)
- Deciders: Willi Kraml
- Related: F-19, F-21, N-02, ADR-0021 (rule 6), ADR-0022, ADR-0024, ADR-0029, ADR-0037, ADR-0049, ADR-0050, ADR-0052, ADR-0059, ADR-0061, ADR-0062 (rule 7), format.md §5.5

## Context

A note shows a PDF linked with the image syntax: its first page with the page count, all pages on request (ADR-0062). An export does not. ADR-0021 rule 6 treats the PDF as any other attachment: a folder or zip export copies it and links to it, every other export keeps only the link's text and reports that the attachment is not included. A book of notes with invoices or scores as PDFs is therefore a book without them.

ADR-0062 rule 7 says that in a PDF the attached PDF's pages follow the note, added with `lopdf`, and leaves open what each format gets.

Tried on 2026-12-30, on the Mac, with a small program outside the repository. It put the pages of sample PDFs after the first page of a document printed by our own print path:

- **`lopdf`, as an incremental update.** Seven samples were read and inserted, among them a manual of 65 pages, Arabic text, rotated and cropped pages, and a scan of 100 pages and 287 MiB. The first 25 pages of each were compared with their source in PDFKit: drawn the same to the pixel, with the same text. The printed document's dates stayed. The 65 pages took 11 ms.
- **PDFKit** (`insertPage:atIndex:`) as the alternative. Slower (288 ms for the 65 pages, 7 MiB in place of 0.6), the text of many compared pages differed from the source, some pages were drawn differently, and the document got new dates, against ADR-0024. It opened no file that `lopdf` could not read.
- **Memory.** `lopdf` holds whole files. If objects are moved and not copied, the peak is about the size of all attached PDFs of the document plus the largest one: 566 MiB for one scan of 280 MiB, 1.1 GiB for three.
- **Where a note ends.** The print path does not say on which page a note ends. A link at the end of the note survives printing on the Mac, with its page. On the iPhone, whose print path loses links, ADR-0037 already finds their texts.

Not tried: the iPhone, and PDFs with filled-in forms or comments.

## Decision

**A PDF export puts the pages of the PDFs a note shows after that note, as they are. An EPUB gets them as pictures. Every other export shows what the note shows: the first page as a picture.**

1. **Which PDFs:** those the note shows (format.md §5.5). A plain link to a PDF stays as ADR-0021 rule 6 says.
2. **PDF, with the pages:**
   - The pages follow the last page of their note, in the order the note shows the PDFs. A PDF shown twice in a note comes once; one shown in two notes comes after each.
   - They are the PDF's own pages, not pictures: their size, turn and crop stay, and their text can be selected and searched.
   - Where the note shows the PDF, the export has a line with its name and page count, which links to its first page. A small line at the end of the note names the PDFs that follow.
   - One document, a book and one file per note all work this way.
3. **A choice:** "Pages of attached PDFs", for PDF, printing and EPUB, on at first and remembered like the others. The dialog shows it only if one of the notes shows a PDF. Off, these exports show the first page as a picture, as the other formats do.
4. **Page numbers and contents** (ADR-0029): the added pages count, so the numbers after them and those in the table of contents are right. No number is drawn on them, as there may be no room for one. The table of contents lists notes only, as before.
5. **EPUB, with the pages** (asked for by the owner on 2026-12-31): all pages as pictures after the note, in the order of rule 2, each no larger than the screen. Where the note shows the PDF, there is a line with its name and page count, linked to its first page. The text of a page, if it has any, is its picture's description, for screen readers. The PDF is not turned into flowing text: it does not say what a paragraph, a heading or a table is, and a scan has no text at all.
6. **The other formats** show the first page as a picture, no wider than the text, with the name and the page count under it:
   - HTML in a folder or zip: the picture opens the PDF, which is copied as before.
   - A single HTML file, ODT, DOCX, and an EPUB without the pages: the picture only. The report says that the other pages are not included, if there are any.
7. **What comes along from an attached PDF's page** in a PDF export: what is drawn on it, including filled-in form fields and comments with an appearance of their own, and links to the web. Scripts, actions, attached files, bookmarks and links inside the PDF stay behind. A digital signature stays visible but is no longer valid.
8. **PDFs whose pages are not added.** The note then shows the first page as in rule 6, or the name if it cannot be drawn, and the report says why:
   - it needs a password;
   - its protection does not allow the use, even if it opens without a password: a PDF export and an EPUB need the permission to copy and to assemble pages, a printout that to print in full quality (the owner's decision of 2026-12-31, after trying it). Such permissions are only a note in the file, which programs are expected to follow; the pages would lose it in an export, where anyone could copy them;
   - it is damaged, so that it cannot be read;
   - the attached PDFs of one document are larger than 1 GB together on the Mac, or 200 MB on the iPhone and iPad. The PDFs up to there are added. The two limits are first values, to be checked on a real iPhone.
9. **Files only in iCloud** (ADR-0050) are downloaded first, as for an archive (ADR-0061 rule 5), and the dialog shows how many are left. Unlike an archive, the export goes on without a PDF that does not arrive, and the report names it.
10. **How:**
   - `schnipsle-export` inserts the pages with `lopdf` as an incremental update, as page numbers and links are, so the bytes of the print path stay as they are.
   - The line at the end of the note is a link that marks the page. If the mark is not found, the pages go to the end of the document, and the report says so.
   - Pages as pictures come from ADR-0062's drawing, called directly on Apple's platforms, as pictures are converted (ADR-0027). Without a renderer (tests, other platforms) the name stays, as today.
   - If inserting fails, the export is written without the pages and the report says so.

11. **Built** 2026-12-31. The pictures are 1600 pixels wide, like a page at about 200 dots per inch: 20 pages of a scan (9.8 MB as a PDF) made an EPUB of 10.1 MB, and 46 pages of text one of 13.9 MB.

## Options considered

| Option | Pros | Cons |
| --- | --- | --- |
| **The PDF's own pages after the note, a first page as picture elsewhere** (chosen) | A complete book; text stays text and scans keep their quality; the note reads on without a break; other formats look like the note and stay small | The pages are not where the note mentions them; other formats lack the further pages |
| All pages as pictures in the text, in every format | The same everywhere; pages where the note shows them | Large files (a scanned page is about 0.8 MB, so 100 pages are 80 MB in an ODT); text can no longer be selected or searched; blurred when enlarged |
| The PDF as a file inside the exported PDF | Small effort; the original is kept | Many viewers hide such files, on the iPhone above all; nothing is printed |
| Pages inserted by PDFKit in place of `lopdf` | The system's own parser | Changed text and dates in the trial; slower; Apple only |
| EPUB: the PDF's text as flowing text | Text size can be changed | Paragraphs, columns and tables are guessed, often wrongly; nothing for scans |
| Leave it as it is | Nothing to build | A book without its invoices or scores |

## Consequences

- Positive:
  - A book or a printout holds everything its notes show.
  - No new dependency, and no change to the vault format.
- Negative:
  - A note that shows a long PDF makes a long export or printout, until the choice is turned off.
  - Pages of different sizes in one PDF. The print panel fits them to the paper (ADR-0059 rule 4).
  - Large scans need memory while the export runs.
  - An EPUB with many pages is large, and a full page is small on a phone.
- Follow-up work, in this order:
  1. The pages in PDF exports and printing, with the choice, the report and the download from iCloud. Tests with rotated, cropped, encrypted and damaged PDFs, forms and comments; read back with PDFKit on the Mac.
  2. The pages as pictures in EPUB, and the first page as a picture in the other formats. The size of the pictures is chosen with a long scan.
  3. The manual (Export, Notes and pictures), and a measurement on a real iPhone for the limit of rule 8.
