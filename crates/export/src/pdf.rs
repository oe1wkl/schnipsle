// SPDX-License-Identifier: Apache-2.0
//! PDF export: the HTML of [`crate::html`], printed by the platform's web view
//! (ADR-0010, ADR-0022). The printing happens behind [`Printer`], as it depends
//! on the platform and its main thread; on macOS and iOS the app shell runs it
//! with `schnipsle_apple::print_pdf`. The print path of iOS loses the links,
//! which are put back afterwards (ADR-0037, [`crate::pdf_links`]).

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;

use schnipsle_core::vault::{Result, Vault};

use crate::anchors::{Anchor, Place};
use crate::document::{self, Collected, Rules, Source};
use crate::html;
use crate::music::{Music, Output};
use crate::output::{self, Names};
use crate::pdf_dates;
use crate::pdf_links;
use crate::pdf_pages::{self, Numbering};
use crate::{Exporter, Format, Input, Layout, Options, Paper, Report, Warning};

/// Points per millimetre.
const MM: f64 = 72.0 / 25.4;

/// The margin on all sides of a page, in millimetres.
pub(crate) const MARGIN_MM: f64 = 20.0;

/// The margin on all sides of a page, in points.
const MARGIN: f64 = MARGIN_MM * MM;

/// A page of HTML to print. Lengths are in points, 1/72 of an inch.
#[derive(Debug, Clone, PartialEq)]
pub struct PrintJob {
    /// The whole HTML page, with no scripts and nothing to load.
    pub html: String,
    /// The width of the paper.
    pub width: f64,
    /// The height of the paper.
    pub height: f64,
    /// The margin on all four sides.
    pub margin: f64,
    /// The title for the PDF's metadata.
    pub title: String,
}

/// Prints HTML to a PDF. Blocks until it is done, so an implementation must not
/// need the thread the export runs on.
pub trait Printer {
    /// The bytes of the PDF of `job`.
    ///
    /// # Errors
    /// If printing fails.
    fn print(&self, job: PrintJob) -> io::Result<Vec<u8>>;

    /// Where the texts of `anchors` are on the pages of `pdf`, which this
    /// printer printed, one place or `None` per anchor in their order (ADR-0037).
    /// A printer whose PDFs keep their links, as on macOS, returns `None`, which
    /// is the default.
    fn find_anchors(
        &self,
        pdf: &[u8],
        anchors: &[Anchor],
    ) -> Option<io::Result<Vec<Option<Place>>>> {
        let _ = (pdf, anchors);
        None
    }
}

/// Exports notes as PDF through a [`Printer`].
#[derive(Debug, Clone, Copy)]
pub struct PdfExporter<P> {
    printer: P,
}

impl<P: Printer> PdfExporter<P> {
    /// An exporter that prints with `printer`.
    pub fn new(printer: P) -> Self {
        Self { printer }
    }

    #[allow(clippy::too_many_arguments)] // what a print needs, as the callers have it
    fn print(
        &self,
        html: &str,
        anchors: &[Anchor],
        title: &str,
        note: Option<&Source>,
        paper: Paper,
        (footer, contents, title_page): (bool, bool, bool),
        collected: &mut Collected,
    ) -> io::Result<Vec<u8>> {
        let (width, height) = match paper {
            Paper::A4 => (210.0 * MM, 297.0 * MM),
            Paper::Letter => (612.0, 792.0),
        };
        let date = |key| note.and_then(|note| document::date_of(note, key));
        let mut pdf = self.printer.print(PrintJob {
            html: text_arrows(html),
            width,
            height,
            margin: MARGIN,
            title: title.to_owned(),
        })?;
        pdf_dates::set_dates(&mut pdf, date("created"), date("modified"));
        if let Some(places) = self.printer.find_anchors(&pdf, anchors) {
            match places.and_then(|places| pdf_links::add_links(&pdf, anchors, &places)) {
                Ok((linked, missed)) => {
                    pdf = linked;
                    if missed > 0 {
                        collected.warnings.push(Warning::LinksMissed {
                            title: title.to_owned(),
                            count: missed,
                        });
                    }
                }
                Err(error) => collected.warnings.push(Warning::LinksFailed {
                    title: title.to_owned(),
                    error: error.to_string(),
                }),
            }
        }
        if !footer && !contents {
            return Ok(pdf);
        }
        let numbering = Numbering {
            #[allow(clippy::cast_possible_truncation)] // 20 mm in points
            margin: MARGIN as f32,
            footer,
            contents,
            title_page,
        };
        match pdf_pages::number_pages(&pdf, numbering) {
            Ok(numbered) => Ok(numbered),
            Err(error) => {
                collected.warnings.push(Warning::PageNumbersFailed {
                    title: title.to_owned(),
                    error: error.to_string(),
                });
                Ok(pdf)
            }
        }
    }

