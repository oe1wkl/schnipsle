// SPDX-License-Identifier: Apache-2.0
//! A PDF's pages drawn for its note (ADR-0062, format.md §5.5), and its
//! text for search (ADR-0063).
//!
//! `PDFKit` opens the file and draws one page's crop box, turned as the page
//! says, into a bitmap of the width asked for, on white; `ImageIO` encodes it.
//! A page that draws a picture (a scan, a photo) becomes a JPEG, any other a
//! PNG, which keeps text sharp ([`PageKind`]). Each call opens the file
//! afresh, runs inside its own autorelease pool and never touches the main
//! thread, so it runs on any thread on the Mac and the iPhone.

use std::ffi::{CStr, c_char, c_void};
use std::io;
use std::path::Path;
use std::ptr::{self, NonNull};

use objc2::AnyThread;
use objc2::rc::Retained;
use objc2_core_foundation::{CFType, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapContextCreateImage, CGColorSpace, CGContext, CGImageAlphaInfo,
    CGInterpolationQuality, CGPDFDictionary, CGPDFDictionaryRef, CGPDFObject, CGPDFObjectRef,
    CGPDFObjectType, CGPDFPage, CGPDFStream, CGPDFStreamRef,
};
use objc2_foundation::{NSRect, NSURL};
use objc2_pdf_kit::{PDFDisplayBox, PDFDocument, PDFPage};

use crate::picture::encoded;

/// JPEG quality for a page that draws a picture (ADR-0062).
const JPEG_QUALITY: f64 = 0.85;
/// The widest page drawn, in pixels: a column on a large screen at 2×.
const MAX_WIDTH: usize = 3072;
/// The most pixels a page is drawn with (48 MB as a bitmap); a very tall
/// page is drawn narrower than asked.
const MAX_PIXELS: f64 = 12_000_000.0;
/// How deep form `XObject`s are searched for pictures.
const MAX_FORM_DEPTH: u32 = 3;

/// A page's size in points, as it is shown: width and height swapped for a
/// page turned by 90° or 270°.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSize {
    /// Width in points (1/72 inch).
    pub width: f64,
    /// Height in points.
    pub height: f64,
}

/// What the note needs before it draws any page.
#[derive(Debug, Clone, PartialEq)]
pub struct PdfInfo {
    /// The size of each page, in order.
    pub pages: Vec<PageSize>,
    /// Whether the file needs a password; its pages are then not drawn.
    pub locked: bool,
}

/// The kind of picture a page is drawn as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageKind {
    /// For a page that draws no picture, or only small or one-bit ones (a
    /// logo, a black-and-white scan): lossless, sharp text.
    Png,
    /// For a page that draws a picture of at least a quarter of the page's
    /// area at 72 pixels per inch, with 8 bits or more per component, directly
    /// or in a form: a scan or a photo, many times smaller than a PNG.
    Jpeg,
}

impl PageKind {
    /// The media type of the picture.
    #[must_use]
    pub fn media_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
        }
    }
}

/// A drawn page.
#[derive(Debug, Clone)]
pub struct PageImage {
    /// The encoded picture.
    pub bytes: Vec<u8>,
    /// PNG or JPEG.
    pub kind: PageKind,
    /// Its width in pixels.
    pub width: usize,
    /// Its height in pixels.
    pub height: usize,
}

/// The page sizes of the PDF at `path`, and whether it needs a password.
///
/// # Errors
/// [`io::ErrorKind::InvalidData`] if `PDFKit` cannot open the file.
pub fn pdf_info(path: &Path) -> io::Result<PdfInfo> {
    // Without a pool, what PDFKit autoreleases stays until the thread ends:
    // about 10 MiB a page on a thread without a run loop (the spike).
    objc2::rc::autoreleasepool(|_| {
        let document = open(path)?;
        // SAFETY: a document PDFKit opened.
        let locked = unsafe { document.isLocked() };
        // SAFETY: a document PDFKit opened.
        let count = unsafe { document.pageCount() };
        let pages = (0..count)
            // SAFETY: `index` is below the page count.
            .filter_map(|index| unsafe { document.pageAtIndex(index) })
            .map(|page| shown_size(&page))
            .collect();
        Ok(PdfInfo { pages, locked })
    })
}

