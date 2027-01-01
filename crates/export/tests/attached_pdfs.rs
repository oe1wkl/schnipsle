// SPDX-License-Identifier: Apache-2.0
//! PDFs a note shows, in every format (ADR-0071). The PDFs are made here, each
//! page of a width of its own, so a test can tell them apart in the export. On
//! a Mac the added pages are also drawn and read with `PDFKit`, which must find
//! them as they were.

use std::cell::RefCell;
use std::fs;
use std::io;
use std::path::Path;

use lopdf::content::Content;
use lopdf::{
    Dictionary, Document, EncryptionState, EncryptionVersion, Object, ObjectId, Permissions,
    Stream, dictionary,
};
use schnipsle_core::vault::Vault;
use schnipsle_export::{
    Anchor, AnchorKind, ConversionJob, Converted, Converter, Exporter as _, Format, HtmlExporter,
    Input, Layout, Line, OdtExporter, Options, PandocExporter, Paper, PdfExporter, Place, PrintJob,
    Printer, ProblemKind, Report, Warning, pdfs_to_download, shows_pdfs,
};

/// The width of a page the printer made.
const PRINTED: i64 = 595;

fn options(layout: Layout) -> Options {
    Options {
        layout,
        keep_tag_line: false,
        abc_source: false,
        paper: Paper::A4,
        contents: false,
        page_numbers: false,
        attached_pages: true,
        for_print: false,
    }
}

fn input(notes: &[&str]) -> Input {
    Input {
        notes: notes.iter().map(|&n| n.to_owned()).collect(),
        name: Some("All".to_owned()),
        scores: Vec::new(),
        book: false,
    }
}

/// A PDF with a page for each of `widths`, which says its width. The tree of
/// pages holds what a page may inherit.
struct Pdf {
    document: Document,
    tree: ObjectId,
    catalog: ObjectId,
    pages: Vec<ObjectId>,
}

impl Pdf {
    fn new(widths: &[i64]) -> Self {
        let mut document = Document::with_version("1.5");
        let tree = document.new_object_id();
        let font = document.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Helvetica",
        });
        let pages: Vec<ObjectId> = widths
            .iter()
            .map(|&width| {
                let text = format!("BT /F1 24 Tf 40 300 Td (Width {width}) Tj ET");
                let contents =
                    document.add_object(Stream::new(Dictionary::new(), text.into_bytes()));
                document.add_object(dictionary! {
                    "Type" => "Page",
                    "Parent" => tree,
                    "MediaBox" => vec![0.into(), 0.into(), width.into(), 400.into()],
                    "Contents" => contents,
                })
            })
            .collect();
        document.set_object(
            tree,
            dictionary! {
                "Type" => "Pages",
                "Kids" => pages.iter().map(|&p| p.into()).collect::<Vec<Object>>(),
                "Count" => i64::try_from(pages.len()).unwrap(),
                "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
            },
        );
        let catalog = document.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree });
        document.trailer.set("Root", catalog);
        document.trailer.set(
            "ID",
            vec![
                Object::string_literal("0123456789abcdef"),
                Object::string_literal("0123456789abcdef"),
            ],
        );
        Self {
            document,
            tree,
            catalog,
            pages,
        }
    }

    fn set(&mut self, id: ObjectId, key: &str, value: impl Into<Object>) {
        self.document
            .get_dictionary_mut(id)
            .unwrap()
            .set(key, value);
    }

    /// Adds an annotation to the first page.
    fn annotate(&mut self, annotation: Dictionary) {
        let id = self.document.add_object(annotation);
        let page = self.document.get_dictionary_mut(self.pages[0]).unwrap();
        let mut all = page
            .get(b"Annots")
            .and_then(Object::as_array)
            .cloned()
            .unwrap_or_default();
        all.push(id.into());
        page.set("Annots", all);
    }

    /// A drawing of a square, as an annotation has.
    fn drawing(&mut self) -> ObjectId {
        self.document.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Form",
                "BBox" => vec![0.into(), 0.into(), 20.into(), 20.into()],
            },
            b"1 0 0 rg 0 0 20 20 re f".to_vec(),
        ))
    }

    fn encrypt(&mut self, user_password: &str, permissions: Permissions) {
        let state = EncryptionState::try_from(EncryptionVersion::V2 {
            document: &self.document,
            owner_password: "owner",
            user_password,
            key_length: 128,
            permissions,
        })
        .unwrap();
        self.document.encrypt(&state).unwrap();
    }

    fn bytes(mut self) -> Vec<u8> {
        let mut out = Vec::new();
        self.document.save_to(&mut out).unwrap();
        out
    }
}

