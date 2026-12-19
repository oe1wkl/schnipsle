// SPDX-License-Identifier: Apache-2.0
//! The Mac's clipboard and the pasteboards of Services, read with `AppKit`.

use std::path::PathBuf;

use objc2::rc::Retained;
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSPasteboard, NSPasteboardItem};
use objc2_foundation::{NSDictionary, NSString, NSURL};

use super::{Clipboard, ClipboardPicture, WEB_ARCHIVE, page_url};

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
    use objc2_foundation::NSData;

    use super::*;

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
        let png = NSData::with_bytes(include_bytes!("../../../../src-tauri/icons/32x32.png"));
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
