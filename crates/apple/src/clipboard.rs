// SPDX-License-Identifier: Apache-2.0
//! What the clipboard holds, for New Note from Clipboard (ADR-0064 rule 5):
//! files copied in the Finder, pictures, a web address with the title the
//! copying app gave it, plain text, and the address of the web page text was
//! copied from, where Safari gives it. Services hand over their selection on
//! a pasteboard too, read the same way ([`crate::serve_new_notes`]).

use std::path::PathBuf;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSPasteboard, NSPasteboardItem};
use objc2_foundation::{
    NSData, NSDictionary, NSPropertyListMutabilityOptions, NSPropertyListSerialization, NSString,
    NSURL,
};

/// The types of a web archive, which `WebKit` apps such as Safari put beside
/// selected text: its UTI, and the older name some apps still use.
const WEB_ARCHIVE: [&str; 2] = ["com.apple.webarchive", "Apple Web Archive pasteboard type"];

/// A picture on the clipboard, as PNG or JPEG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardPicture {
    /// `png` or `jpg`.
    pub extension: &'static str,
    /// The picture's bytes.
    pub bytes: Vec<u8>,
}

/// What the clipboard, or a pasteboard of Services, holds that a note can take.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Clipboard {
    /// Files copied in the Finder, in their order.
    pub files: Vec<PathBuf>,
    /// Pictures, in their order.
    pub pictures: Vec<ClipboardPicture>,
    /// The first web address.
    pub url: Option<String>,
    /// The title the copying app gave the web address (Safari: the page's).
    pub url_title: Option<String>,
    /// The first plain text.
    pub text: Option<String>,
    /// The `http` or `https` address of the web page the text came from, as
    /// the web archive beside it says (Safari and other `WebKit` apps).
    pub page_url: Option<String>,
}

/// What the general clipboard holds now. Any thread.
#[must_use]
pub fn read_clipboard() -> Clipboard {
    read_pasteboard(&NSPasteboard::generalPasteboard())
}

/// What `board` holds now.
pub(crate) fn read_pasteboard(board: &NSPasteboard) -> Clipboard {
    let mut out = Clipboard::default();
    let Some(items) = board.pasteboardItems() else {
        return out;
    };
    for item in &items {
        let string = |kind: &str| {
            item.stringForType(&NSString::from_str(kind))
                .map(|s| s.to_string())
                .filter(|s| !s.is_empty())
        };
        // A file copied in the Finder comes with its name as text and its
        // icon as a picture; only the file counts.
        if let Some(path) = string("public.file-url").as_deref().and_then(file_path) {
            out.files.push(path);
            continue;
        }
        if let Some(picture) = picture(&item) {
            out.pictures.push(picture);
        }
        if out.url.is_none()
            && let Some(url) = string("public.url")
        {
            out.url = Some(url);
            out.url_title = string("public.url-name");
        }
        if out.text.is_none() {
            out.text = string("public.utf8-plain-text");
        }
        if out.page_url.is_none() {
            out.page_url = WEB_ARCHIVE
                .iter()
                .find_map(|kind| item.dataForType(&NSString::from_str(kind)))
                .and_then(|archive| page_url(&archive));
        }
    }
    out
}

/// The path of a `file:` URL, also of a file reference URL
/// (`file:///.file/id=…`), which the Finder copies.
fn file_path(url: &str) -> Option<PathBuf> {
    let url = NSURL::URLWithString(&NSString::from_str(url))?;
    if !url.isFileURL() {
        return None;
    }
    let path = url.filePathURL()?.path()?;
    Some(PathBuf::from(path.to_string()))
}

/// The address of a web archive's main resource, if it is a web page's.
fn page_url(archive: &NSData) -> Option<String> {
    // SAFETY: a null `format` asks for no format back, which the method allows.
    let plist = unsafe {
        NSPropertyListSerialization::propertyListWithData_options_format_error(
            archive,
            NSPropertyListMutabilityOptions::Immutable,
            std::ptr::null_mut(),
        )
    }
    .ok()?;
    let main = plist
        .downcast::<NSDictionary>()
        .ok()?
        .objectForKey(&key("WebMainResource"))?
        .downcast::<NSDictionary>()
        .ok()?;
    let url = main
        .objectForKey(&key("WebResourceURL"))?
        .downcast::<NSString>()
        .ok()?
        .to_string();
    (url.starts_with("https://") || url.starts_with("http://")).then_some(url)
}