fn pdf(widths: &[i64]) -> Vec<u8> {
    Pdf::new(widths).bytes()
}

fn vault(dir: &Path, notes: &[(&str, &str)], files: &[(&str, &[u8])]) -> Vault {
    let root = dir.join("vault");
    fs::create_dir_all(&root).unwrap();
    let vault = Vault::create(&root).unwrap();
    for (file, bytes) in files {
        fs::write(root.join("notes").join(file), bytes).unwrap();
    }
    for (name, text) in notes {
        vault.create_note(name, text).unwrap();
    }
    vault
}

/// Prints a page per note, and one more for a table of contents, and finds each
/// link on the page of its note, as on iOS; those with `lost` in their address
/// it does not find.
#[derive(Default)]
struct PagePerNote {
    lost: Option<&'static str>,
    html: RefCell<String>,
}

impl Printer for &PagePerNote {
    fn print(&self, job: PrintJob) -> io::Result<Vec<u8>> {
        let pages = job.html.matches("<section ").count() + job.html.matches("<nav ").count();
        self.html.replace(job.html);
        Ok(pdf(&vec![PRINTED; pages]))
    }

    fn find_anchors(
        &self,
        _pdf: &[u8],
        anchors: &[Anchor],
    ) -> Option<io::Result<Vec<Option<Place>>>> {
        let contents = usize::from(self.html.borrow().contains("<nav "));
        let mut notes = 0;
        let mut top = 800.0;
        let places = anchors
            .iter()
            .map(|anchor| {
                let href = match &anchor.kind {
                    AnchorKind::Target { id } => {
                        notes += usize::from(id.starts_with("note-"));
                        None
                    }
                    AnchorKind::Link { href, .. } => Some(href),
                };
                top -= 14.0;
                let lost = self
                    .lost
                    .zip(href)
                    .is_some_and(|(l, href)| href.contains(l));
                (!lost).then(|| Place {
                    lines: vec![Line {
                        page: (notes + contents).max(1) - 1,
                        rect: [60.0, top - 12.0, 300.0, top],
                    }],
                })
            })
            .collect();
        Some(Ok(places))
    }
}

struct Exported {
    report: Report,
    bytes: Vec<u8>,
    document: Document,
    html: String,
}

impl Exported {
    /// The widths of its pages, by which a test knows them.
    fn widths(&self) -> Vec<i64> {
        self.document
            .page_iter()
            .map(|page| {
                let page = self.document.get_dictionary(page).unwrap();
                let bounds = page.get(b"MediaBox").unwrap().as_array().unwrap();
                bounds[2].as_i64().unwrap()
            })
            .collect()
    }

    /// The pages the links on page `number` go to, and the addresses of others.
    fn links(&self, number: u32) -> Vec<String> {
        let pages = self.document.get_pages();
        self.document
            .get_page_annotations(pages[&number])
            .unwrap()
            .into_iter()
            .map(|annotation| {
                if let Ok(to) = annotation.get(b"Dest") {
                    let to = to.as_array().unwrap()[0].as_reference().unwrap();
                    let (number, _) = pages.iter().find(|(_, id)| **id == to).unwrap();
                    return format!("page {number}");
                }
                let action = annotation.get(b"A").unwrap();
                let (_, action) = self.document.dereference(action).unwrap();
                let address = action.as_dict().unwrap().get(b"URI").unwrap();
                String::from_utf8(address.as_str().unwrap().to_vec()).unwrap()
            })
            .collect()
    }