/// Draws page `index` (from 0) of the PDF at `path`, `width` pixels wide
/// (at most [`MAX_WIDTH`], and narrower for a very tall page), on white.
///
/// # Errors
/// [`io::ErrorKind::InvalidData`] if `PDFKit` cannot open the file,
/// [`io::ErrorKind::PermissionDenied`] if it needs a password,
/// [`io::ErrorKind::NotFound`] if there is no such page, and other errors
/// if drawing or encoding fails.
pub fn pdf_page(path: &Path, index: usize, width: usize) -> io::Result<PageImage> {
    objc2::rc::autoreleasepool(|_| {
        let document = open(path)?;
        // SAFETY: a document PDFKit opened.
        if unsafe { document.isLocked() } {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "the PDF needs a password",
            ));
        }
        // SAFETY: a document PDFKit opened.
        if index >= unsafe { document.pageCount() } {
            return Err(io::Error::new(io::ErrorKind::NotFound, "no such page"));
        }
        // SAFETY: `index` is below the page count.
        let page = unsafe { document.pageAtIndex(index) }
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no such page"))?;
        draw(&page, width)
    })
}

/// The text of each page of the PDF at `path`, as `PDFKit` gives it
/// (`PDFPage.string`), in order; an empty string for a page without text,
/// such as a scan without a text layer (ADR-0063 rule 1).
///
/// # Errors
/// [`io::ErrorKind::InvalidData`] if `PDFKit` cannot open the file,
/// [`io::ErrorKind::PermissionDenied`] if it needs a password.
pub fn pdf_text(path: &Path) -> io::Result<Vec<String>> {
    objc2::rc::autoreleasepool(|_| {
        let document = open(path)?;
        // SAFETY: a document PDFKit opened.
        if unsafe { document.isLocked() } {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "the PDF needs a password",
            ));
        }
        // SAFETY: a document PDFKit opened.
        let count = unsafe { document.pageCount() };
        Ok((0..count)
            .map(|index| {
                // One pool per page: a long document's text otherwise stays
                // autoreleased until the end.
                objc2::rc::autoreleasepool(|_| {
                    // SAFETY: `index` is below the page count.
                    unsafe { document.pageAtIndex(index) }
                        // SAFETY: a page of the document opened above.
                        .and_then(|page| unsafe { page.string() })
                        .map(|text| text.to_string())
                        .unwrap_or_default()
                })
            })
            .collect())
    })
}

fn open(path: &Path) -> io::Result<Retained<PDFDocument>> {
    let url = NSURL::from_file_path(path)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a file path"))?;
    // SAFETY: `url` is a file URL; PDFKit returns nil for a file it cannot read.
    unsafe { PDFDocument::initWithURL(PDFDocument::alloc(), &url) }
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "not a PDF PDFKit can open"))
}

fn shown_size(page: &PDFPage) -> PageSize {
    // SAFETY: a page of an open document.
    let bounds: NSRect = unsafe { page.boundsForBox(PDFDisplayBox::CropBox) };
    // SAFETY: a page of an open document.
    let turned = unsafe { page.rotation() }.rem_euclid(180) != 0;
    let (width, height) = (bounds.size.width.abs(), bounds.size.height.abs());
    if turned {
        PageSize {
            width: height,
            height: width,
        }
    } else {
        PageSize { width, height }
    }
}

/// The size in pixels a page of `size` is drawn at, for `asked` pixels wide.
fn pixel_size(size: PageSize, asked: usize) -> io::Result<(usize, usize)> {
    let usable = |n: f64| n.is_finite() && n >= 1.0;
    if !(usable(size.width) && usable(size.height)) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "a page without size",
        ));
    }
    let mut width = to_f64(asked.clamp(1, MAX_WIDTH));
    let mut height = size.height * width / size.width;
    if width * height > MAX_PIXELS {
        let shrink = (MAX_PIXELS / (width * height)).sqrt();
        width *= shrink;
        height *= shrink;
    }
    Ok((to_pixels(width), to_pixels(height)))
}

