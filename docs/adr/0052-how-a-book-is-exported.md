# ADR-0052: How a book is exported: its contents always, and headings left empty go

- Status: Accepted
- Date: 2026-11-28
- Deciders: Willi Kraml
- Related: F-06, ADR-0021, ADR-0029, ADR-0049

## Context

ADR-0049 decided what an export "as a book" is. Building it on 2026-11-28 showed two questions it left open:

1. Rule 4 leaves the paragraphs and list items that hold nothing but links to notes of the book out of the title page. A book note is usually written as headings, each over such a list, as the manual's "Schnipsle manual" is ("Writing", "Finding", …). With only rule 4, the title page keeps those headings, one under the other, with nothing between them.
2. Rule 5 says the table of contents is "as ADR-0029", where it is a choice of the dialog. But the decision itself, and rule 4 ("the table of contents takes their place"), have the contents come after the title page in every book.

## Decision

**A book always has its table of contents, and a heading of the title page that held nothing but what rule 4 leaves out goes too.**

1. **Contents.** One document of a book always starts, after the title page, with the table of contents of its notes, and so its pages are numbered (ADR-0029 rule 2). The dialog shows the choice ticked and fixed while "as a book" is chosen. Files per note have none, as before. A book whose links all lead nowhere is its title page alone, as a note.
2. **Headings.** A heading of the title page goes when everything under it, up to the next heading of its level or higher, went by rule 4, or by this rule for a heading below it. A heading with nothing under it in the note stays: that was written so. The first block of the note, which gives the title, always stays.
3. **Lists** left on the title page are centred like its other lines, their bullets or numbers next to the text.
4. **How each format does it** (ADR-0049 rule 7), for the record:
   - HTML and PDF: the title page is a `section` of the class `title-page`; in print it is a page of its own whose text starts a third down the paper, and the PDF's page 1 gets no number.
   - ODT: the title page has a master page of its own, without a footer and with a top margin of a third of the paper.
   - DOCX: Pandoc's `custom-style` names (Book Title, Book Subtitle, Book Text) for the lines of the title page, centred by the styles set in the finished package, room above them, and `w:titlePg` so the first page shows no number.
   - EPUB: the title page is a section of the class `title-page`, Pandoc is told to make no title page of its own, and the contents are a chapter written by the export, as Pandoc's would come before the title page.
   - The title page's lines are found with Pandoc's fenced divs, read only for a book.
5. **Report.** A link of the book note to a note in the trash, to a note that is not there or to a title several notes have is reported once, with why (`bookNoteInTrash`, `bookNoteNotThere`, `bookTitleNotUnique`), in place of the "not in this export" that the link would get otherwise.

## Options considered

| Option | Pros | Cons |
| --- | --- | --- |
| Headings left empty go (chosen) | A book note written as headings over lists prints as a clean title page | One more rule about what the title page leaves out |
| Only rule 4 | Fewer rules | The manual's title page would list six headings with nothing under them |
| Contents always for a book (chosen) | What ADR-0049's decision says; a title page without its lists needs the contents | One choice of the dialog is fixed while exporting a book |
| Contents by choice, as ADR-0029 | One rule for all exports | A book without contents has lost its lists from the title page and has nothing in their place |

## Consequences

- Positive: the manual and any book note written the same way export as a title page, contents and chapters without changes to the note.
- Negative: a heading over a list of links cannot be kept on the title page, short of adding a word under it.
- Follow-up work: none.
