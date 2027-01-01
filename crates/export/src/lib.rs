// SPDX-License-Identifier: Apache-2.0
//! Exporters: built-in HTML, PDF and ODT on all platforms, optional Pandoc on desktop.
//!
//! Design: [ADR-0010](../../docs/adr/0010-export-engines.md) for the engines,
//! [ADR-0021](../../docs/adr/0021-what-an-exported-note-looks-like.md) for what
//! an exported note contains. The rules live in `document`, which turns a note
//! into a syntax tree every format can write: [`HtmlExporter`] writes HTML,
//! [`PdfExporter`] has that HTML printed, [`OdtExporter`] writes ODT, and
//! [`PandocExporter`] has Markdown converted to DOCX and EPUB.
//!
//! The Schnipsle archive ([ADR-0061](../../docs/adr/0061-the-schnipsle-archive.md))
//! is no converted document but the vault's own files in a zip:
//! [`plan_archive`] and [`write_archive`].

mod anchors;
mod archive;
mod attached;
mod document;
mod docx_package;
mod docx_reference;
mod html;
mod music;
mod odt;
mod odt_content;
mod output;
mod pandoc;
mod pdf;
mod pdf_dates;
mod pdf_drawn;
mod pdf_insert;
mod pdf_links;
mod pdf_pages;
mod raw_html;
mod songs;
mod zipped;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use schnipsle_core::documents::shown_documents;
use schnipsle_core::vault::{Result, Vault, not_downloaded};
use serde::{Deserialize, Serialize};

pub use anchors::{Anchor, AnchorKind, Line, Place};
pub use archive::{ArchiveInput, ArchivePlan, ArchiveReport, plan_archive, write_archive};
pub use html::HtmlExporter;
pub use music::{Score, ScoreBlock};
pub use odt::OdtExporter;
pub use output::{check_target, share_target, suggested_archive_name, suggested_file_name};
pub use pandoc::{ConversionJob, Converted, Converter, JobPicture, Pandoc, PandocExporter};
pub use pdf::{PdfExporter, PrintJob, Printer};

/// A format an [`Exporter`] writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    /// HTML with its own style sheet.
    Html,
    /// PDF, printed from that HTML.
    Pdf,
    /// `OpenDocument` text.
    Odt,
    /// Word, through Pandoc.
    Docx,
    /// An e-book, through Pandoc.
    Epub,
}

impl Format {
    /// The extension of a file in this format.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Html => "html",
            Self::Pdf => "pdf",
            Self::Odt => "odt",
            Self::Docx => "docx",
            Self::Epub => "epub",
        }
    }
}

/// What to export (ADR-0021 rule 3).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Input {
    /// The notes by their path relative to `notes/`, in the order of the list they come from.
    pub notes: Vec<String>,
    /// The name of the tag folder, search or smart folder they come from: the
    /// title of one document made of several notes.
    pub name: Option<String>,
    /// The `abc` blocks of the notes, engraved by the app (ADR-0033). A block
    /// not among them stays source.
    #[serde(default)]
    pub scores: Vec<Score>,
    /// The first of `notes` is a book note, exported as a book (ADR-0049): as
    /// the title page, followed by the table of contents and the notes it links
    /// to, in the order of its links. The other paths of `notes` are not read.
    #[serde(default)]
    pub book: bool,
}

/// The `abc` blocks of the notes of `input` for the app to engrave, each block
/// once (ADR-0033). A note that cannot be read is left out here; the export
/// reports it.
#[must_use]
pub fn score_blocks(vault: &Vault, input: &Input) -> Vec<ScoreBlock> {
    let mut seen = std::collections::HashSet::new();
    let mut blocks = Vec::new();
    for path in &document::paths_of(vault, input).0 {
        let Ok(note) = vault.read_note_text(path) else {
            continue;
        };
        for block in music::blocks_of(&note.text) {
            if seen.insert((block.source.clone(), block.transpose)) {
                blocks.push(block);
            }
        }
    }
    blocks
}