    /// The numbers drawn on page `number`.
    fn labels(&self, number: u32) -> Vec<String> {
        let id = self.document.get_pages()[&number];
        let mut labels = Vec::new();
        for contents in self.document.get_page_contents(id) {
            let stream = self.document.get_object(contents).unwrap();
            let content = Content::decode(&stream.as_stream().unwrap().content).unwrap();
            for operation in content.operations {
                if operation.operator == "Tj" {
                    let text = operation.operands[0].as_str().unwrap();
                    labels.push(String::from_utf8(text.to_vec()).unwrap());
                }
            }
        }
        labels.retain(|label| label.chars().all(|c| c.is_ascii_digit()));
        labels
    }
}

fn export(vault: &Vault, notes: &[&str], options: Options, printer: &PagePerNote) -> Exported {
    let dir = tempfile::tempdir().unwrap();
    let to = dir.path().join("out.pdf");
    let report = PdfExporter::new(printer)
        .export(vault, &input(notes), &options, &to)
        .unwrap();
    let bytes = fs::read(&to).unwrap();
    Exported {
        report,
        document: Document::load_mem(&bytes).unwrap(),
        bytes,
        html: printer.html.borrow().clone(),
    }
}

fn kinds(report: &Report) -> Vec<ProblemKind> {
    report.problems.iter().map(|p| p.kind).collect()
}

fn contains(bytes: &[u8], text: &str) -> bool {
    bytes.windows(text.len()).any(|w| w == text.as_bytes())
}

#[test]
fn the_pages_follow_their_note_and_are_counted() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(
        dir.path(),
        &[
            (
                "one.md",
                "# One\n\n![Plan](a.pdf) and ![Bill](b.pdf)\n\nAgain: ![Plan](a.pdf)\n",
            ),
            ("two.md", "# Two\n\nNo PDF, but [a link](a.pdf).\n"),
            ("three.md", "# Three\n\n![](b.pdf)\n"),
        ],
        &[("a.pdf", &pdf(&[301, 302])), ("b.pdf", &pdf(&[311]))],
    );
    let mut options = options(Layout::SingleFile);
    options.contents = true;
    let printer = PagePerNote::default();
    let done = export(&vault, &["one.md", "two.md", "three.md"], options, &printer);

    assert_eq!(
        done.widths(),
        [PRINTED, PRINTED, 301, 302, 311, PRINTED, PRINTED, 311]
    );
    assert_eq!(done.report.warnings, []);
    // A plain link is as before.
    assert_eq!(kinds(&done.report), [ProblemKind::AttachmentNotIncluded]);

    // The contents name the pages the notes are on, the numbers count the added
    // pages, which show none.
    assert_eq!(done.labels(1), ["1", "2", "6", "7"]);
    assert_eq!(done.labels(2), ["2"]);
    for added in [3, 4, 5, 8] {
        assert_eq!(done.labels(added), [""; 0], "page {added}");
    }
    assert_eq!(done.labels(6), ["6"]);
    assert_eq!(done.labels(7), ["7"]);

    // Where the note shows it, and in the line at the end.
    assert_eq!(
        done.links(2),
        ["page 3", "page 5", "page 3", "page 3", "page 5"]
    );
    assert_eq!(done.links(7), ["page 8", "page 8"]);
    // No link that works leads to a mark. The printed revision, which the file
    // still holds, has them.
    for page in 1..=8 {
        let links = done.links(page);
        assert!(!links.iter().any(|l| l.contains("invalid")), "{links:?}");
    }
    assert!(done.html.contains("Plan (2 pages)</a> and"));
    assert!(done.html.contains("Bill (1 page)</a>"));
    assert!(done.html.contains("PDF (1 page)</a>"));
    assert!(done.html.contains("On the following pages: <a "));
    assert!(!done.html.contains("<h1>PDF"));
}

#[test]
fn a_note_of_only_a_pdf_keeps_its_title() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(
        dir.path(),
        &[("bill.md", "![Bill](b.pdf)\n"), ("two.md", "# Two\n")],
        &[("b.pdf", &pdf(&[311]))],
    );
    let printer = PagePerNote::default();
    let done = export(
        &vault,
        &["bill.md", "two.md"],
        options(Layout::SingleFile),
        &printer,
    );
    assert_eq!(done.widths(), [PRINTED, 311, PRINTED]);
    assert!(!done.html.contains("<h1><a"), "{}", done.html);
}