    /// One PDF of all `notes`, and its file name. Attachments never come along
    /// (ADR-0021 rule 6).
    fn one_document(
        &self,
        vault: &Vault,
        notes: &[Source],
        input: &Input,
        options: Options,
        to: &Path,
        collected: &mut Collected,
    ) -> Result<Option<String>> {
        let one = html::one_page(vault, notes, input, options, false, false, collected)?;
        let numbers = (
            document::numbers_pages(options, notes),
            document::has_contents(options, notes),
            document::is_book(notes) && notes.len() > 1,
        );
        let pdf = self.print(
            &one.page,
            &one.anchors,
            &one.title,
            one.note,
            options.paper,
            numbers,
            collected,
        )?;
        if options.layout == Layout::SingleFile {
            output::replace_file(to, &pdf)?;
            return Ok(to.file_name().map(|n| n.to_string_lossy().into_owned()));
        }
        fs::create_dir_all(to)?;
        let mut names = Names::new(to);
        let name = names.free(&one.title, "pdf");
        collected.numbered.append(&mut names.numbered);
        output::write_new(&to.join(&name), &pdf)?;
        Ok(Some(name))
    }

    /// A PDF per note. Unlike HTML pages they cannot link to each other: `WebKit`
    /// drops relative links, and `PDFKit` writes links to other files without the file.
    #[allow(clippy::too_many_arguments)] // the parts of an export, as `export` has them
    fn file_per_note(
        &self,
        vault: &Vault,
        notes: &[Source],
        input: &Input,
        options: Options,
        to: &Path,
        report: &mut Report,
        collected: &mut Collected,
    ) -> Result<()> {
        fs::create_dir_all(to)?;
        let rules = Rules {
            vault,
            hrefs: HashMap::new(),
            titles: document::titles_of(notes),
            out_of_reach: notes.iter().map(|n| n.path.clone()).collect(),
            copy_attachments: false,
            web_pictures: false,
            keep_tag_line: options.keep_tag_line,
            sections: false,
            upright_pictures: false,
            music: Music::of(&input.scores, Output::Html, options.abc_source),
        };
        let mut names = Names::new(to);
        for (note, file_title) in notes.iter().zip(document::file_titles(notes)) {
            let (page, anchors) = html::page_of_note(note, &rules, collected)?;
            let numbers = (options.page_numbers, false, false);
            let pdf = self.print(
                &page,
                &anchors,
                &note.title,
                Some(note),
                options.paper,
                numbers,
                collected,
            )?;
            let name = names.free(&file_title, "pdf");
            output::write_new(&to.join(&name), &pdf)?;
            report.files.push(name);
        }
        collected.numbered.append(&mut names.numbered);
        Ok(())
    }
}

/// The page with the arrow of a footnote's link back in its text form, as iOS
/// draws it as a picture otherwise, which cannot be found to put the link back
/// (ADR-0037).
fn text_arrows(html: &str) -> String {
    html.replace("\">↩", "\">↩\u{fe0e}")
}

impl<P: Printer> Exporter for PdfExporter<P> {
    fn format(&self) -> Format {
        Format::Pdf
    }

    fn export(&self, vault: &Vault, input: &Input, options: &Options, to: &Path) -> Result<Report> {
        let mut report = Report::default();
        let notes = document::read_notes(vault, input, &mut report);
        if notes.is_empty() {
            return Ok(report);
        }
        let mut collected = Collected::default();
        match options.layout {
            Layout::FilePerNote | Layout::Zip => {
                self.file_per_note(
                    vault,
                    &notes,
                    input,
                    *options,
                    to,
                    &mut report,
                    &mut collected,
                )?;
            }
            Layout::SingleFile | Layout::Folder => {
                let name = self.one_document(vault, &notes, input, *options, to, &mut collected)?;
                report.files.extend(name);
            }
        }
        document::add_problems(&mut report, &mut collected);
        report.numbered.append(&mut collected.numbered);
        report.warnings.append(&mut collected.warnings);
        Ok(report)
    }
}
