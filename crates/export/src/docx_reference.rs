// SPDX-License-Identifier: Apache-2.0
//! The reference DOCX given to Pandoc (ADR-0055): Schnipsle's own styles,
//! theme and settings, so that a DOCX holds nothing of Pandoc's default
//! reference document, which is under the GPL. Pandoc takes any part missing
//! here from its default, so every part it reads is here. The parts are in
//! `docx_reference/`; this module packs them.

use std::io::{self, Cursor, Write as _};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const CONTENT_TYPES: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n",
    "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">",
    "<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>",
    "<Default Extension=\"xml\" ContentType=\"application/xml\"/>",
    "<Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>",
    "<Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/>",
    "<Override PartName=\"/word/settings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml\"/>",
    "<Override PartName=\"/word/numbering.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml\"/>",
    "<Override PartName=\"/word/footnotes.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml\"/>",
    "<Override PartName=\"/word/comments.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml\"/>",
    "<Override PartName=\"/word/fontTable.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.fontTable+xml\"/>",
    "<Override PartName=\"/word/webSettings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.webSettings+xml\"/>",
    "<Override PartName=\"/word/theme/theme1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/>",
    "<Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/>",
    "</Types>\n",
);

const PACKAGE_RELATIONSHIPS: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n",
    "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    "<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>",
    "<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties\" Target=\"docProps/app.xml\"/>",
    "</Relationships>\n",
);

const DOCUMENT_RELATIONSHIPS: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n",
    "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    "<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>",
    "<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings\" Target=\"settings.xml\"/>",
    "<Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering\" Target=\"numbering.xml\"/>",
    "<Relationship Id=\"rId4\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes\" Target=\"footnotes.xml\"/>",
    "<Relationship Id=\"rId5\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments\" Target=\"comments.xml\"/>",
    "<Relationship Id=\"rId6\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/fontTable\" Target=\"fontTable.xml\"/>",
    "<Relationship Id=\"rId7\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/webSettings\" Target=\"webSettings.xml\"/>",
    "<Relationship Id=\"rId8\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme\" Target=\"theme/theme1.xml\"/>",
    "</Relationships>\n",
);

const FOOTNOTE_RELATIONSHIPS: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n",
    "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>\n",
);

/// The styles of the reference document, whose names Pandoc's DOCX writer uses.
pub(crate) const STYLES: &str = include_str!("docx_reference/styles.xml");

/// Every part of the reference document, by its name in the package.
const PARTS: [(&str, &str); 14] = [
    ("[Content_Types].xml", CONTENT_TYPES),
    ("_rels/.rels", PACKAGE_RELATIONSHIPS),
    ("docProps/app.xml", include_str!("docx_reference/app.xml")),
    (
        "word/document.xml",
        include_str!("docx_reference/document.xml"),
    ),
    ("word/_rels/document.xml.rels", DOCUMENT_RELATIONSHIPS),
    ("word/styles.xml", STYLES),
    (
        "word/settings.xml",
        include_str!("docx_reference/settings.xml"),
    ),
    (
        "word/numbering.xml",
        include_str!("docx_reference/numbering.xml"),
    ),
    (
        "word/footnotes.xml",
        include_str!("docx_reference/footnotes.xml"),
    ),
    ("word/_rels/footnotes.xml.rels", FOOTNOTE_RELATIONSHIPS),
    (
        "word/comments.xml",
        include_str!("docx_reference/comments.xml"),
    ),
    (
        "word/fontTable.xml",
        include_str!("docx_reference/fontTable.xml"),
    ),
    (
        "word/webSettings.xml",
        include_str!("docx_reference/webSettings.xml"),
    ),
    (
        "word/theme/theme1.xml",
        include_str!("docx_reference/theme1.xml"),
    ),
];

/// The reference document, as a DOCX file.
///
/// # Errors
/// Writing the package in memory failed.
pub(crate) fn reference_docx() -> io::Result<Vec<u8>> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, text) in PARTS {
        writer.start_file(name, options).map_err(io::Error::other)?;
        writer.write_all(text.as_bytes())?;
    }
    Ok(writer.finish().map_err(io::Error::other)?.into_inner())
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;

    use super::*;

    /// The style names Pandoc's DOCX writer uses, as its manual lists them.
    const PANDOC_STYLES: [&str; 40] = [
        "Normal",
        "Body Text",
        "First Paragraph",
        "Compact",
        "Title",
        "Subtitle",
        "Author",
        "Date",
        "Abstract",
        "Abstract Title",
        "Bibliography",
        "heading 1",
        "heading 2",
        "heading 3",
        "heading 4",
        "heading 5",
        "heading 6",
        "heading 7",
        "heading 8",
        "heading 9",
        "Block Text",
        "Footnote Block Text",
        "Source Code",
        "footnote text",
        "Definition Term",
        "Definition",
        "caption",
        "Table Caption",
        "Image Caption",
        "Figure",
        "Captioned Figure",
        "TOC Heading",
        "Default Paragraph Font",
        "Body Text Char",
        "Verbatim Char",
        "footnote reference",
        "Hyperlink",
        "Section Number",
        "Table",
        "Normal Table",
    ];

    fn values<'x>(xml: &'x str, attribute: &str) -> Vec<&'x str> {
        let open = format!("{attribute}=\"");
        xml.split(&open)
            .skip(1)
            .map(|rest| &rest[..rest.find('"').unwrap()])
            .collect()
    }

    #[test]
    fn every_style_pandoc_uses_is_defined() {
        let names = values(STYLES, "<w:name w:val");
        for name in PANDOC_STYLES {
            assert!(names.contains(&name), "{name}");
        }
    }

    #[test]
    fn every_style_named_by_another_is_defined() {
        let ids = values(STYLES, "w:styleId");
        for attribute in ["<w:basedOn w:val", "<w:next w:val", "<w:link w:val"] {
            for id in values(STYLES, attribute) {
                assert!(ids.contains(&id), "{attribute} {id}");
            }
        }
    }

    #[test]
    fn the_fonts_are_noto() {
        let fonts: Vec<_> = values(STYLES, "w:ascii");
        assert!(!fonts.is_empty());
        assert!(
            fonts
                .iter()
                .all(|f| *f == "Noto Sans" || *f == "Noto Sans Mono"),
            "{fonts:?}"
        );
    }

    #[test]
    fn the_package_holds_every_part_and_is_the_same_each_time() {
        let bytes = reference_docx().unwrap();
        assert_eq!(bytes, reference_docx().unwrap());
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        assert_eq!(zip.len(), PARTS.len());
        for (name, text) in PARTS {
            let mut read = String::new();
            zip.by_name(name)
                .unwrap()
                .read_to_string(&mut read)
                .unwrap();
            assert_eq!(read, text, "{name}");
        }
    }
}