#[test]
fn a_file_per_note_has_the_pages_of_its_note() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(
        dir.path(),
        &[
            ("one.md", "# One\n\n![Plan](a.pdf)\n"),
            ("two.md", "# Two\n\n![Plan](a.pdf)\n"),
            ("three.md", "# Three\n"),
        ],
        &[("a.pdf", &pdf(&[301, 302]))],
    );
    let to = dir.path().join("out");
    let printer = PagePerNote::default();
    PdfExporter::new(&printer)
        .export(
            &vault,
            &input(&["one.md", "two.md", "three.md"]),
            &options(Layout::FilePerNote),
            &to,
        )
        .unwrap();
    for (file, pages) in [("One.pdf", 3), ("Two.pdf", 3), ("Three.pdf", 1)] {
        let document = Document::load(to.join(file)).unwrap();
        assert_eq!(document.get_pages().len(), pages, "{file}");
    }
}

#[test]
fn without_the_end_of_the_note_the_pages_go_to_the_end() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(
        dir.path(),
        &[
            ("one.md", "# One\n\n![Plan](a.pdf)\n"),
            ("two.md", "# Two\n"),
        ],
        &[("a.pdf", &pdf(&[301]))],
    );
    let printer = PagePerNote {
        lost: Some("/end/"),
        ..PagePerNote::default()
    };
    let done = export(
        &vault,
        &["one.md", "two.md"],
        options(Layout::SingleFile),
        &printer,
    );
    assert_eq!(done.widths(), [PRINTED, PRINTED, 301]);
    assert!(done.report.warnings.contains(&Warning::AttachedPagesAtEnd {
        title: "All".to_owned(),
        count: 1
    }));
}

/// A printer whose PDF cannot be read.
struct Broken;

impl Printer for Broken {
    fn print(&self, _job: PrintJob) -> io::Result<Vec<u8>> {
        Ok(b"%PDF-broken".to_vec())
    }
}

#[test]
fn if_adding_fails_the_document_is_written_without() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(
        dir.path(),
        &[("one.md", "# One\n\n![Plan](a.pdf)\n")],
        &[("a.pdf", &pdf(&[301]))],
    );
    let to = dir.path().join("out.pdf");
    let report = PdfExporter::new(Broken)
        .export(
            &vault,
            &input(&["one.md"]),
            &options(Layout::SingleFile),
            &to,
        )
        .unwrap();
    assert_eq!(fs::read(&to).unwrap(), b"%PDF-broken");
    assert!(matches!(
        report.warnings.as_slice(),
        [Warning::AttachedPagesFailed { title, .. }] if title == "One"
    ));
}

#[test]
fn a_pdf_that_does_not_allow_it_is_reported() {
    let locked = |password: &str, permissions| {
        let mut pdf = Pdf::new(&[301]);
        pdf.encrypt(password, permissions);
        pdf.bytes()
    };
    let all = Permissions::all();
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(
        dir.path(),
        &[(
            "one.md",
            "# One\n\n![A](password.pdf)\n\n![B](copy.pdf)\n\n![C](assemble.pdf)\n\n\
             ![D](damaged.pdf)\n\n![E](free.pdf)\n\n![F](gone.pdf)\n\n![G](cloud.pdf)\n",
        )],
        &[
            ("password.pdf", &locked("secret", all)),
            ("copy.pdf", &locked("", all - Permissions::COPYABLE)),
            ("assemble.pdf", &locked("", all - Permissions::ASSEMBLABLE)),
            ("damaged.pdf", b"no PDF"),
            ("free.pdf", &locked("", all)),
            (".cloud.pdf.icloud", b""),
        ],
    );
    let printer = PagePerNote::default();
    let done = export(&vault, &["one.md"], options(Layout::SingleFile), &printer);
    assert_eq!(done.widths(), [PRINTED, 301], "only the free one");
    assert!(!done.document.is_encrypted());
    assert!(contains(&done.bytes, "Width 301"), "decrypted");
    assert_eq!(
        kinds(&done.report),
        [
            ProblemKind::PdfNeedsPassword,
            ProblemKind::PdfProtected,
            ProblemKind::PdfProtected,
            ProblemKind::PdfDamaged,
            ProblemKind::PictureMissing,
            ProblemKind::PdfNotDownloaded,
        ]
    );
    assert!(done.html.contains("[G]"));
}

