// SPDX-License-Identifier: Apache-2.0
//! What the clipboard holds, for New Note from Clipboard (ADR-0064 rule 5):
//! files copied in the Finder, pictures, a web address with the title the
//! copying app gave it, and plain text.

use std::path::PathBuf;

use objc2::rc::Retained;
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSPasteboard, NSPasteboardItem};
use objc2_foundation::{NSDictionary, NSString, NSURL};

/// A picture on the clipboard, as PNG or JPEG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardPicture {
    /// `png` or `jpg`.
    pub extension: &'static str,
    /// The picture's bytes.
    pub bytes: Vec<u8>,
}

/// What the clipboard holds that a note can take.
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
}

/// What the general clipboard holds now. Any thread.
#[must_use]
pub fn read_clipboard() -> Clipboard {
    let board = NSPasteboard::generalPasteboard();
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
    use super::*;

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
