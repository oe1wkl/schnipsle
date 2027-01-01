// SPDX-License-Identifier: Apache-2.0
//! What an export shows for a PDF a note shows (ADR-0071): a PDF export gets a
//! link to the PDF's pages, which [`crate::pdf_insert`] adds after the note; an
//! EPUB gets them as pictures after the note; any other export, and one asked
//! not to add the pages, gets the first page as a picture.

use std::collections::HashMap;

use comrak::nodes::{AstNode, NodeEmph, NodeLink, NodeValue};
use schnipsle_core::vault::not_downloaded;

use crate::ProblemKind;
use crate::document::{Copy, Preparer, href_of, set_data_url, set_url, unwrap};
use crate::pdf_drawn::{self, NotDrawn};
use crate::pdf_insert::{AttachedPdf, Mark, Unusable, Use};

/// The most bytes the attached PDFs of one document may have together: an
/// export holds them in memory (ADR-0071 rule 8).
const LIMIT: u64 = if cfg!(target_os = "ios") {
    200_000_000
} else {
    1_000_000_000
};

/// What a PDF is called whose image has no description.
const NO_NAME: &str = "PDF";

/// What an export does with the PDFs its notes show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Documents {
    /// The first page as a picture where the note shows the PDF.
    FirstPage,
    /// All pages as pictures after the note.
    Pictures,
    /// A link to the pages, which are added to the printed PDF after the note,
    /// if the attached PDF allows this use of them.
    Pages(Use),
}

impl Documents {
    /// `with_pages` if the pages are asked for.
    pub fn of(asked: bool, with_pages: Self) -> Self {
        if asked { with_pages } else { Self::FirstPage }
    }
}

/// A PDF whose pages follow the note being prepared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Following {
    /// The number of its [`Mark`]s.
    pub number: usize,
    pub name: String,
}

/// The attached PDFs of one document.
#[derive(Debug)]
pub(crate) struct Attached {
    /// Those whose pages are added, each once.
    pub pdfs: Vec<AttachedPdf>,
    /// Which of `pdfs` each number stands for. A PDF two notes show has two.
    pub numbers: Vec<usize>,
    /// Those that follow the note prepared last, for the line at its end.
    pub following: Vec<Following>,
    /// By path: which of `pdfs`, or why not. A PDF of an EPUB is no longer
    /// held once it was looked at.
    known: HashMap<String, Result<Option<usize>, ProblemKind>>,
    limit: u64,
    size: u64,
}

impl Default for Attached {
    fn default() -> Self {
        Self::with_limit(LIMIT)
    }
}

impl Attached {
    pub fn with_limit(limit: u64) -> Self {
        Self {
            pdfs: Vec::new(),
            numbers: Vec::new(),
            following: Vec::new(),
            known: HashMap::new(),
            limit,
            size: 0,
        }
    }

    /// Counts `size` bytes more; whether the PDFs up to here are small enough.
    /// Once one is not, none after it is.
    fn fits(&mut self, size: u64) -> bool {
        self.size = self.size.saturating_add(size);
        self.size <= self.limit
    }
}

/// What a note being prepared shows, so that a PDF it shows twice comes once.
#[derive(Default)]
pub(crate) struct OfNote<'a> {
    /// Pictures of pages, which go to the end of the note.
    pub pictures: Vec<&'a AstNode<'a>>,
    /// Where the pages of a PDF are, by its path, and how many.
    places: HashMap<String, (String, usize)>,
}