fn draw(page: &PDFPage, asked: usize) -> io::Result<PageImage> {
    let size = shown_size(page);
    let (width, height) = pixel_size(size, asked)?;
    let kind = if draws_picture(page, size) {
        PageKind::Jpeg
    } else {
        PageKind::Png
    };

    let space =
        CGColorSpace::new_device_rgb().ok_or_else(|| io::Error::other("no colour space"))?;
    // SAFETY: a null `data` makes Core Graphics allocate the bitmap; 8 bits a
    // component, RGBX, and 0 bytes per row (computed) is a supported format.
    let context = unsafe {
        CGBitmapContextCreate(
            ptr::null_mut(),
            width,
            height,
            8,
            0,
            Some(&space),
            CGImageAlphaInfo::NoneSkipLast.0,
        )
    }
    .ok_or_else(|| io::Error::other("no bitmap context"))?;
    CGContext::set_interpolation_quality(Some(&context), CGInterpolationQuality::High);
    CGContext::set_rgb_fill_color(Some(&context), 1.0, 1.0, 1.0, 1.0);
    CGContext::fill_rect(
        Some(&context),
        CGRect::new(
            CGPoint::new(0.0, 0.0),
            CGSize::new(to_f64(width), to_f64(height)),
        ),
    );
    CGContext::scale_ctm(
        Some(&context),
        to_f64(width) / size.width,
        to_f64(height) / size.height,
    );
    // SAFETY: `context` is a valid bitmap context; `drawWithBox:toContext:`
    // moves the crop box to the origin and applies the page's rotation.
    unsafe { page.drawWithBox_toContext(PDFDisplayBox::CropBox, &context) };
    let image =
        CGBitmapContextCreateImage(Some(&context)).ok_or_else(|| io::Error::other("no image"))?;
    let image: &CFType = &image;
    let bytes = match kind {
        PageKind::Png => encoded(image, "public.png", 1.0),
        PageKind::Jpeg => encoded(image, "public.jpeg", JPEG_QUALITY),
    }
    .ok_or_else(|| io::Error::other("the page could not be encoded"))?;
    Ok(PageImage {
        bytes,
        kind,
        width,
        height,
    })
}

/// What [`visit_xobject`] looks for, shared through the applier's `info`.
struct Search {
    /// Pixels a picture needs to count: a quarter of the page at 72 per inch.
    min_pixels: f64,
    depth: std::cell::Cell<u32>,
    found: std::cell::Cell<bool>,
}

/// Whether the page draws a picture ([`PageKind::Jpeg`]), told from its
/// resources: the image `XObject`s it names, and those of its forms.
fn draws_picture(page: &PDFPage, size: PageSize) -> bool {
    // SAFETY: a page of an open document; the `CGPDFPage` lives as long as it.
    let Some(cg_page) = (unsafe { page.pageRef() }) else {
        return false;
    };
    let search = Search {
        min_pixels: size.width * size.height / 4.0,
        depth: std::cell::Cell::new(0),
        found: std::cell::Cell::new(false),
    };
    let mut node = CGPDFPage::dictionary(Some(&cg_page));
    // Resources may be inherited from the page tree (PDF 32000-1 §7.7.3.4).
    for _ in 0..32 {
        if node.is_null() {
            break;
        }
        if let Some(resources) = dictionary(node, c"Resources") {
            search_resources(resources, &search);
            break;
        }
        node = dictionary(node, c"Parent").unwrap_or(ptr::null_mut());
    }
    search.found.get()
}

fn search_resources(resources: CGPDFDictionaryRef, search: &Search) {
    let Some(xobjects) = dictionary(resources, c"XObject") else {
        return;
    };
    let info: *const Search = search;
    // SAFETY: `xobjects` is a dictionary of the open document; the function
    // only reads `info` as the `Search` it is, which outlives the call.
    unsafe {
        CGPDFDictionary::apply_function(xobjects, Some(visit_xobject), info.cast_mut().cast());
    }
}

