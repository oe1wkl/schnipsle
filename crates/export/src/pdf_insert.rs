// SPDX-License-Identifier: Apache-2.0
//! The pages of attached PDFs in an exported PDF (ADR-0071): after the last
//! page of the note that shows them, as they are.
//!
//! The page to print has links with an address of ours ([`Mark`]): where the
//! note shows a PDF, and in a line at the end of the note. The one at the end
//! tells the page the PDF's pages follow. Once they are in, both go to the
//! first of them. As the page numbers ([`crate::pdf_pages`]) and links
//! ([`crate::pdf_links`]), the pages are added as an incremental update, so
//! every byte the print path wrote stays as it is.
//!
//! Attached files can be large, so their objects are moved into the update,
//! never copied, and the result is written straight to its file.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{self, Write};

use lopdf::{Dictionary, Document, IncrementalDocument, Object, ObjectId, Permissions, dictionary};

/// The start of the address of a [`Mark`]; `.invalid` is no place on the web.
const ADDRESS: &str = "https://schnipsle.invalid/attached/";

/// How deep the page tree is followed upwards.
const MAX_DEPTH: usize = 64;

/// Flags of an annotation (ISO 32000-1, table 165).
const HIDDEN: i64 = 1 << 1;
const PRINTED: i64 = 1 << 2;
const NO_ZOOM: i64 = 1 << 3;
const NO_ROTATE: i64 = 1 << 4;
const NO_VIEW: i64 = 1 << 5;
const READ_ONLY: i64 = 1 << 6;
const LOCKED: i64 = 1 << 7;

/// Entries of an object that hold no drawing but whole files or data of the
/// program that wrote the PDF; they stay behind (ADR-0071 rule 7).
const LEFT_BEHIND: [&[u8]; 3] = [b"AF", b"PieceInfo", b"Metadata"];

/// Why the pages of a PDF cannot be added (ADR-0071 rule 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unusable {
    /// It opens only with a password.
    Password,
    /// It opens, but forbids the [`Use`] of its pages.
    Protected,
    /// It cannot be read, or has no pages.
    Damaged,
}

/// What the pages of an attached PDF are for, which it must allow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Use {
    /// They go into a document that is kept or sent.
    Copy,
    /// They go to the print panel.
    Print,
}

/// A link of the page to print to an attached PDF, by the PDF's number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mark {
    /// Where the note shows it.
    Shown(usize),
    /// At the end of the note: its pages follow this page.
    End(usize),
}

impl Mark {
    /// The address of the link.
    pub fn address(self) -> String {
        match self {
            Self::Shown(number) => format!("{ADDRESS}shown/{number}"),
            Self::End(number) => format!("{ADDRESS}end/{number}"),
        }
    }

    fn of(address: &[u8]) -> Option<Self> {
        let (kind, number) = std::str::from_utf8(address)
            .ok()?
            .strip_prefix(ADDRESS)?
            .split_once('/')?;
        let number = number.parse().ok()?;
        match kind {
            "shown" => Some(Self::Shown(number)),
            "end" => Some(Self::End(number)),
            _ => None,
        }
    }

    fn number(self) -> usize {
        match self {
            Self::Shown(number) | Self::End(number) => number,
        }
    }
}

/// An attached PDF, read, whose pages can be added.
#[derive(Debug)]
pub(crate) struct AttachedPdf {
    document: Document,
    pages: Vec<ObjectId>,
}

impl AttachedPdf {
    /// Reads the PDF in `bytes`, whose pages are for `wanted`.
    ///
    /// # Errors
    /// Why its pages cannot be added.
    pub fn read(bytes: &[u8], wanted: Use) -> Result<Self, Unusable> {
        let document = Document::load_mem(bytes).map_err(|error| match error {
            lopdf::Error::InvalidPassword => Unusable::Password,
            lopdf::Error::UnsupportedSecurityHandler(_) => Unusable::Protected,
            _ => Unusable::Damaged,
        })?;
        if document.is_encrypted() {
            return Err(Unusable::Password);
        }
        if document.was_encrypted() && !allows(&document, wanted) {
            return Err(Unusable::Protected);
        }
        let pages: Vec<ObjectId> = document.page_iter().collect();
        let unique: HashSet<ObjectId> = pages.iter().copied().collect();
        if pages.is_empty() || unique.len() != pages.len() {
            return Err(Unusable::Damaged);
        }
        Ok(Self { document, pages })
    }

