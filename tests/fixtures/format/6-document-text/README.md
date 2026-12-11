# The text of attachments (format.md §6)

A vault with two PDFs, as ADR-0063 stores their text:

- `attachments/d7/d772….pdf` is an invoice with text on two pages. Its text
  file `d772….pdf.txt` is what PDFKit gives for it (`PDFPage.string` of each
  page), the pages separated by a form feed (U+000C): UTF-8 without a byte
  order mark, NFC, lines ending in LF, no line ending after the last page.
- `attachments/32/32b4….pdf` is a drawing without any text, so it has no text
  file: a writer never writes an empty one.

Both have their `.yaml` sidecar with the original name.

Three notes link to them:

- `notes/rechnung-huber.md` shows the invoice (`![…](….pdf)`, §5.5);
- `notes/steuer/belege-2026.md` links to it with a plain link, from a folder
  below `notes/`;
- `notes/skizze.md` shows the drawing.

`searches.yaml` lists what a search finds once the text files are indexed: a
note is found by the text of the attachments it links to, shown or not, as
well as by its own text. The drawing adds nothing to its note's search.

The fixture is checked against the rules of §6 by
`documents::tests::the_text_fixture_follows_the_format` in `schnipsle-core`,
which also checks `searches.yaml` against the notes and the text files.