#[test]
fn a_print_holds_the_pages_a_pdf_allows_to_print() {
    let locked = |width, password: &str, permissions| {
        let mut pdf = Pdf::new(&[width]);
        pdf.encrypt(password, permissions);
        pdf.bytes()
    };
    let print = Permissions::PRINTABLE | Permissions::PRINTABLE_IN_HIGH_QUALITY;
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(
        dir.path(),
        &[(
            "one.md",
            "# One\n\n![A](print.pdf)\n\n![B](draft.pdf)\n\n![C](nothing.pdf)\n\n\
             ![D](password.pdf)\n\n![E](copy.pdf)\n",
        )],
        &[
            ("print.pdf", &locked(301, "", print)),
            ("draft.pdf", &locked(302, "", Permissions::PRINTABLE)),
            ("nothing.pdf", &locked(303, "", Permissions::empty())),
            ("password.pdf", &locked(304, "secret", print)),
            ("copy.pdf", &locked(305, "", Permissions::all() - print)),
        ],
    );
    let printer = PagePerNote::default();
    let mut options = options(Layout::SingleFile);
    let kept = export(&vault, &["one.md"], options, &printer);
    assert_eq!(kept.widths(), [PRINTED, 305], "only what may be copied");

    options.for_print = true;
    let on_paper = export(&vault, &["one.md"], options, &printer);
    assert_eq!(on_paper.widths(), [PRINTED, 301]);
    assert!(contains(&on_paper.bytes, "Width 301"), "decrypted");
    assert_eq!(
        kinds(&on_paper.report),
        [
            ProblemKind::PdfProtected,
            ProblemKind::PdfProtected,
            ProblemKind::PdfNeedsPassword,
            ProblemKind::PdfProtected,
        ]
    );
}