    /// How many pages it has.
    pub fn page_count(&self) -> usize {
        self.pages.len()
    }
}

/// Whether an encrypted PDF that opened without a password allows this use of
/// its pages: to put them into another document they must be free to copy and
/// to assemble; to print them, to print in full quality, as they are added as
/// they are. Not if it does not say.
fn allows(document: &Document, wanted: Use) -> bool {
    let Some(state) = &document.encryption_state else {
        return false;
    };
    // Revision 2 has no bits of its own for assembling and for the quality.
    let own_bits = state.revision() >= 3;
    let needed = match wanted {
        Use::Copy if own_bits => Permissions::COPYABLE | Permissions::ASSEMBLABLE,
        Use::Copy => Permissions::COPYABLE | Permissions::MODIFIABLE,
        Use::Print if own_bits => Permissions::PRINTABLE | Permissions::PRINTABLE_IN_HIGH_QUALITY,
        Use::Print => Permissions::PRINTABLE,
    };
    state.permissions().contains(needed)
}

/// The page, counted from 1, each PDF's pages follow: that of its mark at the
/// end of the note, by the PDF's number. And the last page.
///
/// # Errors
/// If `pdf` cannot be read.
pub(crate) fn ends(pdf: &[u8]) -> io::Result<(BTreeMap<usize, u32>, u32)> {
    let document = Document::load_mem(pdf).map_err(io::Error::other)?;
    let mut ends = BTreeMap::new();
    let mut last = 0;
    for (number, page) in document.get_pages() {
        last = number;
        for annotation in annotations(&document, page) {
            if let Some(Mark::End(pdf)) = mark_of(&document, &annotation) {
                // A line that goes on over a page: where it ends.
                ends.insert(pdf, number);
            }
        }
    }
    Ok((ends, last))
}

/// The pages of one PDF to add at one place.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Insertion {
    /// The number its [`Mark`]s have.
    pub number: usize,
    /// Which of the attached PDFs.
    pub pdf: usize,
    /// The page of the exported document they follow, counted from 1.
    pub after: u32,
}

/// An exported PDF with everything added, ready to be written.
#[derive(Debug)]
pub(crate) struct Assembled(IncrementalDocument);

impl Assembled {
    /// `pdf` with the pages of `attached` where `insertions` say; those after
    /// the same page in their order. The marks go to the first page added for
    /// their number; one without any is no link any more.
    ///
    /// # Errors
    /// If `pdf` cannot be read, or its pages are not as expected.
    pub fn new(
        pdf: Vec<u8>,
        attached: Vec<AttachedPdf>,
        insertions: &[Insertion],
    ) -> io::Result<Self> {
        let host = Document::load_mem(&pdf).map_err(io::Error::other)?;
        let mut document = IncrementalDocument::create_from(pdf, host);
        let pages = document.get_prev_documents().get_pages();
        let mut layers = Layers::default();
        let imported: Vec<Vec<Dictionary>> = attached
            .into_iter()
            .map(|pdf| import(&mut document.new_document, pdf, &mut layers))
            .collect();
        let mut new_after: BTreeMap<u32, Vec<ObjectId>> = BTreeMap::new();
        let mut first_pages = HashMap::new();
        for insertion in insertions {
            let new = imported.get(insertion.pdf).map_or(&[][..], Vec::as_slice);
            for (index, page) in new.iter().enumerate() {
                // Objects of its own, so a PDF two notes show is there twice.
                let id = document
                    .new_document
                    .add_object(Object::Dictionary(page.clone()));
                if index == 0 {
                    first_pages.insert(insertion.number, (id, top_of(page)));
                }
                new_after.entry(insertion.after).or_default().push(id);
            }
        }
        for (after, new) in new_after {
            let page = *pages
                .get(&after)
                .ok_or_else(|| io::Error::other("no such page"))?;
            add_pages(&mut document, page, &new)?;
        }
        for &page in pages.values() {
            aim_marks(&mut document, page, &first_pages)?;
        }
        finish_catalog(&mut document, layers)?;
        Ok(Self(document))
    }

