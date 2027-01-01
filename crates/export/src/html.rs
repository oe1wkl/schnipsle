// SPDX-License-Identifier: Apache-2.0
//! HTML export (ADR-0010): comrak's HTML for the tree of [`crate::document`], in
//! a page with a style sheet close to the editor's look, without scripts. A
//! note is a `<section>`, so print can start each on a new page.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::Path;

use comrak::Arena;
use comrak::nodes::{AstNode, NodeValue};
use schnipsle_core::front_matter;
use schnipsle_core::names::slug;
use schnipsle_core::tags::parse_options;
use schnipsle_core::vault::{Result, Vault, VaultError};

use crate::anchors::{self, Anchor};
use crate::attached::{Documents, Following};
use crate::document::{self, Collected, Rules, Source};
use crate::music::{Music, Output};
use crate::output::{self, Names};
use crate::pdf_insert::Mark;
use crate::{Exporter, Format, Input, Layout, Options, Paper, Problem, ProblemKind, Report};

const THEME: &str = include_str!("theme.css");

/// The table of contents, added only to a page that has one (ADR-0029). In print
/// it is a page of its own, with room at the right for the page numbers the PDF
/// gets ([`crate::pdf_pages`]).
const CONTENTS_CSS: &str = "
nav.contents ol {
  padding-left: 0;
  list-style: none;
}

nav.contents li {
  margin: 0.35em 0;
}

nav.contents a.end {
  text-decoration: none;
}

@media print {
  nav.contents {
    break-after: page;
  }

  nav.contents li {
    padding-right: 3em;
  }

  nav.contents a {
    color: inherit;
    text-decoration: none;
  }
}
";

/// The line at the end of a note that names the PDFs whose pages follow it
/// (ADR-0071), added only to a page that has one.
const FOLLOWING_CSS: &str = "
p.following-pdfs {
  margin-top: 2em;
  font-size: 0.85em;
  color: #6e6e73;
  break-before: avoid;
}
";

/// What that line starts with.
const FOLLOWING: &str = "On the following pages:";

comrak::create_formatter!(NoteHtml, {
    // The ☐ or ☑ is in the text (ADR-0021 rule 10), not a form control.
    NodeValue::TaskItem(_) => |context, entering| {
        if entering {
            context.cr()?;
            context.write_str("<li class=\"task\">")?;
        } else {
            context.write_str("</li>\n")?;
        }
    },
});

/// Exports notes as HTML.
#[derive(Debug, Clone, Copy, Default)]
pub struct HtmlExporter;

impl Exporter for HtmlExporter {
    fn format(&self) -> Format {
        Format::Html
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
                file_per_note(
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
                one_document(
                    vault,
                    &notes,
                    input,
                    *options,
                    to,
                    &mut report,
                    &mut collected,
                )?;
            }
        }
        document::add_problems(&mut report, &mut collected);
        report.numbered.append(&mut collected.numbered);
        copy_attachments(vault, to, &collected, &mut report)?;
        Ok(report)
    }
}

/// One document of all `notes`.
fn one_document(
    vault: &Vault,
    notes: &[Source],
    input: &Input,
    options: Options,
    to: &Path,
    report: &mut Report,
    collected: &mut Collected,
) -> Result<()> {
    let single_file = options.layout == Layout::SingleFile;
    let one = one_page(
        vault,
        notes,
        input,
        options,
        !single_file,
        true,
        Documents::FirstPage,
        collected,
    )?;
    if single_file {
        output::replace_file(to, one.page.as_bytes())?;
        let name = to.file_name().map(|n| n.to_string_lossy().into_owned());
        report.files.extend(name);
    } else {
        fs::create_dir_all(to)?;
        let mut names = Names::new(to);
        let name = names.free(&one.title, "html");
        collected.numbered.append(&mut names.numbered);
        output::write_new(&to.join(&name), one.page.as_bytes())?;
        report.files.push(name);
    }
    Ok(())
}

/// The page of one document, and what its metadata needs.
pub(crate) struct OnePage<'n> {
    pub title: String,
    /// The note it holds, if only one: a document of several has no dates of its own.
    pub note: Option<&'n Source>,
    pub page: String,
    /// Its links and their targets, for a printer that loses links (ADR-0037).
    pub anchors: Vec<Anchor>,
}