/// Whether a note of `input` shows a PDF, whose pages an export can add
/// (ADR-0071 rule 3).
#[must_use]
pub fn shows_pdfs(vault: &Vault, input: &Input) -> bool {
    document::paths_of(vault, input)
        .0
        .iter()
        .any(|path| !pdfs_of(vault, path).is_empty())
}

/// The PDFs the notes of `input` show that are only in iCloud, for the app to
/// download before it exports (ADR-0071 rule 9).
#[must_use]
pub fn pdfs_to_download(vault: &Vault, input: &Input) -> BTreeSet<PathBuf> {
    document::paths_of(vault, input)
        .0
        .iter()
        .flat_map(|path| {
            pdfs_of(vault, path)
                .into_iter()
                .filter_map(|link| vault.linked_file(path, &link).ok())
        })
        .filter(|file| not_downloaded(file))
        .collect()
}

/// The links of the PDFs the note at `path` shows; none if it cannot be read,
/// which the export reports.
fn pdfs_of(vault: &Vault, path: &str) -> Vec<String> {
    let Ok(note) = vault.read_note_text(path) else {
        return Vec::new();
    };
    // Most notes name no PDF, and need no parsing.
    if note.text.to_ascii_lowercase().contains(".pdf") {
        shown_documents(&note.text)
    } else {
        Vec::new()
    }
}

/// Where the notes go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Layout {
    /// One document, the file `to`, holding its pictures. Replaces what is there:
    /// the save dialog has asked.
    SingleFile,
    /// One document in the folder `to`, named after its title, with copies of the
    /// attachments it links to.
    Folder,
    /// One document per note in the folder `to`, named after its note's title,
    /// with copies of the attachments they link to.
    FilePerNote,
    /// As [`Layout::FilePerNote`], packed into the zip archive `to` by
    /// [`export_to`]; an [`Exporter`] given it writes the folder. Replaces what
    /// is there: the save dialog has asked.
    Zip,
}

/// The paper of a format with pages.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Paper {
    /// 210 × 297 mm.
    #[default]
    A4,
    /// 8.5 × 11 inches.
    Letter,
}

/// How to export.
#[allow(clippy::struct_excessive_bools)] // independent choices of the dialog
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Options {
    /// Where the notes go.
    pub layout: Layout,
    /// Keep the final line of tags of a note (ADR-0021 rule 4).
    pub keep_tag_line: bool,
    /// Keep the ABC source of an engraved score under it (ADR-0013, ADR-0034).
    #[serde(default)]
    pub abc_source: bool,
    /// The paper, for a format with pages.
    #[serde(default)]
    pub paper: Paper,
    /// Start one document of several notes with a table of contents (ADR-0029).
    #[serde(default)]
    pub contents: bool,
    /// Number the pages of PDF, ODT and DOCX; always with a table of contents (ADR-0029).
    #[serde(default)]
    pub page_numbers: bool,
    /// Add the pages of the PDFs a note shows after it, in PDF as they are, in
    /// EPUB as pictures (ADR-0071). Without it, and in the other formats, the
    /// first page is a picture where the note shows the PDF.
    #[serde(default)]
    pub attached_pages: bool,
    /// The PDF goes to the print panel, so an attached PDF gives its pages if it
    /// allows printing, not if it allows copying (ADR-0071 rule 8).
    #[serde(default)]
    pub for_print: bool,
}

/// What an export did (ADR-0021 rule 12). Serialized with camelCase names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// The files written, relative to the folder they went to, with `/`.
    pub files: Vec<String>,
    /// Those of `files` that got a number, as their name was already taken: by
    /// something in the folder, which stays, or by another note of this export.
    pub numbered: Vec<String>,
    /// What went wrong in a document that was still written, such as links
    /// that could not be put back, or what a converter said while it worked.
    pub warnings: Vec<Warning>,
    /// What did not make it into the export as it is in the vault.
    pub problems: Vec<Problem>,
}