impl<'a> Preparer<'a, '_> {
    /// An image that shows the PDF at `path` in the vault.
    pub(crate) fn pdf(&mut self, node: &'a AstNode<'a>, path: &str, url: &str, description: &str) {
        let name = name_of(description);
        let place = match self.rules.documents {
            Documents::FirstPage => {
                self.first_page(node, path, url, name, false);
                return;
            }
            Documents::Pages(_) => self.pages_after_note(path, url, name),
            Documents::Pictures => self.pictures_after_note(path, url, name),
        };
        match place {
            Ok((address, pages)) => {
                self.replace_children(node, &with_count(name, pages));
                if in_link(node) {
                    unwrap(node);
                } else {
                    let link = NodeLink::new(address, String::new());
                    node.data_mut().value = NodeValue::Link(Box::new(link));
                }
            }
            Err(kind) => {
                self.problem(kind, url);
                self.first_page(node, path, url, name, true);
            }
        }
    }

    /// Whether the PDF an image shows is only in iCloud.
    pub(crate) fn pdf_only_in_icloud(&self, url: &str) -> bool {
        self.rules
            .vault
            .linked_file(&self.note.path, url)
            .is_ok_and(|file| not_downloaded(&file))
    }

    /// A PDF only in iCloud: its name (ADR-0071 rule 9).
    pub(crate) fn pdf_missing(&mut self, node: &'a AstNode<'a>, url: &str, description: &str) {
        self.problem(ProblemKind::PdfNotDownloaded, url);
        self.replace_children(node, &format!("[{}]", name_of(description)));
        unwrap(node);
    }

    /// Reads the PDF, once per document, and says which of the attached PDFs it
    /// is, or why its pages cannot be added.
    fn attach(&mut self, path: &str, url: &str) -> Result<Option<usize>, ProblemKind> {
        if let Some(known) = self.collected.attached.known.get(path) {
            return *known;
        }
        let holds = matches!(self.rules.documents, Documents::Pages(_));
        let found = self.read_pdf(path, url).map(|pdf| {
            pdf.filter(|_| holds).map(|pdf| {
                self.collected.attached.pdfs.push(pdf);
                self.collected.attached.pdfs.len() - 1
            })
        });
        self.collected.attached.known.insert(path.to_owned(), found);
        found
    }

    /// The PDF; `None` if it can only be drawn.
    fn read_pdf(&mut self, path: &str, url: &str) -> Result<Option<AttachedPdf>, ProblemKind> {
        let vault = self.rules.vault;
        let size = std::fs::metadata(vault.full_path(path)).map_or(0, |meta| meta.len());
        if !self.collected.attached.fits(size) {
            return Err(ProblemKind::PdfTooLarge);
        }
        let bytes = vault
            .read_linked_file(&self.note.path, url)
            .map_err(|_| ProblemKind::PdfDamaged)?;
        let wanted = match self.rules.documents {
            Documents::Pages(wanted) => wanted,
            Documents::Pictures | Documents::FirstPage => Use::Copy,
        };
        match AttachedPdf::read(&bytes, wanted) {
            Ok(pdf) => Ok(Some(pdf)),
            Err(Unusable::Password) => Err(ProblemKind::PdfNeedsPassword),
            Err(Unusable::Protected) => Err(ProblemKind::PdfProtected),
            // What draws it may be able to read more.
            Err(Unusable::Damaged) if self.rules.documents == Documents::Pictures => Ok(None),
            Err(Unusable::Damaged) => Err(ProblemKind::PdfDamaged),
        }
    }

    /// The PDF's pages follow the note in the printed PDF: the address of a
    /// link to them, and how many.
    fn pages_after_note(
        &mut self,
        path: &str,
        url: &str,
        name: &str,
    ) -> Result<(String, usize), ProblemKind> {
        if let Some(place) = self.of_note.places.get(path) {
            return Ok(place.clone());
        }
        let pdf = self.attach(path, url)?.ok_or(ProblemKind::PdfDamaged)?;
        let attached = &mut self.collected.attached;
        let number = attached.numbers.len();
        attached.numbers.push(pdf);
        attached.following.push(Following {
            number,
            name: name.to_owned(),
        });
        let place = (
            Mark::Shown(number).address(),
            attached.pdfs[pdf].page_count(),
        );
        self.of_note.places.insert(path.to_owned(), place.clone());
        Ok(place)
    }

    /// The PDF's pages follow the note as pictures, each in a paragraph of its
    /// own and described by its text, for screen readers (ADR-0071 rule 5): the
    /// address of a link to the first, and how many.
    fn pictures_after_note(
        &mut self,
        path: &str,
        url: &str,
        name: &str,
    ) -> Result<(String, usize), ProblemKind> {
        if let Some(place) = self.of_note.places.get(path) {
            return Ok(place.clone());
        }
        self.attach(path, url)?;
        let (vault, from) = (self.rules.vault, self.note.path.as_str());
        let count = pdf_drawn::page_count(vault, from, url).map_err(|why| match why {
            NotDrawn::Password => ProblemKind::PdfNeedsPassword,
            NotDrawn::Other => ProblemKind::PdfDamaged,
        })?;
        let texts = pdf_drawn::texts(vault, from, url);
        let id = format!("{}-pdf-{}", self.anchor, self.of_note.places.len() + 1);
        let mut pictures = Vec::with_capacity(count);
        for index in 0..count {
            let page = pdf_drawn::page(vault, from, url, index).ok_or(ProblemKind::PdfDamaged)?;
            let text = texts.get(index).map_or("", String::as_str);
            let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let mut description = format!("Page {} of {name}", index + 1);
            if !words.is_empty() {
                description.push_str(": ");
                description.push_str(&words);
            }
            let picture = self.new_node(NodeValue::Image(Box::new(NodeLink::new(
                String::new(),
                String::new(),
            ))));
            picture.append(self.new_text(&description));
            set_data_url(picture, page.media_type, &page.bytes);
            let paragraph = self.new_node(NodeValue::Paragraph);
            paragraph.append(picture);
            if index == 0 {
                paragraph.append(self.new_node(NodeValue::Raw(format!("{{#{id}}}"))));
            }
            pictures.push(paragraph);
        }
        self.of_note.pictures.append(&mut pictures);
        let place = (format!("#{}", href_of(&id)), count);
        self.of_note.places.insert(path.to_owned(), place.clone());
        Ok(place)
    }

    /// The first page as a picture, with the PDF's name and page count under
    /// it (ADR-0071 rule 6). It opens the PDF if that is copied, else the
    /// report says that the other pages are missing, unless it was `reported`
    /// why. A PDF that cannot be drawn is a link, or only its name.
    fn first_page(
        &mut self,
        node: &'a AstNode<'a>,
        path: &str,
        url: &str,
        name: &str,
        reported: bool,
    ) {
        let (vault, from) = (self.rules.vault, self.note.path.as_str());
        let copying = self.rules.copy_attachments;
        self.replace_children(node, name);
        let drawn = pdf_drawn::page_count(vault, from, url).and_then(|pages| {
            let page = pdf_drawn::page(vault, from, url, 0).ok_or(NotDrawn::Other)?;
            Ok((pages, page))
        });
        let (pages, page) = match drawn {
            Ok(drawn) => drawn,
            Err(_) if copying => {
                node.data_mut().value =
                    NodeValue::Link(Box::new(NodeLink::new(url, String::new())));
                self.link_to_file(node, path, url);
                return;
            }
            Err(why) => {
                if !reported {
                    let kind = match why {
                        NotDrawn::Password => ProblemKind::PdfNeedsPassword,
                        NotDrawn::Other => ProblemKind::AttachmentNotIncluded,
                    };
                    self.problem(kind, url);
                }
                unwrap(node);
                return;
            }
        };
        let mut shown = node;
        if copying {
            self.copy(path, url);
            let target = format!("{path}.{}", page.extension);
            set_url(node, &href_of(&target));
            self.collected.copies.entry(target).or_insert_with(|| Copy {
                path: self.note.path.clone(),
                title: self.note.title.clone(),
                link: url.to_owned(),
                converted: Some(page.bytes),
            });
            if !in_link(node) {
                let link = NodeLink::new(href_of(path), String::new());
                let link = self.new_node(NodeValue::Link(Box::new(link)));
                node.insert_before(link);
                link.append(node);
                shown = link;
            }
        } else {
            set_data_url(node, page.media_type, &page.bytes);
            if pages > 1 && !reported {
                self.problem(ProblemKind::PdfFirstPageOnly, url);
            }
        }
        self.caption(shown, &with_count(name, pages));
    }

    /// Puts `text` under the picture `shown`, which gets a line of its own
    /// where lines can break; in a heading or a table, after it.
    fn caption(&self, shown: &'a AstNode<'a>, text: &str) {
        let one_line = shown.ancestors().any(|above| {
            matches!(
                above.data().value,
                NodeValue::Heading(_) | NodeValue::TableCell
            )
        });
        let is_break = |node: &'a AstNode<'a>| {
            matches!(
                node.data().value,
                NodeValue::SoftBreak | NodeValue::LineBreak
            )
        };
        let caption = self.new_node(NodeValue::Emph(NodeEmph::default()));
        caption.append(self.new_text(text));
        if one_line {
            shown.insert_after(caption);
            shown.insert_after(self.new_text(" "));
            return;
        }
        if let Some(before) = shown.previous_sibling()
            && !is_break(before)
        {
            shown.insert_before(self.new_node(NodeValue::LineBreak));
        }
        if let Some(after) = shown.next_sibling()
            && !is_break(after)
        {
            shown.insert_after(self.new_node(NodeValue::LineBreak));
        }
        shown.insert_after(caption);
        shown.insert_after(self.new_node(NodeValue::LineBreak));
    }

    fn new_node(&self, value: NodeValue) -> &'a AstNode<'a> {
        self.arena.alloc(value.into())
    }

    fn new_text(&self, text: &str) -> &'a AstNode<'a> {
        self.new_node(NodeValue::Text(text.to_owned().into()))
    }
}

fn name_of(description: &str) -> &str {
    let name = description.trim();
    if name.is_empty() { NO_NAME } else { name }
}

/// `Invoice (3 pages)`.
fn with_count(name: &str, pages: usize) -> String {
    let unit = if pages == 1 { "page" } else { "pages" };
    format!("{name} ({pages} {unit})")
}

/// A link cannot hold another.
fn in_link<'a>(node: &'a AstNode<'a>) -> bool {
    node.ancestors()
        .skip(1)
        .any(|above| matches!(above.data().value, NodeValue::Link(_)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn once_the_limit_is_passed_no_pdf_fits() {
        let mut attached = Attached::with_limit(100);
        assert!(attached.fits(60));
        assert!(attached.fits(40));
        assert!(!attached.fits(1));
        assert!(!attached.fits(0));
    }

    #[test]
    fn a_name_tells_the_number_of_pages() {
        assert_eq!(with_count(name_of(" Invoice "), 1), "Invoice (1 page)");
        assert_eq!(with_count(name_of(" "), 3), "PDF (3 pages)");
    }
}