fn key(name: &str) -> Retained<AnyObject> {
    Retained::into_super(Retained::into_super(NSString::from_str(name)))
}

/// The item's picture: PNG or JPEG as they are, TIFF made PNG.
fn picture(item: &Retained<NSPasteboardItem>) -> Option<ClipboardPicture> {
    let data = |kind: &str| item.dataForType(&NSString::from_str(kind));
    if let Some(png) = data("public.png") {
        return Some(ClipboardPicture {
            extension: "png",
            bytes: png.to_vec(),
        });
    }
    if let Some(jpeg) = data("public.jpeg") {
        return Some(ClipboardPicture {
            extension: "jpg",
            bytes: jpeg.to_vec(),
        });
    }
    let tiff = data("public.tiff")?;
    let rep = NSBitmapImageRep::imageRepWithData(&tiff)?;
    let properties = NSDictionary::new();
    // SAFETY: an empty dictionary has keys and values of any type.
    let png =
        unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &properties) }?;
    Some(ClipboardPicture {
        extension: "png",
        bytes: png.to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A web archive as Safari makes one of a selection.
    fn archive(url: &str) -> Retained<NSData> {
        let xml = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
             <plist version=\"1.0\"><dict><key>WebMainResource</key><dict>\
             <key>WebResourceData</key><data>PHA+SGFsbG88L3A+</data>\
             <key>WebResourceMIMEType</key><string>text/html</string>\
             <key>WebResourceURL</key><string>{url}</string>\
             </dict></dict></plist>"
        );
        NSData::with_bytes(xml.as_bytes())
    }

    #[test]
    fn a_web_archive_gives_its_pages_address() {
        assert_eq!(
            page_url(&archive("https://oe1wkl.at/antennen?seite=2")).as_deref(),
            Some("https://oe1wkl.at/antennen?seite=2")
        );
        assert_eq!(page_url(&archive("file:///Users/x/a.html")), None);
        assert_eq!(page_url(&archive("applewebdata://1234")), None);
        assert_eq!(page_url(&NSData::with_bytes(b"not a plist")), None);
    }

    /// A pasteboard of its own with one item holding `data` as `kind`.
    fn board_with(kind: &str, data: &NSData) -> Retained<NSPasteboard> {
        let board = NSPasteboard::pasteboardWithUniqueName();
        board.clearContents();
        let item = NSPasteboardItem::new();
        assert!(item.setData_forType(data, &NSString::from_str(kind)));
        assert!(item.setString_forType(
            &NSString::from_str("https://example.org/bild.png"),
            &NSString::from_str("public.url"),
        ));
        let item = objc2::runtime::ProtocolObject::from_retained(item);
        assert!(board.writeObjects(&objc2_foundation::NSArray::from_retained_slice(&[item])));
        board
    }

    #[test]
    fn a_copied_picture_is_read_as_png_or_jpeg() {
        let png = NSData::with_bytes(include_bytes!("../../../src-tauri/icons/32x32.png"));
        let tiff = NSBitmapImageRep::imageRepWithData(&png)
            .and_then(|rep| rep.TIFFRepresentation())
            .unwrap();
        for (kind, data, extension) in [
            ("public.png", &png, "png"),
            ("public.tiff", &tiff, "png"),
            ("public.jpeg", &png, "jpg"),
        ] {
            let board = board_with(kind, data);
            let read = read_pasteboard(&board);
            // SAFETY: `releaseGlobally` takes no arguments and returns nothing.
            let () = unsafe { objc2::msg_send![&board, releaseGlobally] };
            assert_eq!(read.pictures.len(), 1, "{kind}");
            assert_eq!(read.pictures[0].extension, extension, "{kind}");
            assert!(!read.pictures[0].bytes.is_empty(), "{kind}");
            assert_eq!(read.url.as_deref(), Some("https://example.org/bild.png"));
        }
    }

    #[test]
    fn file_urls_give_paths() {
        assert_eq!(
            file_path("file:///tmp/Rechnung%20Huber.pdf"),
            Some(PathBuf::from("/tmp/Rechnung Huber.pdf"))
        );
        assert_eq!(file_path("https://example.org/a.pdf"), None);
        assert_eq!(file_path("not a url"), None);
    }
}