/// One page of all `notes`, with an anchor per note.
#[allow(clippy::too_many_arguments)] // the parts of an export, and what the format needs
pub(crate) fn one_page<'n>(
    vault: &Vault,
    notes: &'n [Source],
    input: &Input,
    options: Options,
    copy_attachments: bool,
    web_pictures: bool,
    documents: Documents,
    collected: &mut Collected,
) -> Result<OnePage<'n>> {
    let (anchors, mut rules) = document::rules_of_one_document(
        vault,
        notes,
        options,
        copy_attachments,
        web_pictures,
        Music::of(&input.scores, Output::Html, options.abc_source),
    );
    rules.documents = documents;
    let contents = document::has_contents(options, notes);
    let book = document::is_book(notes) && rules.sections;
    let mut body = String::new();
    let mut found = Vec::new();
    let mut sections = notes.iter().zip(&anchors);
    if book && let Some((note, anchor)) = sections.next() {
        // The title page, then a rule on screen, a new page in print (ADR-0049 rule 7).
        let (html, mut more) = section(note, anchor, &rules, collected)?;
        body.push_str(&html.replacen("<section ", "<section class=\"title-page\" ", 1));
        body.push_str("<hr class=\"title-page-end\">\n");
        found.append(&mut more);
    }
    if contents {
        let listed: Vec<(&Source, &String)> = sections.clone().collect();
        body.push_str(&contents_of(&listed));
        found.extend(listed.iter().map(|(note, anchor)| {
            anchors::contents_entry(&note.title, &document::href_of(anchor))
        }));
    }
    for (note, anchor) in sections {
        let (html, mut more) = section(note, anchor, &rules, collected)?;
        body.push_str(&html);
        found.append(&mut more);
    }
    let (title, note) = document::title_of_one_document(notes, input);
    let page = page(&title, note, &body, contents, book.then_some(options.paper));
    Ok(OnePage {
        title,
        note,
        page,
        anchors: found,
    })
}

/// A document per note, linking to each other.
fn file_per_note(
    vault: &Vault,
    notes: &[Source],
    input: &Input,
    options: Options,
    to: &Path,
    report: &mut Report,
    collected: &mut Collected,
) -> Result<()> {
    fs::create_dir_all(to)?;
    let mut names = Names::new(to);
    let files: Vec<String> = document::file_titles(notes)
        .iter()
        .map(|title| names.free(title, "html"))
        .collect();
    collected.numbered.append(&mut names.numbered);
    let rules = Rules {
        vault,
        hrefs: notes
            .iter()
            .zip(&files)
            .map(|(note, name)| (note.path.clone(), document::href_of(name)))
            .collect(),
        titles: document::titles_of(notes),
        out_of_reach: HashSet::new(),
        copy_attachments: true,
        web_pictures: true,
        keep_tag_line: options.keep_tag_line,
        sections: false,
        upright_pictures: false,
        documents: Documents::FirstPage,
        music: Music::of(&input.scores, Output::Html, options.abc_source),
    };
    for (note, name) in notes.iter().zip(files) {
        let (page, _) = page_of_note(note, &rules, collected)?;
        output::write_new(&to.join(&name), page.as_bytes())?;
        report.files.push(name);
    }
    Ok(())
}

/// The page of `note` alone, and its links and their targets.
pub(crate) fn page_of_note(
    note: &Source,
    rules: &Rules<'_>,
    collected: &mut Collected,
) -> Result<(String, Vec<Anchor>)> {
    let anchor = format!("note-{}", slug(&note.title));
    let (body, anchors) = section(note, &anchor, rules, collected)?;
    Ok((page(&note.title, Some(note), &body, false, None), anchors))
}

/// The table of contents: the title of each note, linking to it. A second link
/// of one space marks where the entry ends, for the page number a PDF gets
/// there ([`crate::pdf_pages`]).
fn contents_of(entries: &[(&Source, &String)]) -> String {
    let mut out = String::from("<nav class=\"contents\">\n<h1>Contents</h1>\n<ol>\n");
    for (note, anchor) in entries {
        let href = escape(&document::href_of(anchor));
        let _ = writeln!(
            out,
            "<li><a href=\"#{href}\">{}</a><a class=\"end\" href=\"#{href}\" aria-hidden=\"true\" tabindex=\"-1\">\u{a0}</a></li>",
            escape(&note.title)
        );
    }
    out.push_str("</ol>\n</nav>\n");
    out
}

/// The HTML of `note`, and its links and their targets.
fn section(
    note: &Source,
    anchor: &str,
    rules: &Rules<'_>,
    collected: &mut Collected,
) -> Result<(String, Vec<Anchor>)> {
    let arena = Arena::new();
    let root = document::prepare(&arena, note, anchor, rules, collected);
    let mut out = format!("<section id=\"{}\">\n", escape(anchor));
    render(root, &mut out)?;
    let mut anchors = anchors::of_section(root, anchor);
    let following = std::mem::take(&mut collected.attached.following);
    if !following.is_empty() {
        out.push_str(&following_line(&following));
        anchors.extend(anchors::of_line(
            FOLLOWING,
            following
                .iter()
                .map(|pdf| (pdf.name.as_str(), Mark::End(pdf.number).address())),
        ));
    }
    out.push_str("</section>\n");
    Ok((out, anchors))
}