/// A warning about a document of the export, by kind, so the UI can word it
/// in its own language (ADR-0041 rule 5). Only [`Warning::Converter`] carries
/// text, as the converter said it. `Display` gives the English text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Warning {
    /// Links of a PDF that were not found on its printed pages (ADR-0037).
    LinksMissed {
        /// The document's title.
        title: String,
        /// How many links are missing.
        count: usize,
    },
    /// The links of a PDF could not be added at all.
    LinksFailed {
        /// The document's title.
        title: String,
        /// Why, in the words of the PDF library.
        error: String,
    },
    /// The page numbers or the table of contents could not be added (ADR-0029).
    PageNumbersFailed {
        /// The document's title.
        title: String,
        /// Why, in the words of the PDF library.
        error: String,
    },
    /// The end of a note was not found on its printed pages, so the pages of
    /// some attached PDFs are at the end of the document (ADR-0071 rule 10).
    AttachedPagesAtEnd {
        /// The document's title.
        title: String,
        /// How many PDFs.
        count: usize,
    },
    /// The pages of the attached PDFs could not be added (ADR-0071 rule 10).
    AttachedPagesFailed {
        /// The document's title.
        title: String,
        /// Why, in the words of the PDF library.
        error: String,
    },
    /// An SVG drawing is in a DOCX as SVG only, as `rsvg-convert` is missing (ADR-0033).
    SvgOnly {
        /// The document's title.
        title: String,
        /// The picture's description, if it has one.
        description: Option<String>,
    },
    /// What the converter (Pandoc) said, in its words.
    Converter {
        /// The document's title.
        title: String,
        /// What the converter said.
        message: String,
    },
}

impl std::fmt::Display for Warning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::LinksMissed { title, count } => {
                let links = if *count == 1 { "link" } else { "links" };
                write!(f, "{title}: {count} {links} could not be put back")
            }
            Self::LinksFailed { title, error } => {
                write!(f, "{title}: links could not be added: {error}")
            }
            Self::PageNumbersFailed { title, error } => {
                write!(f, "{title}: page numbers could not be added: {error}")
            }
            Self::AttachedPagesAtEnd { title, count } => {
                let pdfs = if *count == 1 { "PDF" } else { "PDFs" };
                write!(
                    f,
                    "{title}: the pages of {count} attached {pdfs} are at the end of the \
                     document, as the end of the note was not found"
                )
            }
            Self::AttachedPagesFailed { title, error } => write!(
                f,
                "{title}: the pages of the attached PDFs could not be added: {error}"
            ),
            Self::SvgOnly { title, description } => {
                let picture = match description {
                    None => "An SVG drawing".to_owned(),
                    Some(d) => format!("The SVG drawing \u{201c}{d}\u{201d}"),
                };
                write!(
                    f,
                    "{title}: {picture} is in the document as SVG only, which Word before 2016 \
                     and some other programs do not show. With rsvg-convert installed (on a \
                     Mac: brew install librsvg), a PNG copy is added for them."
                )
            }
            Self::Converter { title, message } => write!(f, "{title}: {message}"),
        }
    }
}

/// One thing an export could not carry over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    /// The note, by its path relative to `notes/`.
    pub path: String,
    /// The title of the note, or its path if it could not be read.
    pub title: String,
    /// What happened.
    pub kind: ProblemKind,
    /// The link as written in the note; empty for [`ProblemKind::NoteNotRead`].
    pub target: String,
}

/// What happened to a link, picture or note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ProblemKind {
    /// The note could not be read, e.g. it is not downloaded yet, so it is not in the export.
    NoteNotRead,
    /// The picture is not in the vault; its description is shown in brackets.
    PictureMissing,
    /// A picture on the web is shown as a link, as the export works offline.
    WebPictureAsLink,
    /// A picture of a kind few programs show could not be converted, so it stays
    /// as it is (ADR-0027).
    PictureNotConverted,
    /// The attachment is not in this export; the text of its link stays.
    AttachmentNotIncluded,
    /// Only the first page of a PDF the note shows is in this export (ADR-0071 rule 6).
    PdfFirstPageOnly,
    /// A PDF the note shows is only in iCloud and did not arrive (ADR-0071 rule 9).
    PdfNotDownloaded,
    /// A PDF the note shows needs a password, so its pages are missing
    /// (ADR-0071 rule 8, as the three after it).
    PdfNeedsPassword,
    /// The PDF forbids copying or assembling its pages.
    PdfProtected,
    /// The PDF cannot be read.
    PdfDamaged,
    /// The attached PDFs of the document are too large together.
    PdfTooLarge,
    /// The note linked to is not in this export; the text of its link stays.
    NoteNotExported,
    /// The note linked to is in another file of this export, which a PDF or an
    /// EPUB cannot link to; the text of its link stays.
    NoteInOtherFile,
    /// The score could not be engraved, such as when abcjs warned about its
    /// ABC, so its source stays (ADR-0033).
    ScoreNotEngraved,
    /// A link of a book note to a note in the trash, which is not in the book
    /// (ADR-0049 rule 3); the text of its link stays.
    BookNoteInTrash,
    /// A link of a book note to a note that is not there.
    BookNoteNotThere,
    /// A link of a book note to a title more than one note has.
    BookTitleNotUnique,
}