    /// Writes the PDF.
    ///
    /// # Errors
    /// I/O errors.
    pub fn write(mut self, out: &mut dyn Write) -> io::Result<()> {
        let mut out = out;
        self.0.save_to(&mut out).map_err(io::Error::other)
    }
}

/// Layers (optional content groups) of the attached PDFs, and those not shown.
/// Without them, a layer that is off would be drawn.
#[derive(Debug, Default)]
struct Layers {
    all: Vec<Object>,
    off: Vec<Object>,
}

/// Moves what the pages of `pdf` draw into `to`, and returns a dictionary for
/// each page, complete but for its parent.
fn import(to: &mut Document, pdf: AttachedPdf, layers: &mut Layers) -> Vec<Dictionary> {
    let AttachedPdf {
        document: mut from,
        pages,
    } = pdf;
    name_font_resources(&mut from);
    let mut new_pages: Vec<Dictionary> = pages.iter().map(|&page| flattened(&from, page)).collect();
    let (all, off) = layers_of(&from);

    let mut todo = Vec::new();
    for page in &new_pages {
        page.iter().for_each(|(_, value)| refs(value, &mut todo));
    }
    let mut keep = BTreeSet::new();
    while let Some(id) = todo.pop() {
        if keep.contains(&id) {
            continue;
        }
        let Some(object) = from.objects.get_mut(&id) else {
            continue;
        };
        if is_structure(object) {
            continue;
        }
        if let Object::Dictionary(dictionary)
        | Object::Stream(lopdf::Stream {
            dict: dictionary, ..
        }) = object
        {
            for key in LEFT_BEHIND {
                dictionary.remove(key);
            }
        }
        keep.insert(id);
        refs(object, &mut todo);
    }

    let new_ids: HashMap<ObjectId, ObjectId> =
        keep.iter().map(|&id| (id, to.new_object_id())).collect();
    for (id, new) in &new_ids {
        if let Some(mut object) = from.objects.remove(id) {
            renumber(&mut object, &new_ids);
            to.objects.insert(*new, object);
        }
    }
    for page in &mut new_pages {
        page.iter_mut()
            .for_each(|(_, value)| renumber(value, &new_ids));
    }
    let moved = |ids: Vec<ObjectId>| {
        ids.into_iter()
            .filter_map(|id| new_ids.get(&id).copied().map(Object::Reference))
            .collect::<Vec<_>>()
    };
    layers.all.extend(moved(all));
    layers.off.extend(moved(off));
    new_pages
}

/// Whether `object` is a page or the tree of pages, which nothing a page draws
/// needs and which would bring all other pages along.
fn is_structure(object: &Object) -> bool {
    object
        .as_dict()
        .and_then(|dictionary| dictionary.get(b"Type")?.as_name())
        .is_ok_and(|name| matches!(name, b"Page" | b"Pages" | b"Catalog"))
}

/// The page `id` with only what it draws, and nothing left to the page tree:
/// what it inherits is written out, and so are the defaults, as it would
/// inherit from its new place otherwise.
fn flattened(document: &Document, id: ObjectId) -> Dictionary {
    let mut page = dictionary! { "Type" => "Page" };
    let media_box = inherited(document, id, b"MediaBox")
        .unwrap_or_else(|| vec![0.into(), 0.into(), 612.into(), 792.into()].into());
    let crop_box = inherited(document, id, b"CropBox").unwrap_or_else(|| media_box.clone());
    page.set("MediaBox", media_box);
    page.set("CropBox", crop_box);
    page.set(
        "Rotate",
        inherited(document, id, b"Rotate").unwrap_or_else(|| 0.into()),
    );
    page.set(
        "Resources",
        inherited(document, id, b"Resources")
            .unwrap_or_else(|| Object::Dictionary(Dictionary::new())),
    );
    if let Ok(from) = document.get_dictionary(id) {
        for key in ["Contents", "Group", "UserUnit"] {
            if let Ok(value) = from.get(key.as_bytes()) {
                page.set(key, value.clone());
            }
        }
    }
    let kept: Vec<Object> = annotations(document, id)
        .iter()
        .filter_map(|(_, annotation)| kept_annotation(document, annotation))
        .map(Object::Dictionary)
        .collect();
    if !kept.is_empty() {
        page.set("Annots", kept);
    }
    page
}

