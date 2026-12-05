# ADR-0059: Printing notes

- Status: Proposed
- Date: 2026-12-05
- Deciders: Willi Kraml
- Related: F-06, F-19, ADR-0021, ADR-0022, ADR-0029, ADR-0037, ADR-0049, `docs/design/next-features.md` §2

## Context

People who tried the app asked for printing. Today a note is printed by exporting it to PDF and printing that file, or on the iPhone through Print in the share sheet of an export: three or four steps, with the PDF left behind.

Every PDF export already goes through the platform's print path:

- the web view prints the exported HTML on the Mac (ADR-0022), and `UIPrintPageRenderer` does so on iOS (ADR-0037);
- `lopdf` then adds the links, page numbers and table of contents (ADR-0029);
- a book note prints its notes after its title page (ADR-0049).

The questions are where Print sits, which pages it prints, and which paper size wins.

## Decision

**Print makes the PDF exactly as the PDF export makes it, and hands that file to the system's print panel. It is the export dialog in a print mode.**

1. **Where:**
   - **Mac:** File › Print… (⌘P) opens the export dialog as "Print notes".
   - **iPhone and iPad:** the export dialog, opened by its Export buttons, has a Print… button that turns it into the same print mode.
2. **What it asks:** the same as an export:
   - this note, this note as a book, or the notes in the list;
   - the page size, a table of contents for several notes, page numbers;
   - the line of tags, and the ABC source under scores.

   Format and files are not asked: a print is always one PDF document. The choices are the export's, remembered with them; printing does not change the remembered export format.
3. **How:**
   - The PDF goes into the app's own folder for exports to be shared, which the next export or print empties.
   - **Mac:** a `PDFDocument` print operation runs as a sheet on the window, with the print panel (printer, copies, pages, preview, Save as PDF) and the progress panel.
   - **iPhone and iPad:** `UIPrintInteractionController` (AirPrint) prints the file; on the iPad its panel points at the middle of the window.
4. **Paper:** the page size chosen in the dialog (A4 or Letter), not Page Setup's. The pages are laid out before the panel opens, and the panel cannot lay them out again. If the printer's paper is smaller, the panel scales the pages down to fit; it never enlarges them.
5. **After the panel:**
   - If the PDF has something that is different from the notes (a picture not found, a score shown as source), the dialog shows the report, as an export does, saying whether it printed.
   - Otherwise the dialog closes.
   - Warnings about links are left out, as paper has none.
6. **Nothing of our own beyond that:** no print preview of the app's own, as both panels have one, and no Page Setup item.

## Options considered

| Option | Pros | Cons |
| --- | --- | --- |
| The PDF of the export, printed by the system (chosen) | The same pages as the PDF export, with page numbers, contents and books; one path to keep right; the system's panel on both platforms | The paper size is chosen before the panel, which only scales |
| Printing the web view directly | The panel's paper size lays out the pages | No page numbers, contents or book (they are added to the PDF afterwards); a second layout to keep in step; on iOS a second print path |
| Page Setup's paper size on the Mac | Follows the system's setting | Unknown sizes beside A4 and Letter; differs from the iPhone, which has no Page Setup |
| A print dialog of its own | Could be simpler | The same choices twice, kept in step by hand |
| Print only through the share sheet on iOS | Already there | Three steps, hidden behind Export and Share |

## Consequences

- Positive: a note, a list or a book prints in two steps on the Mac and three on the iPhone, with the same pages as its PDF. Nothing is left behind in the vault or in Downloads.
- Negative: printing on paper other than A4 or Letter scales the pages. The dialog's Export buttons on the iPhone have one more button beside them.
- Follow-up work: the manual's export page gets a section on printing, and the keyboard page gets ⌘P.