#[test]
#[allow(clippy::too_many_lines)] // the PDF it makes
fn a_page_keeps_what_it_inherits_and_loses_what_acts() {
    let mut source = Pdf::new(&[301, 302]);
    let (tree, catalog, first) = (source.tree, source.catalog, source.pages[0]);
    source.set(tree, "Rotate", 90);
    source.set(
        tree,
        "CropBox",
        vec![10.into(), 20.into(), 200.into(), 300.into()],
    );
    source.set(
        catalog,
        "OpenAction",
        dictionary! { "S" => "JavaScript", "JS" => Object::string_literal("alert(1)") },
    );
    source.set(
        first,
        "AA",
        dictionary! { "O" => dictionary! { "S" => "JavaScript", "JS" => Object::string_literal("alert(2)") } },
    );
    let drawing = source.drawing();
    let rect = |x: i64| -> Object { vec![x.into(), 40.into(), (x + 20).into(), 60.into()].into() };
    let web = |address: &str| {
        dictionary! { "S" => "URI", "URI" => Object::string_literal(address) }
    };
    let second = source.pages[1];
    for annotation in [
        dictionary! { "Subtype" => "Link", "Rect" => rect(20), "A" => web("https://example.com/") },
        dictionary! { "Subtype" => "Link", "Rect" => rect(40), "A" => web("javascript:alert(3)") },
        dictionary! { "Subtype" => "Link", "Rect" => rect(60), "Dest" => vec![second.into(), "Fit".into()] },
        // A box that is ticked, and one whose state has no drawing.
        dictionary! {
            "Subtype" => "Widget", "Rect" => rect(80), "F" => 4, "AS" => "Yes",
            "AP" => dictionary! { "N" => dictionary! { "Yes" => drawing } },
            "AA" => dictionary! { "U" => web("https://example.com/act") },
        },
        dictionary! {
            "Subtype" => "Widget", "Rect" => rect(100), "F" => 4, "AS" => "Off",
            "AP" => dictionary! { "N" => dictionary! { "Yes" => drawing } },
        },
        dictionary! {
            "Subtype" => "Highlight", "Rect" => rect(120), "F" => 4,
            "AP" => dictionary! { "N" => drawing },
        },
        // Hidden, and without a drawing of its own.
        dictionary! {
            "Subtype" => "FreeText", "Rect" => rect(140), "F" => 2,
            "AP" => dictionary! { "N" => drawing },
        },
        dictionary! { "Subtype" => "Highlight", "Rect" => rect(160) },
    ] {
        source.annotate(annotation);
    }
    // A layer that is off.
    let shown = source
        .document
        .add_object(dictionary! { "Type" => "OCG", "Name" => Object::string_literal("Shown") });
    let hidden = source
        .document
        .add_object(dictionary! { "Type" => "OCG", "Name" => Object::string_literal("Hidden") });
    source.set(
        catalog,
        "OCProperties",
        dictionary! {
            "OCGs" => vec![shown.into(), hidden.into()],
            "D" => dictionary! { "OFF" => vec![hidden.into()] },
        },
    );
    source.set(
        first,
        "Resources",
        dictionary! { "Properties" => dictionary! { "A" => shown, "B" => hidden } },
    );

    let dir = tempfile::tempdir().unwrap();
    let vault = vault(
        dir.path(),
        &[("one.md", "# One\n\n![Plan](a.pdf)\n")],
        &[("a.pdf", &source.bytes())],
    );
    let printer = PagePerNote::default();
    let done = export(&vault, &["one.md"], options(Layout::SingleFile), &printer);
    assert_eq!(done.widths(), [PRINTED, 301, 302]);

    let document = &done.document;
    let pages = document.get_pages();
    for added in [2, 3] {
        let page = document.get_dictionary(pages[&added]).unwrap();
        assert_eq!(page.get(b"Rotate").unwrap().as_i64().unwrap(), 90);
        let crop = page.get(b"CropBox").unwrap().as_array().unwrap();
        assert_eq!(crop[2].as_i64().unwrap(), 200);
    }
    for gone in ["alert(", "JavaScript", "/act", "/AA", "/Widget"] {
        assert!(!contains(&done.bytes, gone), "{gone}");
    }
    let kept: Vec<String> = document
        .get_page_annotations(pages[&2])
        .unwrap()
        .iter()
        .map(|annotation| {
            let subtype = annotation.get(b"Subtype").unwrap().as_name().unwrap();
            let rect = annotation.get(b"Rect").unwrap().as_array().unwrap();
            format!(
                "{} {}",
                String::from_utf8_lossy(subtype),
                rect[0].as_i64().unwrap()
            )
        })
        .collect();
    assert_eq!(kept, ["Link 20", "Stamp 80", "Stamp 120"]);

    let layers = document.catalog().unwrap().get(b"OCProperties").unwrap();
    let layers = layers.as_dict().unwrap();
    assert_eq!(layers.get(b"OCGs").unwrap().as_array().unwrap().len(), 2);
    let off = layers.get(b"D").unwrap().as_dict().unwrap();
    let off = off.get(b"OFF").unwrap().as_array().unwrap();
    let off = document.get_dictionary(off[0].as_reference().unwrap());
    let name = off.unwrap().get(b"Name").unwrap().as_str().unwrap();
    assert_eq!(name, b"Hidden");
}

#[test]
fn the_dialog_knows_whether_notes_show_a_pdf_and_which_to_download() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(
        dir.path(),
        &[
            ("book.md", "# Book\n\n- [One](one.md)\n- [Two](two.md)\n"),
            (
                "one.md",
                "# One\n\n[Only a link](a.pdf), `![code](a.pdf)`\n",
            ),
            ("two.md", "# Two\n\n![A](A.PDF) ![Cloud](cloud.pdf)\n"),
        ],
        &[("A.PDF", &pdf(&[301])), (".cloud.pdf.icloud", b"")],
    );
    let mut book = input(&["book.md"]);
    for (input, shows) in [
        (input(&["one.md"]), false),
        (input(&["one.md", "two.md"]), true),
        (input(&["gone.md"]), false),
        (book.clone(), false),
    ] {
        assert_eq!(shows_pdfs(&vault, &input), shows, "{input:?}");
    }
    book.book = true;
    assert!(shows_pdfs(&vault, &book));
    let missing = pdfs_to_download(&vault, &book);
    assert_eq!(
        missing.into_iter().collect::<Vec<_>>(),
        [vault.root().join("notes/cloud.pdf")]
    );
}

