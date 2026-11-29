# ADR-0055: DOCX and EPUB from our own reference files, naming the Noto fonts

- Status: Accepted
- Date: 2026-11-29
- Deciders: Willi Kraml
- Related: F-13, ADR-0005, ADR-0010, ADR-0021, ADR-0025, ADR-0054, `docs/design/pandoc-licence.md`

## Context

The licence check of Pandoc (ADR-0005, `docs/design/pandoc-licence.md`) found that Schnipsle itself is not concerned by Pandoc's GPL, but the documents it exports through Pandoc are. Pandoc's default reference DOCX and its default EPUB style sheet are under the GPL, version 2, with no permissive alternative (unlike its templates, which are also under BSD 3-clause). Every DOCX and EPUB that Pandoc writes with its defaults carries parts of them, so a user who passes such a document on passes on GPL material. The owner chose to play it safe: Schnipsle gives Pandoc reference files of its own.

Trying Pandoc 3.12.1 on 2026-11-29 with a reference DOCX that held only `styles.xml`:

- Pandoc kept our styles and added none of its own, apart from the styles of code highlighting, which it makes from its highlighting theme. Styles that the document uses but ours lacks (`Heading1`, `BodyText`, `Hyperlink`, …) were left undefined, so Word shows them as plain text.
- Every part missing from ours, Pandoc took from its own default reference DOCX. `word/theme/theme1.xml`, `word/fontTable.xml`, `word/webSettings.xml` and `docProps/app.xml` were byte for byte those of its default. `settings.xml` was taken from ours once ours had one.
- With `--css`, the EPUB's style sheet is ours alone; Pandoc's `epub.css` is left out.
- `--no-highlight` (from Pandoc 3.8 `--syntax-highlighting=none`) leaves out the highlighting styles.

The fonts named so far are Pandoc's choice in DOCX (Aptos, Consolas, which only Microsoft Office brings), Arial and Courier New in ODT and in song sheets, and none in EPUB. The owner chose fonts with a free licence instead, named but not embedded.

## Decision

**Schnipsle passes Pandoc a reference DOCX and an EPUB style sheet of its own, written from scratch under Apache-2.0, and the documents name the Noto fonts.**

1. **The reference DOCX** is made by `schnipsle-export` itself, never derived from Pandoc's `reference.docx`, and passed with `--reference-doc`. It holds every part that Pandoc otherwise takes from its default: `styles.xml`, `settings.xml`, `numbering.xml`, `footnotes.xml`, `comments.xml`, `theme/theme1.xml`, `fontTable.xml`, `webSettings.xml` and `docProps/app.xml`, with their relationships. Its `styles.xml` defines every style Pandoc's DOCX writer uses, as Pandoc's manual lists them (paragraphs: Normal, Body Text, First Paragraph, Compact, Title, Subtitle, Author, Date, Abstract, Heading 1 to 9, Block Text, Source Code, Footnote Text, Definition Term, Definition, Caption, Table Caption, Image Caption, Figure, Captioned Figure, TOC Heading; characters: Default Paragraph Font, Verbatim Char, Footnote Reference, Hyperlink, Section Number; the table style Table), looking as the note does in ODT and PDF.
2. **Code is not highlighted** in DOCX and EPUB, as in the other formats: `--syntax-highlighting=none` for Pandoc 3.8 and later, `--no-highlight` before, by the version Pandoc reports.
3. **The EPUB style sheet** is Schnipsle's, passed with `--css`; the styles now included in the header (`EPUB_STYLE`, the title page, song sheets) move into it.
4. **Fonts are named, never embedded**: Noto Sans for text and headings, Noto Sans Mono for code and song sheets, both under the SIL Open Font License 1.1. Noto Serif is kept for the serif choice the roadmap has for later. DOCX names them in its styles and font table; a computer without them shows a font of its own choice. EPUB names them with fallbacks (`"Noto Sans", system-ui, sans-serif`; `"Noto Sans Mono", ui-monospace, monospace`). ODT, written by Schnipsle itself, names the same fonts in place of Arial and Courier New, so a note looks alike in every format (ADR-0025). PDF on the Mac keeps the Mac's own fonts, which it embeds (ADR-0022).
5. **A test guards it.** The CI job that runs Pandoc (ADR-0025) exports a sample note to DOCX and EPUB and fails if any part of the DOCX is byte for byte a part of `pandoc --print-default-data-file reference.docx`, if its `styles.xml` leaves a style undefined that its `document.xml` uses, or if the EPUB holds Pandoc's `epub.css`. Pandoc's files are read only by the test, never stored in the repository.
6. Pandoc's templates, also under BSD 3-clause, stay in use.

## Options considered

| Option | Pros | Cons |
| --- | --- | --- |
| Our own reference files (chosen) | No GPL material of Pandoc's in exported documents but templates with a BSD licence; we choose the fonts and styles | A reference DOCX to write and keep complete; a test against Pandoc's defaults |
| Ask Pandoc's author to widen the licence | Little work | Answer uncertain and slow; the documents stay as they are meanwhile |
| Say so in the manual | No code | Users get GPL duties in the formats meant for sharing |
| Fonts embedded | Documents look the same everywhere | The app and every document grow by megabytes; the owner chose naming |
| Arial, Times New Roman, Courier New | On nearly every computer | Not freely licensed; the owner chose fonts under a free licence |

## Consequences

- Positive: exported DOCX and EPUB carry nothing of Pandoc's under the GPL alone; users can pass them on without GPL duties.
- Positive: DOCX no longer names Office-only fonts; every format names the same free fonts.
- Negative: where Noto is not installed, which is most Macs and PCs, Word, LibreOffice and e-readers fall back to a font of their own; documents look alike in structure, not always in type.
- Negative: a new Pandoc version that uses a new style or part needs it added to our reference; the test shows it.
- Follow-up work: the export's golden files (DOCX, ODT, EPUB) change; the manual's Export part says which fonts are named; the roadmap's "Fonts, for later" names Noto; `docs/design/pandoc-licence.md` records this as the answer to its point 4.