/// Writes notes in one format (ADR-0010).
pub trait Exporter {
    /// The format this exporter writes.
    fn format(&self) -> Format;

    /// Exports `input` to `to`, a file or a folder as [`Layout`] says. A problem
    /// with a single note, picture or link goes into the [`Report`]; without a
    /// note to export nothing is written.
    ///
    /// # Errors
    /// I/O errors while writing; files written before stay.
    fn export(&self, vault: &Vault, input: &Input, options: &Options, to: &Path) -> Result<Report>;
}

/// Exports `input` with `exporter` to `to`, a file, a folder or a zip archive
/// as [`Layout`] says.
///
/// # Errors
/// I/O errors while writing; files written before stay, but a zip archive is
/// written whole or not at all.
pub fn export_to(
    exporter: &dyn Exporter,
    vault: &Vault,
    input: &Input,
    options: &Options,
    to: &Path,
) -> Result<Report> {
    if options.layout == Layout::Zip {
        zipped::export(exporter, vault, input, *options, to)
    } else {
        exporter.export(vault, input, options, to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The arguments as `ui/src/export.ts` sends them.
    #[test]
    fn the_dialog_s_choices_are_understood() {
        let format: Format = serde_json::from_str(r#""odt""#).unwrap();
        assert_eq!(format, Format::Odt);
        let input: Input =
            serde_json::from_str(r##"{"notes": ["a.md", "b.md"], "name": "#tuner"}"##).unwrap();
        assert_eq!(input.notes, ["a.md", "b.md"]);
        assert_eq!(input.name.as_deref(), Some("#tuner"));
        assert!(input.scores.is_empty());
        assert!(!input.book);
        let input: Input =
            serde_json::from_str(r#"{"notes": ["book.md"], "name": null, "book": true}"#).unwrap();
        assert!(input.book);
        let input: Input = serde_json::from_str(
            r#"{"notes": ["a.md"], "name": null, "scores": [{"source": "K:C\nC|\n", "transpose": -2, "tunes": ["<svg/>"]}]}"#,
        )
        .unwrap();
        assert_eq!(input.scores[0].transpose, -2);
        assert_eq!(input.scores[0].tunes, ["<svg/>"]);
        let options: Options = serde_json::from_str(
            r#"{"layout": "filePerNote", "keepTagLine": true, "abcSource": true, "paper": "letter"}"#,
        )
        .unwrap();
        assert_eq!(options.layout, Layout::FilePerNote);
        assert!(options.keep_tag_line);
        assert!(options.abc_source);
        assert_eq!(options.paper, Paper::Letter);
        let options: Options = serde_json::from_str(
            r#"{"layout": "singleFile", "keepTagLine": false, "paper": "a4"}"#,
        )
        .unwrap();
        assert_eq!(options.layout, Layout::SingleFile);
        assert_eq!(options.paper, Paper::A4);
        assert!(!options.abc_source);
    }

    #[test]
    fn formats_are_named_as_the_dialog_expects() {
        let names = serde_json::to_string(&[
            Format::Html,
            Format::Pdf,
            Format::Odt,
            Format::Docx,
            Format::Epub,
        ])
        .unwrap();
        assert_eq!(names, r#"["html","pdf","odt","docx","epub"]"#);
    }
}
