# The reference DOCX given to Pandoc (ADR-0055)

Schnipsle's own reference document for Pandoc's DOCX writer, written from
scratch for Schnipsle under Apache-2.0 and never derived from Pandoc's
`reference.docx`, which is under the GPL. `docx_reference.rs` packs these parts
into the file passed with `--reference-doc`. Pandoc takes every part it needs
that is missing here from its own default, so every part it reads is here; the
test `pandoc_uses_none_of_its_default_files` in `tests/pandoc.rs` checks it.

The look follows `../odt_styles.xml`: Noto Sans 11 pt, Noto Sans Mono for
code, headings 18, 15 and 13 pt in bold.