/// The value of `key` for the page `id`, its own or that of the tree above it.
fn inherited(document: &Document, id: ObjectId, key: &[u8]) -> Option<Object> {
    let mut at = Some(id);
    for _ in 0..MAX_DEPTH {
        let dictionary = document.get_dictionary(at?).ok()?;
        match dictionary.get(key) {
            Ok(Object::Null) | Err(_) => {}
            Ok(value) => return Some(value.clone()),
        }
        at = dictionary
            .get(b"Parent")
            .and_then(Object::as_reference)
            .ok();
    }
    None
}

/// What stays of an annotation of an attached PDF (ADR-0071 rule 7): a link to
/// the web, and what a form field, a comment or a signature draws, as a stamp
/// that does nothing. `None` for all others.
fn kept_annotation(document: &Document, annotation: &Dictionary) -> Option<Dictionary> {
    let subtype = value(document, annotation, b"Subtype")?.as_name().ok()?;
    let rect = value(document, annotation, b"Rect")?.clone();
    let flags = value(document, annotation, b"F")
        .and_then(|flags| flags.as_i64().ok())
        .unwrap_or(0);
    if flags & (HIDDEN | NO_VIEW) != 0 {
        return None;
    }
    match subtype {
        b"Link" => {
            let address = address_of(document, annotation)?;
            let text = String::from_utf8_lossy(&address).to_ascii_lowercase();
            if !["http://", "https://", "mailto:"]
                .iter()
                .any(|scheme| text.starts_with(scheme))
            {
                return None;
            }
            let mut link = dictionary! {
                "Type" => "Annot",
                "Subtype" => "Link",
                "Rect" => rect,
                "A" => dictionary! {
                    "S" => "URI",
                    "URI" => Object::string_literal(address),
                },
            };
            // Without them a link is drawn with a black frame.
            for key in ["Border", "BS", "C", "QuadPoints"] {
                if let Ok(value) = annotation.get(key.as_bytes()) {
                    link.set(key, value.clone());
                }
            }
            Some(link)
        }
        b"Popup" | b"FileAttachment" | b"Sound" => None,
        _ => {
            let appearance = appearance(document, annotation)?;
            let stay = flags & (PRINTED | NO_ZOOM | NO_ROTATE);
            Some(dictionary! {
                "Type" => "Annot",
                "Subtype" => "Stamp",
                "Rect" => rect,
                "F" => stay | READ_ONLY | LOCKED,
                "AP" => dictionary! { "N" => Object::Reference(appearance) },
            })
        }
    }
}

/// The drawing of an annotation as it is now: a box ticked or not.
fn appearance(document: &Document, annotation: &Dictionary) -> Option<ObjectId> {
    let appearances = value(document, annotation, b"AP")?.as_dict().ok()?;
    let normal = appearances.get(b"N").ok()?;
    let reference = match value(document, appearances, b"N")? {
        Object::Dictionary(states) => {
            let state = value(document, annotation, b"AS")?.as_name().ok()?;
            states.get(state).ok()?
        }
        _ => normal,
    };
    let (id, object) = document.dereference(reference).ok()?;
    object.as_stream().ok()?;
    id
}

/// Gives the drawings of form fields the fonts of their form where they name
/// none of their own: the form itself stays behind.
fn name_font_resources(document: &mut Document) {
    let Some(resources) = document
        .catalog()
        .ok()
        .and_then(|catalog| value(document, catalog, b"AcroForm"))
        .and_then(|form| form.as_dict().ok())
        .and_then(|form| form.get(b"DR").ok())
        .cloned()
    else {
        return;
    };
    let drawings: Vec<ObjectId> = document
        .page_iter()
        .flat_map(|page| annotations(document, page))
        .filter_map(|(_, annotation)| appearance(document, &annotation))
        .collect();
    for id in drawings {
        if let Some(Object::Stream(drawing)) = document.objects.get_mut(&id)
            && !drawing.dict.has(b"Resources")
        {
            drawing.dict.set("Resources", resources.clone());
        }
    }
}