/// Says that every conversion worked, and keeps what it was asked.
#[derive(Default)]
struct Asked(RefCell<Vec<ConversionJob>>);

impl Converter for &Asked {
    fn convert(&self, job: &ConversionJob) -> io::Result<Converted> {
        self.0.borrow_mut().push(job.clone());
        Ok(Converted::default())
    }
}

/// What the formats that hold no PDF pages do: on Apple's platforms with
/// pictures, elsewhere as for any other attachment.
#[test]
fn without_a_renderer_the_name_stays() {
    if cfg!(any(target_os = "macos", target_os = "ios")) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(
        dir.path(),
        &[("one.md", "# One\n\n![Plan](a.pdf)\n")],
        &[("a.pdf", &pdf(&[301, 302]))],
    );
    let report = OdtExporter
        .export(
            &vault,
            &input(&["one.md"]),
            &options(Layout::SingleFile),
            &dir.path().join("one.odt"),
        )
        .unwrap();
    assert_eq!(kinds(&report), [ProblemKind::AttachmentNotIncluded]);
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
mod drawn {
    use schnipsle_apple::{pdf_info, pdf_page, pdf_text};

    use super::*;

    #[test]
    fn pdfkit_finds_the_added_pages_as_they_were() {
        let mut source = Pdf::new(&[301, 302, 303]);
        let turned = source.pages[1];
        source.set(turned, "Rotate", 270);
        let cropped = source.pages[2];
        source.set(
            cropped,
            "CropBox",
            vec![20.into(), 250.into(), 250.into(), 390.into()],
        );
        let drawing = source.drawing();
        source.annotate(dictionary! {
            "Type" => "Annot", "Subtype" => "Widget", "FT" => "Btn", "F" => 4, "AS" => "Yes",
            "Rect" => vec![100.into(), 100.into(), 140.into(), 140.into()],
            "AP" => dictionary! { "N" => dictionary! { "Yes" => drawing } },
        });
        let dir = tempfile::tempdir().unwrap();
        let vault = vault(
            dir.path(),
            &[
                ("one.md", "# One\n\n![Plan](a.pdf)\n"),
                ("two.md", "# Two\n"),
            ],
            &[("a.pdf", &source.bytes())],
        );
        let printer = PagePerNote::default();
        let done = export(
            &vault,
            &["one.md", "two.md"],
            options(Layout::SingleFile),
            &printer,
        );
        let merged = dir.path().join("merged.pdf");
        fs::write(&merged, &done.bytes).unwrap();
        let original = vault.root().join("notes/a.pdf");

        let (info, was) = (pdf_info(&merged).unwrap(), pdf_info(&original).unwrap());
        assert_eq!(info.pages.len(), 5);
        assert_eq!(info.pages[1..4], was.pages);
        let (text, text_was) = (pdf_text(&merged).unwrap(), pdf_text(&original).unwrap());
        assert_eq!(text[1..4], text_was);
        assert!(text[1].contains("Width 301"));
        for index in 0..3 {
            let now = pdf_page(&merged, index + 1, 600).unwrap();
            let then = pdf_page(&original, index, 600).unwrap();
            assert!(now.bytes == then.bytes, "page {index} is drawn differently");
        }
    }

    fn one_note(dir: &Path, widths: &[i64]) -> Vault {
        vault(
            dir,
            &[("one.md", "# One\n\nSee ![Plan](a.pdf) here.\n")],
            &[("a.pdf", &pdf(widths))],
        )
    }

    #[test]
    fn without_the_pages_a_pdf_shows_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let vault = one_note(dir.path(), &[301, 302]);
        let mut options = options(Layout::SingleFile);
        options.attached_pages = false;
        let printer = PagePerNote::default();
        let done = export(&vault, &["one.md"], options, &printer);
        assert_eq!(done.widths(), [PRINTED]);
        assert_eq!(kinds(&done.report), [ProblemKind::PdfFirstPageOnly]);
        let html = &done.html;
        assert!(
            html.contains("See<br />") || html.contains("See <br />"),
            "{html}"
        );
        assert!(html.contains("<img src=\"data:image/png;base64,"));
        assert!(html.contains("<em>Plan (2 pages)</em>"));
        assert!(!html.contains("following-pdfs"));
    }

    #[test]
    fn a_pdf_of_one_page_is_whole_as_a_picture() {
        let dir = tempfile::tempdir().unwrap();
        let vault = one_note(dir.path(), &[301]);
        let report = OdtExporter
            .export(
                &vault,
                &input(&["one.md"]),
                &options(Layout::SingleFile),
                &dir.path().join("one.odt"),
            )
            .unwrap();
        assert_eq!(kinds(&report), []);
    }

    #[test]
    fn a_folder_shows_the_first_page_which_opens_the_copy() {
        let dir = tempfile::tempdir().unwrap();
        let vault = one_note(dir.path(), &[301, 302]);
        let to = dir.path().join("out");
        let report = HtmlExporter
            .export(&vault, &input(&["one.md"]), &options(Layout::Folder), &to)
            .unwrap();
        assert_eq!(kinds(&report), []);
        assert_eq!(report.files, ["One.html", "notes/a.pdf", "notes/a.pdf.png"]);
        let html = fs::read_to_string(to.join("One.html")).unwrap();
        assert!(
            html.contains(
                "<a href=\"notes/a.pdf\"><img src=\"notes/a.pdf.png\" alt=\"Plan\" /></a>"
            ),
            "{html}"
        );
    }

    #[test]
    fn an_epub_gets_the_pages_as_pictures_and_docx_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let vault = vault(
            dir.path(),
            &[
                (
                    "one.md",
                    "# One\n\n![Plan](a.pdf), once more ![Plan](a.pdf).[^1]\n\n[^1]: Note.\n",
                ),
                ("two.md", "# Two\n\n![Plan](a.pdf)\n"),
            ],
            &[("a.pdf", &pdf(&[301, 302]))],
        );
        let run = |format, attached_pages| {
            let asked = Asked::default();
            let mut options = options(Layout::SingleFile);
            options.attached_pages = attached_pages;
            let report = PandocExporter::new(format, &asked).export(
                &vault,
                &input(&["one.md", "two.md"]),
                &options,
                &dir.path().join("out"),
            );
            let job = asked.0.borrow()[0].clone();
            (job, report)
        };

        let (job, report) = run(Format::Epub, true);
        assert_eq!(kinds(&report.unwrap()), []);
        assert_eq!(job.pictures.len(), 2, "each page is stored once");
        let text = &job.markdown;
        assert!(
            text.contains(
                "[Plan (2 pages)](#note-one-pdf-1), once more [Plan (2 pages)](#note-one-pdf-1)."
            ),
            "{text}"
        );
        assert!(
            text.contains(
                "![Page 1 of Plan: Width 301](picture-1.png){#note-one-pdf-1}\n\n\
                 ![Page 2 of Plan: Width 302](picture-2.png)\n"
            ),
            "{text}"
        );
        assert!(text.contains("](picture-1.png){#note-two-pdf-1}"), "{text}");

        for (format, asked) in [(Format::Epub, false), (Format::Docx, true)] {
            let (job, report) = run(format, asked);
            assert_eq!(job.pictures.len(), 1);
            assert!(job.markdown.contains("*Plan (2 pages)*"));
            // What stands in for Pandoc makes no DOCX that could be finished.
            if format == Format::Epub {
                assert_eq!(kinds(&report.unwrap()), [ProblemKind::PdfFirstPageOnly; 3]);
            }
        }
    }
}
