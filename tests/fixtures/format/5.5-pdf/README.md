# PDFs shown in a note (format.md §5.5)

`note.md` links to PDFs in every way the rule tells apart. `shown.txt` lists,
in order, the destinations of the images that show a PDF, as a reader gets
them from the Markdown (the `<…>` of an angle-bracket destination removed,
percent-encoding kept). Everything else in the note stays as it is written:
a link to a PDF, a PDF on the web or at an absolute path, a picture,
Obsidian's `![[…]]`, and images in code.

The PDFs themselves are not here: the rule is about the link, and a reader
shows a PDF that is not there as missing. Tested by
`documents::tests::the_format_fixture_lists_the_shown_documents` in
`schnipsle-core`.