/// Called for each `XObject` a page or form names.
unsafe extern "C-unwind" fn visit_xobject(
    _key: NonNull<c_char>,
    object: CGPDFObjectRef,
    info: *mut c_void,
) {
    // SAFETY: `search_resources` passes a `Search` that outlives the call;
    // only shared references are made to it.
    let search = unsafe { &*info.cast_const().cast::<Search>() };
    if search.found.get() {
        return;
    }
    let mut stream: CGPDFStreamRef = ptr::null_mut();
    // SAFETY: `object` is an object of the dictionary being applied, and
    // `stream` receives a stream reference if it is one.
    let is_stream =
        unsafe { CGPDFObject::value(object, CGPDFObjectType::Stream, (&raw mut stream).cast()) };
    if !is_stream || stream.is_null() {
        return;
    }
    // SAFETY: a stream of the open document.
    let dict = unsafe { CGPDFStream::dictionary(stream) };
    match name(dict, c"Subtype").as_deref() {
        Some(b"Image") => {
            let image_mask = boolean(dict, c"ImageMask").unwrap_or(false);
            let bits = integer(dict, c"BitsPerComponent").unwrap_or(8);
            let pixels = to_f64_i(integer(dict, c"Width").unwrap_or(0))
                * to_f64_i(integer(dict, c"Height").unwrap_or(0));
            if !image_mask && bits >= 8 && pixels >= search.min_pixels {
                search.found.set(true);
            }
        }
        Some(b"Form") if search.depth.get() < MAX_FORM_DEPTH => {
            if let Some(resources) = dictionary(dict, c"Resources") {
                search.depth.set(search.depth.get() + 1);
                search_resources(resources, search);
                search.depth.set(search.depth.get() - 1);
            }
        }
        _ => {}
    }
}

fn dictionary(dict: CGPDFDictionaryRef, key: &CStr) -> Option<CGPDFDictionaryRef> {
    let mut value: CGPDFDictionaryRef = ptr::null_mut();
    // SAFETY: `dict` is a dictionary of the open document (or null, which
    // Core Graphics answers with false); `key` is a C string.
    let found = unsafe { CGPDFDictionary::dictionary(dict, key_ptr(key), &raw mut value) };
    (found && !value.is_null()).then_some(value)
}

fn name(dict: CGPDFDictionaryRef, key: &CStr) -> Option<Vec<u8>> {
    let mut value: *const c_char = ptr::null();
    // SAFETY: as in `dictionary`; `value` receives a C string owned by the document.
    let found = unsafe { CGPDFDictionary::name(dict, key_ptr(key), &raw mut value) };
    if !found || value.is_null() {
        return None;
    }
    // SAFETY: Core Graphics gave a NUL-terminated name that lives as long as the document.
    Some(unsafe { CStr::from_ptr(value) }.to_bytes().to_vec())
}

fn integer(dict: CGPDFDictionaryRef, key: &CStr) -> Option<i64> {
    let mut value: objc2_core_graphics::CGPDFInteger = 0;
    // SAFETY: as in `dictionary`; `value` receives an integer.
    let found = unsafe { CGPDFDictionary::integer(dict, key_ptr(key), &raw mut value) };
    found.then_some(value)
}

fn boolean(dict: CGPDFDictionaryRef, key: &CStr) -> Option<bool> {
    let mut value: objc2_core_graphics::CGPDFBoolean = 0;
    // SAFETY: as in `dictionary`; `value` receives a boolean.
    let found = unsafe { CGPDFDictionary::boolean(dict, key_ptr(key), &raw mut value) };
    found.then_some(value != 0)
}

fn key_ptr(key: &CStr) -> NonNull<c_char> {
    NonNull::from(key).cast()
}

#[allow(clippy::cast_precision_loss, reason = "pixel counts")]
fn to_f64(n: usize) -> f64 {
    n as f64
}

