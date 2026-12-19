// SPDX-License-Identifier: Apache-2.0
//! The iPhone's and iPad's clipboard, read with `UIKit` (ADR-0064 rule 5).
//!
//! iOS asks the user before an app reads what another app copied ("Allow
//! Paste"), unless they allowed it for Schnipsle in Settings; that is the
//! system's rule. The answer is waited for here, so call this off the main
//! thread, from an `async` command.

use objc2::rc::Retained;
use objc2_foundation::{NSData, NSIndexSet, NSString};
use objc2_ui_kit::{UIImage, UIPasteboard};

use super::{Clipboard, ClipboardPicture, WEB_ARCHIVE, page_url};

/// The quality of a picture made JPEG, such as a photo copied from Photos
/// as HEIC.
const JPEG_QUALITY: f64 = 0.9;

/// What the general clipboard holds now: pictures, a web address with its
/// name if the copying app gave one, plain text, and the address of the web
/// page text was copied from in Safari. Files copied in Files come as their
/// content, so only pictures among them are taken.
#[must_use]
pub fn read_clipboard() -> Clipboard {
    let board = UIPasteboard::generalPasteboard();
    // SAFETY: `UIPasteboard` is thread-safe (Sendable), and the app does not
    // change the general pasteboard while it reads it; so for the other
    // reads below.
    let url = unsafe { board.URL() }
        .and_then(|url| url.absoluteString())
        .map(|url| url.to_string());
    // SAFETY: as above.
    let text = unsafe { board.string() }.map(|text| text.to_string());
    let page_url = WEB_ARCHIVE
        .iter()
        .find_map(|kind| board.dataForPasteboardType(&NSString::from_str(kind)))
        .and_then(|archive| page_url(&archive));
    Clipboard {
        files: Vec::new(),
        pictures: pictures(&board),
        url_title: url
            .as_ref()
            .and_then(|_| board.dataForPasteboardType(&NSString::from_str("public.url-name")))
            .and_then(|name| String::from_utf8(name.to_vec()).ok())
            .filter(|name| !name.trim().is_empty()),
        url: url.filter(|url| !url.is_empty()),
        text: text.filter(|text| !text.is_empty()),
        page_url,
    }
}

/// The clipboard's pictures, one per item: PNG or JPEG as they are, any
/// other picture (HEIC, TIFF, …) made JPEG.
fn pictures(board: &UIPasteboard) -> Vec<ClipboardPicture> {
    // SAFETY: as in `read_clipboard`.
    let count = usize::try_from(unsafe { board.numberOfItems() }).unwrap_or(0);
    let mut out = Vec::new();
    let mut others = false;
    for index in 0..count {
        let item = NSIndexSet::indexSetWithIndex(index);
        let data = |kind: &str| -> Option<Retained<NSData>> {
            board
                .dataForPasteboardType_inItemSet(&NSString::from_str(kind), Some(&item))?
                .firstObject()
        };
        if let Some(png) = data("public.png") {
            out.push(ClipboardPicture {
                extension: "png",
                bytes: png.to_vec(),
            });
        } else if let Some(jpeg) = data("public.jpeg") {
            out.push(ClipboardPicture {
                extension: "jpg",
                bytes: jpeg.to_vec(),
            });
        } else {
            others = true;
        }
    }
    // SAFETY: as in `read_clipboard`.
    if out.is_empty() && others && unsafe { board.hasImages() } {
        // SAFETY: as in `read_clipboard`.
        let images = unsafe { board.images() };
        out.extend(
            images
                .iter()
                .flat_map(|images| images.iter())
                .filter_map(|image| {
                    jpeg(&image).map(|bytes| ClipboardPicture {
                        extension: "jpg",
                        bytes,
                    })
                }),
        );
    }
    out
}

fn jpeg(image: &UIImage) -> Option<Vec<u8>> {
    image
        .jpeg_representation(JPEG_QUALITY)
        .map(|data| data.to_vec())
}