/// The last line of a note, which names the PDFs whose pages follow it. Its
/// links tell on which page the note ends ([`crate::pdf_insert`]).
fn following_line(following: &[Following]) -> String {
    let links: Vec<String> = following
        .iter()
        .map(|pdf| {
            format!(
                "<a href=\"{}\">{}</a>",
                Mark::End(pdf.number).address(),
                escape(&pdf.name)
            )
        })
        .collect();
    format!(
        "<p class=\"following-pdfs\">{FOLLOWING} {}</p>\n",
        links.join(", ")
    )
}

fn render<'a>(root: &'a AstNode<'a>, out: &mut String) -> Result<()> {
    let mut options = parse_options();
    // Links and raw HTML are clean by now (ADR-0021 rules 7 and 9), and `data:`
    // pictures must pass.
    options.render.r#unsafe = true;
    NoteHtml::format_document(root, &options, out)
        .map_err(|e| VaultError::Io(io::Error::other(e)))?;
    Ok(())
}

/// The whole page. The dates of `note`, the one it holds, go into its metadata.
/// A book's title page is laid out for `title_page`, the paper it is printed on.
fn page(
    title: &str,
    note: Option<&Source>,
    body: &str,
    contents: bool,
    title_page: Option<Paper>,
) -> String {
    let mut out = String::with_capacity(body.len() + THEME.len() + 256);
    out.push_str("<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n");
    out.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    let _ = writeln!(out, "<title>{}</title>", escape(title));
    for (key, name) in [
        ("created", "dcterms.created"),
        ("modified", "dcterms.modified"),
    ] {
        if let Some(value) = note.and_then(|n| front_matter::get(&n.text, key)) {
            let _ = writeln!(out, "<meta name=\"{name}\" content=\"{}\">", escape(&value));
        }
    }
    let css = if contents { CONTENTS_CSS } else { "" };
    let title_css = title_page.map(title_page_css).unwrap_or_default();
    // Only a page with a song sheet needs its style (ADR-0034).
    let songs = if body.contains("<div class=\"song\">") {
        crate::songs::CSS
    } else {
        ""
    };
    let following = if body.contains("<p class=\"following-pdfs\">") {
        FOLLOWING_CSS
    } else {
        ""
    };
    let _ = writeln!(
        out,
        "<style>\n{THEME}{css}{title_css}{songs}{following}</style>"
    );
    let _ = writeln!(
        out,
        "</head>\n<body>\n<main>\n{body}</main>\n</body>\n</html>"
    );
    out
}

/// The title page of a book (ADR-0049 rules 4 and 7): centred, its first heading
/// the largest line, with a rule under it on screen. In print it is a page of
/// its own whose text starts a third down the paper.
fn title_page_css(paper: Paper) -> String {
    let height = match paper {
        Paper::A4 => 297.0,
        Paper::Letter => 279.4,
    };
    let top = height / 3.0 - crate::pdf::MARGIN_MM;
    format!(
        "
section.title-page {{
  text-align: center;
}}

section.title-page > h1:first-child {{
  font-size: 2.4em;
  margin-bottom: 0.6em;
}}

section.title-page img {{
  max-width: 100%;
}}

section.title-page ul,
section.title-page ol {{
  padding-left: 0;
  list-style-position: inside;
}}

hr.title-page-end {{
  margin: 3em 0;
  border: none;
  border-top: 1px solid #d2d2d7;
}}

@media print {{
  section.title-page {{
    padding-top: {top:.0}mm;
    break-after: page;
  }}

  hr.title-page-end {{
    display: none;
  }}
}}
"
    )
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Copies the files the documents link to. One that cannot be copied is
/// reported; the link to it stays dead.
fn copy_attachments(
    vault: &Vault,
    to: &Path,
    collected: &Collected,
    report: &mut Report,
) -> Result<()> {
    for (target, copy) in &collected.copies {
        let file = target
            .split('/')
            .fold(to.to_owned(), |full, part| full.join(part));
        let copied = match &copy.converted {
            Some(bytes) => output::copy_new(&file, bytes)?,
            None => match vault.read_linked_file(&copy.path, &copy.link) {
                Ok(bytes) => output::copy_new(&file, &bytes)?,
                Err(_) => false,
            },
        };
        if copied {
            report.files.push(target.clone());
        } else {
            report.problems.push(Problem {
                path: copy.path.clone(),
                title: copy.title.clone(),
                kind: ProblemKind::AttachmentNotIncluded,
                target: copy.link.clone(),
            });
        }
    }
    Ok(())
}