/// All layers of an attached PDF, and those it does not show at first.
fn layers_of(document: &Document) -> (Vec<ObjectId>, Vec<ObjectId>) {
    let Some(properties) = document
        .catalog()
        .ok()
        .and_then(|catalog| value(document, catalog, b"OCProperties"))
        .and_then(|properties| properties.as_dict().ok())
    else {
        return (Vec::new(), Vec::new());
    };
    let ids = |of: &Dictionary, key: &[u8]| -> Vec<ObjectId> {
        value(document, of, key)
            .and_then(|list| list.as_array().ok())
            .map(|list| list.iter().filter_map(|o| o.as_reference().ok()).collect())
            .unwrap_or_default()
    };
    let all = ids(properties, b"OCGs");
    let Some(shown) =
        value(document, properties, b"D").and_then(|configuration| configuration.as_dict().ok())
    else {
        return (all, Vec::new());
    };
    let starts_off = value(document, shown, b"BaseState")
        .and_then(|state| state.as_name().ok())
        .is_some_and(|state| state == b"OFF");
    let off = if starts_off {
        let on = ids(shown, b"ON");
        all.iter().copied().filter(|id| !on.contains(id)).collect()
    } else {
        ids(shown, b"OFF")
    };
    (all, off)
}

/// Puts `new` pages after `page` in the page tree.
fn add_pages(
    document: &mut IncrementalDocument,
    page: ObjectId,
    new: &[ObjectId],
) -> io::Result<()> {
    let parent = document
        .get_prev_documents()
        .get_dictionary(page)
        .and_then(|page| page.get(b"Parent")?.as_reference())
        .map_err(io::Error::other)?;
    for id in new {
        document
            .new_document
            .get_object_mut(*id)
            .and_then(Object::as_dict_mut)
            .map_err(io::Error::other)?
            .set("Parent", parent);
    }
    let node = changed(document, parent)?;
    let kids = node
        .get_mut(b"Kids")
        .and_then(Object::as_array_mut)
        .map_err(io::Error::other)?;
    let at = kids
        .iter()
        .position(|kid| kid.as_reference().ok() == Some(page))
        .ok_or_else(|| io::Error::other("a page is not where its tree says"))?;
    kids.splice(at + 1..=at, new.iter().map(|&id| Object::Reference(id)));
    let more = i64::try_from(new.len()).map_err(io::Error::other)?;
    let mut above = Some(parent);
    for _ in 0..MAX_DEPTH {
        let Some(id) = above else {
            return Ok(());
        };
        let node = changed(document, id)?;
        let count = node
            .get(b"Count")
            .and_then(Object::as_i64)
            .map_err(io::Error::other)?;
        node.set("Count", count + more);
        above = node.get(b"Parent").and_then(Object::as_reference).ok();
    }
    Err(io::Error::other("the tree of pages has no end"))
}

/// The dictionary `id` of the exported document, to be changed.
fn changed(document: &mut IncrementalDocument, id: ObjectId) -> io::Result<&mut Dictionary> {
    document
        .opt_clone_object_to_new_document(id)
        .map_err(io::Error::other)?;
    document
        .new_document
        .get_object_mut(id)
        .and_then(Object::as_dict_mut)
        .map_err(io::Error::other)
}

/// Lets the marks on `page` go to the first page added for their number, given
/// with the height it is shown from; a mark without one is taken away.
fn aim_marks(
    document: &mut IncrementalDocument,
    page: ObjectId,
    first_pages: &HashMap<usize, (ObjectId, Object)>,
) -> io::Result<()> {
    let previous = document.get_prev_documents();
    let found = annotations(previous, page);
    if !found.iter().any(|a| mark_of(previous, a).is_some()) {
        return Ok(());
    }
    let mut kept: Vec<Object> = Vec::with_capacity(found.len());
    let mut aimed = Vec::new();
    for (id, annotation) in found {
        match mark_of(previous, &(id, annotation.clone())) {
            None => kept.push(id.map_or(Object::Dictionary(annotation), Object::Reference)),
            Some(mark) => {
                if let Some((first, top)) = first_pages.get(&mark.number()) {
                    let mut link = annotation;
                    link.remove(b"A");
                    link.set(
                        "Dest",
                        vec![
                            Object::Reference(*first),
                            Object::Name(b"XYZ".to_vec()),
                            Object::Null,
                            top.clone(),
                            Object::Null,
                        ],
                    );
                    aimed.push(link);
                }
            }
        }
    }
    for link in aimed {
        let id = document.new_document.add_object(link);
        kept.push(Object::Reference(id));
    }
    changed(document, page)?.set("Annots", kept);
    Ok(())
}