#[allow(clippy::cast_precision_loss, reason = "pixel counts from a PDF")]
fn to_f64_i(n: i64) -> f64 {
    n.max(0) as f64
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a positive size in pixels, at most MAX_WIDTH by MAX_PIXELS"
)]
fn to_pixels(n: f64) -> usize {
    n.round().max(1.0) as usize
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::*;

    /// A PDF from its objects, numbered from 1; object 1 is the catalog.
    fn pdf(objects: &[Vec<u8>]) -> Vec<u8> {
        let mut out = b"%PDF-1.7\n".to_vec();
        let mut offsets = Vec::new();
        for (i, object) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
            out.extend_from_slice(object);
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref = out.len();
        let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
        for offset in offsets {
            let _ = writeln!(table, "{offset:010} 00000 n ");
        }
        let _ = write!(
            table,
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        );
        out.extend_from_slice(table.as_bytes());
        out
    }

    fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
        let mut out = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
        out.extend_from_slice(data);
        out.extend_from_slice(b"\nendstream");
        out
    }

    fn image(width: usize, height: usize, bits: usize, gray: bool) -> Vec<u8> {
        let components = if gray { 1 } else { 3 };
        let row = (width * components * bits).div_ceil(8);
        let space = if gray { "/DeviceGray" } else { "/DeviceRGB" };
        stream(
            &format!(
                "/Type /XObject /Subtype /Image /Width {width} /Height {height} \
                 /ColorSpace {space} /BitsPerComponent {bits}"
            ),
            &vec![0x80; row * height],
        )
    }

    /// Writes a PDF with these pages to a temporary file. Each page is
    /// `(media box, rotation, resources, content)`; objects from 3 on are
    /// the pages, then `extra`.
    fn write(pages: &[(&str, i32, &str, &str)], extra: &[Vec<u8>]) -> tempfile::TempPath {
        let n = pages.len();
        let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 3 + i)).collect();
        let mut objects = vec![
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            format!(
                "<< /Type /Pages /Count {n} /Kids [{}] \
                 /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >>",
                kids.join(" ")
            )
            .into_bytes(),
        ];
        let contents_from = 3 + n;
        for (i, (media, rotate, resources, _)) in pages.iter().enumerate() {
            let resources = if resources.is_empty() {
                String::new()
            } else {
                format!("/Resources {resources}")
            };
            objects.push(
                format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [{media}] /Rotate {rotate} \
                     {resources} /Contents {} 0 R >>",
                    contents_from + i
                )
                .into_bytes(),
            );
        }
        for (_, _, _, content) in pages {
            objects.push(stream("", content.as_bytes()));
        }
        objects.extend_from_slice(extra);
        let file = tempfile::Builder::new().suffix(".pdf").tempfile().unwrap();
        std::fs::write(file.path(), pdf(&objects)).unwrap();
        file.into_temp_path()
    }

    const TEXT: &str = "BT /F1 24 Tf 72 720 Td (Hallo) Tj ET";

    /// Width and height of a PNG (IHDR) or a JPEG (SOF0 or SOF2).
    fn pixels_of(bytes: &[u8]) -> (usize, usize) {
        let be = |b: &[u8]| b.iter().fold(0_usize, |n, &x| n << 8 | usize::from(x));
        if bytes.starts_with(b"\x89PNG") {
            return (be(&bytes[16..20]), be(&bytes[20..24]));
        }
        assert!(bytes.starts_with(&[0xFF, 0xD8]), "neither PNG nor JPEG");
        let mut i = 2;
        while i + 9 < bytes.len() {
            let marker = bytes[i + 1];
            let len = be(&bytes[i + 2..i + 4]);
            if marker == 0xC0 || marker == 0xC2 {
                return (be(&bytes[i + 7..i + 9]), be(&bytes[i + 5..i + 7]));
            }
            i += 2 + len;
        }
        panic!("no frame in the JPEG");
    }

    #[test]
    fn the_text_comes_page_by_page() {
        let file = write(
            &[
                ("0 0 595 842", 0, "", TEXT),
                ("0 0 595 842", 0, "", ""),
                (
                    "0 0 595 842",
                    0,
                    "",
                    "BT /F1 12 Tf 72 720 Td (Seite drei) Tj ET",
                ),
            ],
            &[],
        );
        assert_eq!(pdf_text(&file).unwrap(), ["Hallo", "", "Seite drei"]);
        let not_a_pdf = tempfile::NamedTempFile::new().unwrap();
        assert_eq!(
            pdf_text(not_a_pdf.path()).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    /// The fixture of ADR-0063: its text file is what this gives, pages
    /// joined by a form feed.
    #[test]
    fn the_fixture_invoice_gives_its_text_file() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/format/6-document-text/attachments/d7");
        let name = "d7722ea22d04ddfd70c3324d4f086d6fe33b76d42510335ce76df47bf8a18ee4.pdf";
        let pages = pdf_text(&dir.join(name)).unwrap();
        let expected = std::fs::read_to_string(dir.join(format!("{name}.txt"))).unwrap();
        assert_eq!(pages.join("\u{c}"), expected);
    }

    #[test]
    fn the_info_gives_each_page_as_shown() {
        let file = write(
            &[
                ("0 0 595 842", 0, "", TEXT),
                ("0 0 595 842", 90, "", TEXT),
                ("10 20 622 812", -90, "", TEXT),
            ],
            &[],
        );
        let info = pdf_info(&file).unwrap();
        assert!(!info.locked);
        let sizes: Vec<(f64, f64)> = info.pages.iter().map(|p| (p.width, p.height)).collect();
        assert_eq!(sizes, [(595.0, 842.0), (842.0, 595.0), (792.0, 612.0)]);
    }

    #[test]
    fn a_text_page_is_a_png_of_the_width_asked_for() {
        let file = write(
            &[("0 0 600 800", 0, "", TEXT), ("0 0 800 600", 90, "", TEXT)],
            &[],
        );
        let page = pdf_page(&file, 0, 300).unwrap();
        assert_eq!(page.kind, PageKind::Png);
        assert_eq!((page.width, page.height), (300, 400));
        assert_eq!(pixels_of(&page.bytes), (300, 400));
        // Not all white: the text was drawn.
        let blank = pdf_page(&write(&[("0 0 600 800", 0, "", "")], &[]), 0, 300).unwrap();
        assert_ne!(page.bytes, blank.bytes);

        let turned = pdf_page(&file, 1, 300).unwrap();
        assert_eq!(pixels_of(&turned.bytes), (300, 400));
    }

    #[test]
    fn a_scan_is_a_jpeg_and_a_logo_or_a_one_bit_scan_is_not() {
        // Objects: 3–6 the pages, 7–10 their contents, then the XObjects.
        let scan = "<< /XObject << /Im1 11 0 R >> >>";
        let logo = "<< /XObject << /Im1 12 0 R >> >>";
        let fax = "<< /XObject << /Im1 13 0 R >> >>";
        let form = "<< /XObject << /Fm1 14 0 R >> >>";
        let draw = "q 300 0 0 400 0 0 cm /Im1 Do Q";
        let file = write(
            &[
                ("0 0 300 400", 0, scan, draw),
                ("0 0 300 400", 0, logo, draw),
                ("0 0 300 400", 0, fax, draw),
                ("0 0 300 400", 0, form, "/Fm1 Do"),
            ],
            &[
                image(300, 400, 8, true),
                image(100, 50, 8, false),
                image(1200, 1600, 1, true),
                stream(
                    "/Type /XObject /Subtype /Form /BBox [0 0 300 400] \
                     /Resources << /XObject << /Im1 11 0 R >> >>",
                    draw.as_bytes(),
                ),
            ],
        );
        let kinds: Vec<PageKind> = (0..4)
            .map(|i| pdf_page(&file, i, 150).unwrap().kind)
            .collect();
        assert_eq!(
            kinds,
            [PageKind::Jpeg, PageKind::Png, PageKind::Png, PageKind::Jpeg]
        );
        let jpeg = pdf_page(&file, 0, 150).unwrap();
        assert_eq!(pixels_of(&jpeg.bytes), (150, 200));
    }

    #[test]
    fn resources_inherited_from_the_page_tree_count() {
        // The page names no resources; the Pages node above it does.
        let file = write(
            &[("0 0 300 400", 0, "", "q 300 0 0 400 0 0 cm /Im1 Do Q")],
            &[image(300, 400, 8, true)],
        );
        let text = std::fs::read(&file).unwrap();
        let text = String::from_utf8_lossy(&text).replace(
            "/Resources << /Font",
            "/Resources << /XObject << /Im1 5 0 R >> /Font",
        );
        // The xref offsets after the Pages object move; PDFKit repairs them.
        std::fs::write(&file, text.as_bytes()).unwrap();
        assert_eq!(pdf_page(&file, 0, 100).unwrap().kind, PageKind::Jpeg);
    }

    #[test]
    fn a_very_tall_page_is_drawn_narrower() {
        let file = write(&[("0 0 100 20000", 0, "", TEXT)], &[]);
        let page = pdf_page(&file, 0, MAX_WIDTH * 4).unwrap();
        assert!(page.width < MAX_WIDTH, "{}", page.width);
        assert!(to_f64(page.width * page.height) <= MAX_PIXELS * 1.01);
        assert_eq!(pixels_of(&page.bytes), (page.width, page.height));
    }

    #[test]
    fn what_cannot_be_drawn_is_refused() {
        let file = write(&[("0 0 300 400", 0, "", TEXT)], &[]);
        let beyond = pdf_page(&file, 1, 100).unwrap_err();
        assert_eq!(beyond.kind(), io::ErrorKind::NotFound);

        let not_pdf = tempfile::Builder::new().suffix(".pdf").tempfile().unwrap();
        std::fs::write(not_pdf.path(), b"just text").unwrap();
        assert_eq!(
            pdf_info(not_pdf.path()).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(
            pdf_page(not_pdf.path(), 0, 100).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}
