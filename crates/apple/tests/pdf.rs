// SPDX-License-Identifier: Apache-2.0
//! The real print path (ADR-0022), read back with `PDFKit`: pages, paper size, title,
//! links, and with the exporter the dates of a note (ADR-0024). The links of iOS
//! put back (ADR-0037) are checked here against those `WebKit` makes on macOS. Not
//! in the test harness, as it needs the main thread.

// The blocks here hold only plain getters on valid objects, one after the other.
#![allow(clippy::multiple_unsafe_ops_per_block)]

#[cfg(target_os = "macos")]
mod macos {
    use std::cell::RefCell;
    use std::io;
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::sync::mpsc;
    use std::thread;
    use std::time::{Duration, Instant};

    use objc2::rc::Retained;
    use objc2::{AnyThread as _, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
    use objc2_foundation::{NSData, NSDate, NSRunLoop, NSString};
    use objc2_pdf_kit::{
        PDFDisplayBox, PDFDocument, PDFDocumentCreationDateAttribute,
        PDFDocumentModificationDateAttribute, PDFDocumentTitleAttribute,
    };
    use schnipsle_apple::{
        AnchorText, PdfPage, WebArchivePage, find_anchors, print_pdf, print_web_archive,
    };
    use schnipsle_core::dates::parse_rfc3339;
    use schnipsle_core::vault::Vault;
    use schnipsle_export::{
        Anchor, Exporter as _, Input, Layout, Line, Options, Paper, PdfExporter, Place, PrintJob,
        Printer, Report,
    };

    const HTML: &str = r##"<!doctype html><html><head><meta charset="utf-8"><style>
        section + section { break-before: page }
        </style></head><body>
        <section id="a"><h1>First</h1><a href="https://example.com/x">web</a>
        <a href="#b">inner</a></section>
        <section id="b"><h1>Second</h1></section>
        </body></html>"##;

    fn page(html: &str) -> PdfPage {
        PdfPage {
            html: html.to_owned(),
            width: 595.0,
            height: 842.0,
            margin: 56.0,
            title: "Grüße & mehr".to_owned(),
        }
    }

    fn run_loop_for_a_moment() {
        NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.02));
    }

    fn print(page: PdfPage) -> io::Result<Vec<u8>> {
        let result = Rc::new(RefCell::new(None));
        let slot = result.clone();
        print_pdf(page, move |r| *slot.borrow_mut() = Some(r));
        let start = Instant::now();
        while result.borrow().is_none() {
            assert!(start.elapsed() < Duration::from_mins(1), "no result");
            run_loop_for_a_moment();
        }
        result.borrow_mut().take().unwrap()
    }

    fn document(bytes: &[u8]) -> Retained<PDFDocument> {
        let data = NSData::with_bytes(bytes);
        // SAFETY: valid data; `None` is handled by the unwrap.
        unsafe { PDFDocument::initWithData(PDFDocument::alloc(), &data) }.unwrap()
    }

    fn title(document: &PDFDocument) -> String {
        // SAFETY: plain getters on a valid document.
        unsafe {
            let attributes = document.documentAttributes().unwrap();
            let title = attributes
                .objectForKey(PDFDocumentTitleAttribute.as_ref())
                .unwrap();
            title.downcast::<NSString>().unwrap().to_string()
        }
    }

    fn pages_and_paper_and_title_and_links() {
        let bytes = print(page(HTML)).unwrap();
        assert!(bytes.starts_with(b"%PDF"));
        let document = document(&bytes);
        assert_eq!(title(&document), "Grüße & mehr");
        // SAFETY: plain getters on a valid document.
        unsafe {
            assert_eq!(document.pageCount(), 2);
            let first = document.pageAtIndex(0).unwrap();
            let size = first.boundsForBox(PDFDisplayBox::MediaBox).size;
            assert!((size.width - 595.0).abs() < 1.0, "{size:?}");
            assert!((size.height - 842.0).abs() < 1.0, "{size:?}");
            assert!(first.string().unwrap().to_string().contains("First"));
            let kinds: Vec<String> = first
                .annotations()
                .iter()
                .filter_map(|annotation| annotation.action())
                .map(|action| action.r#type().to_string())
                .collect();
            assert_eq!(kinds, ["URI", "GoTo"]);
        }
    }

    fn several_jobs_one_after_the_other() {
        for _ in 0..3 {
            let bytes = print(page("<p>Short")).unwrap();
            // SAFETY: a plain getter on a valid document.
            assert_eq!(unsafe { document(&bytes).pageCount() }, 1);
        }
    }

    /// A picture of 40 by 20 pixels, as a PNG file in Base64.
    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAACgAAAAUCAIAAABwJOjsAAAAJElEQVR4nGM4ISc3IIhh1OJRi0ctHrV41OJRi0ctHrV45FgMAFLhLK5mrmiuAAAAAElFTkSuQmCC";

    /// A web archive as an XML property list, with its main page and one
    /// picture at `base`.
    fn web_archive(base: &str) -> Vec<u8> {
        use base64::Engine as _;
        let html = format!(
            "<html><body><h1>Archived heading</h1><img src=\"{base}in.png\" width=200 \
             height=100><img src=\"{base}out.png\" width=200 height=100><link rel=stylesheet \
             href=\"{base}out.css\"></body></html>"
        );
        let encode = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>WebMainResource</key><dict>
<key>WebResourceData</key><data>{}</data>
<key>WebResourceFrameName</key><string></string>
<key>WebResourceMIMEType</key><string>text/html</string>
<key>WebResourceTextEncodingName</key><string>UTF-8</string>
<key>WebResourceURL</key><string>{base}page.html</string>
</dict>
<key>WebSubresources</key><array><dict>
<key>WebResourceData</key><data>{PNG}</data>
<key>WebResourceMIMEType</key><string>image/png</string>
<key>WebResourceURL</key><string>{base}in.png</string>
</dict></array>
</dict></plist>"#,
            encode(html.as_bytes())
        )
        .into_bytes()
    }

    /// A web archive prints with its own picture, and nothing else loads:
    /// a listener at the archive's address sees no connection.
    fn a_web_archive_prints_only_what_it_holds() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let base = format!(
            "http://127.0.0.1:{}/",
            listener.local_addr().unwrap().port()
        );
        let page = WebArchivePage {
            archive: web_archive(&base),
            addresses: vec![format!("{base}page.html"), format!("{base}in.png")],
            width: 595.0,
            height: 842.0,
            margin: 28.0,
            title: "Archived".to_owned(),
        };
        let result = Rc::new(RefCell::new(None));
        let slot = result.clone();
        print_web_archive(page, move |r| *slot.borrow_mut() = Some(r));
        let start = Instant::now();
        while result.borrow().is_none() {
            assert!(start.elapsed() < Duration::from_mins(1), "no result");
            run_loop_for_a_moment();
        }
        let bytes = result.borrow_mut().take().unwrap().unwrap();
        for _ in 0..10 {
            run_loop_for_a_moment();
        }
        assert!(
            listener.accept().is_err(),
            "the print loaded something from the network"
        );
        let document = document(&bytes);
        assert_eq!(title(&document), "Archived");
        // SAFETY: plain getters on a valid document.
        unsafe {
            assert_eq!(document.pageCount(), 1);
            let text = document
                .pageAtIndex(0)
                .unwrap()
                .string()
                .unwrap()
                .to_string();
            assert!(text.contains("Archived heading"), "{text}");
        }
        let images = bytes.windows(13).filter(|w| *w == b"/Subtype /Ima").count();
        assert_eq!(images, 1, "the archived picture, and not the missing one");
    }

    type Request = (PrintJob, mpsc::Sender<io::Result<Vec<u8>>>);

    /// A link annotation: its page, its rectangle, and whether it goes to a web address.
    type Link = (usize, [f64; 4], bool);

    /// Hands the job to the main thread, as the app shell does. With `ios`, it
    /// takes the links out of the PDF, as the print path of iOS leaves none, and
    /// keeps them to compare, then finds the anchors as iOS does.
    struct MainThreadPrinter {
        requests: mpsc::Sender<Request>,
        ios: Option<mpsc::Sender<Vec<Link>>>,
    }

    impl Printer for MainThreadPrinter {
        fn print(&self, job: PrintJob) -> io::Result<Vec<u8>> {
            let (sender, receiver) = mpsc::channel();
            self.requests.send((job, sender)).unwrap();
            let pdf = receiver.recv().unwrap()?;
            let Some(links) = &self.ios else {
                return Ok(pdf);
            };
            let (without, taken) = without_links(&pdf);
            links.send(taken).unwrap();
            Ok(without)
        }

        fn find_anchors(
            &self,
            pdf: &[u8],
            anchors: &[Anchor],
        ) -> Option<io::Result<Vec<Option<Place>>>> {
            self.ios.as_ref()?;
            let texts: Vec<AnchorText<'_>> = anchors
                .iter()
                .map(|anchor| AnchorText {
                    before: &anchor.before,
                    text: &anchor.text,
                    moves_on: anchor.moves_on(),
                })
                .collect();
            Some(find_anchors(pdf, &texts).map(|found| {
                found
                    .into_iter()
                    .map(|lines| {
                        lines.map(|lines| Place {
                            lines: lines
                                .into_iter()
                                .map(|line| Line {
                                    page: line.page,
                                    rect: line.rect,
                                })
                                .collect(),
                        })
                    })
                    .collect()
            }))
        }
    }

    /// The link annotations of `pdf`.
    fn links_of(document: &PDFDocument) -> Vec<Link> {
        let mut links = Vec::new();
        // SAFETY: plain getters on a valid document.
        unsafe {
            for index in 0..document.pageCount() {
                let page = document.pageAtIndex(index).unwrap();
                for annotation in page.annotations() {
                    if annotation.r#type().is_some_and(|t| t.to_string() == "Link") {
                        let b = annotation.bounds();
                        let web = annotation.URL().is_some()
                            || annotation
                                .action()
                                .is_some_and(|a| a.r#type().to_string() == "URI");
                        let rect = [
                            b.origin.x,
                            b.origin.y,
                            b.origin.x + b.size.width,
                            b.origin.y + b.size.height,
                        ];
                        links.push((index, rect, web));
                    }
                }
            }
        }
        links
    }

    /// `pdf` without its links, and the links.
    fn without_links(pdf: &[u8]) -> (Vec<u8>, Vec<Link>) {
        let document = document(pdf);
        let links = links_of(&document);
        // SAFETY: plain calls on a valid document and its own annotations.
        unsafe {
            for index in 0..document.pageCount() {
                let page = document.pageAtIndex(index).unwrap();
                for annotation in page.annotations() {
                    page.removeAnnotation(&annotation);
                }
            }
            (document.dataRepresentation().unwrap().to_vec(), links)
        }
    }

    /// Exports `notes` of the sample vault on a thread and prints here, with a
    /// table of contents and page numbers if `contents`.
    fn export(notes: &[&str], contents: bool) -> Vec<u8> {
        export_with(notes, contents, None).0
    }

    /// As [`export`], as on iOS with `ios`; also the report.
    fn export_with(
        notes: &[&str],
        contents: bool,
        ios: Option<mpsc::Sender<Vec<Link>>>,
    ) -> (Vec<u8>, Report) {
        let input = Input {
            notes: notes.iter().map(|n| (*n).to_owned()).collect(),
            name: Some("Samples".to_owned()),
            scores: Vec::new(),
            book: false,
        };
        export_input(input, contents, ios)
    }

    /// Exports `input` of the sample vault on a thread and prints here; also the report.
    fn export_input(
        input: Input,
        contents: bool,
        ios: Option<mpsc::Sender<Vec<Link>>>,
    ) -> (Vec<u8>, Report) {
        let vault =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/export/vault");
        export_from(vault, input, contents, ios)
    }

    /// As [`export_input`], of the vault at `vault`.
    fn export_from(
        vault: PathBuf,
        input: Input,
        contents: bool,
        ios: Option<mpsc::Sender<Vec<Link>>>,
    ) -> (Vec<u8>, Report) {
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("out.pdf");
        let target = to.clone();
        let (requests, jobs) = mpsc::channel();
        let exporting = thread::spawn(move || {
            let printer = MainThreadPrinter { requests, ios };
            let options = Options {
                layout: Layout::SingleFile,
                keep_tag_line: false,
                abc_source: false,
                paper: Paper::A4,
                contents,
                page_numbers: contents,
                attached_pages: true,
                for_print: false,
            };
            PdfExporter::new(printer)
                .export(&Vault::open(vault).unwrap(), &input, &options, &target)
                .unwrap()
        });
        let start = Instant::now();
        while !exporting.is_finished() {
            assert!(start.elapsed() < Duration::from_mins(1), "no result");
            if let Ok((job, answer)) = jobs.try_recv() {
                let page = PdfPage {
                    html: job.html,
                    width: job.width,
                    height: job.height,
                    margin: job.margin,
                    title: job.title,
                };
                print_pdf(page, move |result| answer.send(result).unwrap());
            }
            run_loop_for_a_moment();
        }
        let report = exporting.join().unwrap();
        (std::fs::read(&to).unwrap(), report)
    }

    /// The dates of the note reach the file on every macOS, whatever `PDFKit` does.
    fn a_note_keeps_its_dates() {
        let bytes = export(&["welcome.md"], false);
        let document = document(&bytes);
        assert_eq!(title(&document), "Welcome");
        // SAFETY: plain getters on a valid document.
        let found = unsafe {
            let attributes = document.documentAttributes().unwrap();
            let date = |key: &NSString| {
                let date = attributes.objectForKey(key.as_ref()).unwrap();
                date.downcast::<NSDate>().unwrap().timeIntervalSince1970()
            };
            (
                date(PDFDocumentCreationDateAttribute),
                date(PDFDocumentModificationDateAttribute),
            )
        };
        #[allow(clippy::cast_precision_loss)]
        let seconds = |text| parse_rfc3339(text).unwrap() as f64 / 1000.0;
        let expected = (
            seconds("2026-10-01T07:00:00Z"),
            seconds("2026-10-20T16:30:00Z"),
        );
        assert!(
            (found.0 - expected.0).abs() < 1.0 && (found.1 - expected.1).abs() < 1.0,
            "created and modified are {found:?}, not {expected:?}"
        );
    }

    const SAMPLES: [&str; 6] = [
        "welcome.md",
        "packing-list.md",
        "Radio/antenna-tuner.md",
        "Recipes/bread-rolls.md",
        "Songs/abendlied.md",
        "raw-html.md",
    ];

    fn the_samples_start_a_page_per_note() {
        let bytes = export(&SAMPLES, false);
        let document = document(&bytes);
        assert_eq!(title(&document), "Samples");
        // SAFETY: plain getters on a valid document.
        unsafe {
            assert!(document.pageCount() >= 6, "{}", document.pageCount());
            let text = document.string().unwrap().to_string();
            for title in [
                "Welcome",
                "Packing list for Field Day",
                "Abendlied",
                "Raw HTML",
            ] {
                assert!(text.contains(title), "{title}");
            }
        }
    }

    /// The table of contents is the first page, and its entries and the foot of
    /// every page carry the page number, added to the printed file (ADR-0029).
    fn contents_and_page_numbers() {
        let bytes = export(&SAMPLES, true);
        if let Some(keep) = std::env::var_os("SCHNIPSLE_PDF_KEEP") {
            std::fs::write(PathBuf::from(keep).join("contents.pdf"), &bytes).unwrap();
        }
        let document = document(&bytes);
        assert_eq!(title(&document), "Samples");
        // SAFETY: plain getters on a valid document.
        unsafe {
            let count = document.pageCount();
            assert!(count >= 7, "{count}");
            let text_of = |index: usize| {
                document
                    .pageAtIndex(index)
                    .and_then(|page| page.string())
                    .map(|text| text.to_string())
                    .unwrap_or_default()
            };
            let contents = text_of(0);
            assert!(contents.contains("Contents"), "{contents}");
            for title in ["Welcome", "Raw HTML"] {
                assert!(contents.contains(title), "{contents}");
            }
            for index in 0..count {
                let words: Vec<String> = text_of(index)
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect();
                let number = (index + 1).to_string();
                assert!(words.contains(&number), "page {number}: {words:?}");
            }
            // The entries give the pages their notes start on.
            let words: Vec<&str> = contents.split_whitespace().collect();
            for page in 2..=7 {
                assert!(words.contains(&page.to_string().as_str()), "{contents}");
            }
        }
    }

    /// A book starts with its title page, which has no page number, then its
    /// contents on page 2, whose entries give the pages the notes start on
    /// (ADR-0049).
    fn a_book_starts_with_its_title_page() {
        let input = Input {
            notes: vec!["field-day-book.md".to_owned()],
            name: None,
            scores: Vec::new(),
            book: true,
        };
        let (bytes, _) = export_input(input, false, None);
        if let Some(keep) = std::env::var_os("SCHNIPSLE_PDF_KEEP") {
            std::fs::write(PathBuf::from(keep).join("book.pdf"), &bytes).unwrap();
        }
        let document = document(&bytes);
        assert_eq!(title(&document), "Field Day book");
        // SAFETY: plain getters on a valid document.
        unsafe {
            let count = document.pageCount();
            assert!(count >= 6, "{count}");
            let text_of = |index: usize| {
                document
                    .pageAtIndex(index)
                    .and_then(|page| page.string())
                    .map(|text| text.to_string())
                    .unwrap_or_default()
            };
            let title_page = text_of(0);
            assert!(title_page.contains("Field Day book"), "{title_page}");
            assert!(title_page.contains("Left behind"), "{title_page}");
            assert!(!title_page.contains("Before we go"), "{title_page}");
            assert!(!title_page.contains("Contents"), "{title_page}");
            let words: Vec<&str> = title_page.split_whitespace().collect();
            assert!(!words.contains(&"1"), "{title_page}");
            let contents = text_of(1);
            assert!(contents.contains("Contents"), "{contents}");
            let words: Vec<&str> = contents.split_whitespace().collect();
            // Page 2 at its foot, and the entries' pages 3 to 6.
            for page in 2..=6 {
                assert!(words.contains(&page.to_string().as_str()), "{contents}");
            }
            for index in 2..count {
                let words: Vec<String> = text_of(index)
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect();
                let number = (index + 1).to_string();
                assert!(words.contains(&number), "page {number}: {words:?}");
            }
        }
    }

    fn overlap(a: [f64; 4], b: [f64; 4]) -> bool {
        a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
    }

    /// The links taken out of the printed samples come back where `WebKit` had
    /// them, and the table of contents gets its page numbers (ADR-0037).
    fn links_put_back_as_on_ios() {
        let (sender, taken) = mpsc::channel();
        let (bytes, report) = export_with(&SAMPLES, true, Some(sender));
        if let Some(keep) = std::env::var_os("SCHNIPSLE_PDF_KEEP") {
            std::fs::write(PathBuf::from(keep).join("ios-links.pdf"), &bytes).unwrap();
        }
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        let original = taken.recv().unwrap();
        let document = document(&bytes);
        let back = links_of(&document);
        // WebKit's own: every entry of the contents ends with a link of one space,
        // which has no text to find.
        let ends = 6;
        assert!(
            back.len() + ends >= original.len(),
            "{} links back of {}",
            back.len(),
            original.len()
        );
        for link in &back {
            assert!(
                original
                    .iter()
                    .any(|o| o.0 == link.0 && o.2 == link.2 && overlap(o.1, link.1)),
                "{link:?} is not where WebKit had a link"
            );
        }
        // SAFETY: plain getters on a valid document.
        let contents = unsafe {
            document
                .pageAtIndex(0)
                .unwrap()
                .string()
                .unwrap()
                .to_string()
        };
        let words: Vec<&str> = contents.split_whitespace().collect();
        for page in 2..=7 {
            assert!(words.contains(&page.to_string().as_str()), "{contents}");
        }
    }

    /// The pages of a PDF a note shows come after the note's last page, on macOS
    /// and as on iOS, and the page numbers count them (ADR-0071).
    fn attached_pdfs_follow_their_note() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("vault");
        std::fs::create_dir(&root).unwrap();
        let vault = Vault::create(&root).unwrap();
        let attached = "<html><body><p>Attached alpha</p>\
            <p style='break-before: page'>Attached beta</p></body></html>";
        let attached = print(page(attached)).unwrap();
        assert_eq!(texts(&attached).len(), 2);
        std::fs::write(root.join("notes/plan.pdf"), attached).unwrap();
        // Longer than a page, so that the pages follow the second.
        let long = "A line of the first note.\n\n".repeat(60);
        let first = format!("# First\n\n![Grüße & Plan](plan.pdf)\n\n{long}Last line.\n");
        vault.create_note("first.md", &first).unwrap();
        vault
            .create_note("second.md", "# Second\n\nThe end.\n")
            .unwrap();
        for ios in [false, true] {
            let input = Input {
                notes: vec!["first.md".to_owned(), "second.md".to_owned()],
                name: Some("Both".to_owned()),
                scores: Vec::new(),
                book: false,
            };
            let (sender, _taken) = mpsc::channel();
            let (bytes, report) = export_from(root.clone(), input, true, ios.then_some(sender));
            if let Some(keep) = std::env::var_os("SCHNIPSLE_PDF_KEEP") {
                let name = format!("attached-ios-{ios}.pdf");
                std::fs::write(PathBuf::from(keep).join(name), &bytes).unwrap();
            }
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            assert!(report.problems.is_empty(), "{:?}", report.problems);
            let texts = texts(&bytes);
            let at = |text: &str| texts.iter().position(|t| t.contains(text)).unwrap();
            let last = at("Last line.");
            assert!(last >= 2, "the note has several pages: {last}");
            assert!(texts[1].contains("Grüße & Plan (2 pages)"), "{}", texts[1]);
            assert!(texts[last].contains("On the following pages: Grüße & Plan"));
            assert_eq!(texts[last + 1].trim(), "Attached alpha");
            assert_eq!(texts[last + 2].trim(), "Attached beta");
            assert!(texts[last + 3].contains("The end."));
            assert_eq!(texts.len(), last + 4);
            let number = (last + 4).to_string();
            for page in [0, last + 3] {
                let words: Vec<&str> = texts[page].split_whitespace().collect();
                assert!(words.contains(&number.as_str()), "{words:?}");
            }
            for (_, _, web) in links_of(&document(&bytes)) {
                assert!(!format!("{web:?}").contains("invalid"), "{web:?}");
            }
        }
    }

    /// The text of every page.
    fn texts(pdf: &[u8]) -> Vec<String> {
        let document = document(pdf);
        // SAFETY: plain getters on a valid document.
        unsafe {
            (0..document.pageCount())
                .map(|index| {
                    let page = document.pageAtIndex(index).unwrap();
                    page.string().map(|t| t.to_string()).unwrap_or_default()
                })
                .collect()
        }
    }

    pub fn main() {
        let mtm = MainThreadMarker::new().expect("main thread");
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        app.finishLaunching();
        pages_and_paper_and_title_and_links();
        several_jobs_one_after_the_other();
        a_note_keeps_its_dates();
        the_samples_start_a_page_per_note();
        contents_and_page_numbers();
        a_book_starts_with_its_title_page();
        links_put_back_as_on_ios();
        attached_pdfs_follow_their_note();
        a_web_archive_prints_only_what_it_holds();
        println!("pdf: 9 checks passed");
    }
}

fn main() {
    #[cfg(target_os = "macos")]
    macos::main();
}