/// The top of an added page, to show it from; nothing for a turned one, whose
/// top is a side of its box.
fn top_of(page: &Dictionary) -> Object {
    let turned = page
        .get(b"Rotate")
        .and_then(Object::as_i64)
        .is_ok_and(|turn| turn != 0);
    let top = page
        .get(b"CropBox")
        .and_then(Object::as_array)
        .ok()
        .filter(|_| !turned)
        .and_then(|rect| {
            let y = |index: usize| rect.get(index)?.as_float().ok();
            Some(y(1)?.max(y(3)?))
        });
    top.map_or(Object::Null, |top| Object::Real(f64::from(top)))
}

/// Tells the exported document of the layers that came with the pages, and
/// that it can hold what a PDF of today can: the print path writes PDF 1.3.
fn finish_catalog(document: &mut IncrementalDocument, layers: Layers) -> io::Result<()> {
    let catalog = document
        .get_prev_documents()
        .trailer
        .get(b"Root")
        .and_then(Object::as_reference)
        .map_err(io::Error::other)?;
    let catalog = changed(document, catalog)?;
    catalog.set("Version", "1.7");
    if !layers.all.is_empty() {
        catalog.set(
            "OCProperties",
            dictionary! {
                "OCGs" => layers.all,
                "D" => dictionary! { "OFF" => layers.off },
            },
        );
    }
    Ok(())
}

/// An annotation, with its number if it has one.
type Annotation = (Option<ObjectId>, Dictionary);

/// The annotations of `page`.
fn annotations(document: &Document, page: ObjectId) -> Vec<Annotation> {
    let Some(list) = document
        .get_dictionary(page)
        .ok()
        .and_then(|page| value(document, page, b"Annots"))
        .and_then(|list| list.as_array().ok())
    else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|annotation| {
            let (id, annotation) = document.dereference(annotation).ok()?;
            Some((id, annotation.as_dict().ok()?.clone()))
        })
        .collect()
}

/// The mark an annotation is, if it is one.
fn mark_of(document: &Document, (_, annotation): &Annotation) -> Option<Mark> {
    Mark::of(&address_of(document, annotation)?)
}

/// The web address a link goes to.
fn address_of(document: &Document, link: &Dictionary) -> Option<Vec<u8>> {
    let action = value(document, link, b"A")?.as_dict().ok()?;
    if value(document, action, b"S")?.as_name().ok()? != b"URI" {
        return None;
    }
    let address = value(document, action, b"URI")?.as_str().ok()?;
    Some(address.to_vec())
}

/// The value of `key`, looked up if it is a reference.
fn value<'d>(document: &'d Document, of: &'d Dictionary, key: &[u8]) -> Option<&'d Object> {
    let (_, object) = document.dereference(of.get(key).ok()?).ok()?;
    Some(object)
}

/// The objects `object` refers to.
fn refs(object: &Object, out: &mut Vec<ObjectId>) {
    match object {
        Object::Reference(id) => out.push(*id),
        Object::Array(values) => values.iter().for_each(|value| refs(value, out)),
        Object::Dictionary(dictionary)
        | Object::Stream(lopdf::Stream {
            dict: dictionary, ..
        }) => dictionary.iter().for_each(|(_, value)| refs(value, out)),
        _ => {}
    }
}

/// Gives the references in `object` their new numbers; one to what stayed
/// behind becomes null.
fn renumber(object: &mut Object, new: &HashMap<ObjectId, ObjectId>) {
    match object {
        Object::Reference(id) => match new.get(id) {
            Some(new) => *id = *new,
            None => *object = Object::Null,
        },
        Object::Array(values) => values.iter_mut().for_each(|value| renumber(value, new)),
        Object::Dictionary(dictionary)
        | Object::Stream(lopdf::Stream {
            dict: dictionary, ..
        }) => dictionary
            .iter_mut()
            .for_each(|(_, value)| renumber(value, new)),
        _ => {}
    }
}
