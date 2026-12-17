// SPDX-License-Identifier: Apache-2.0
//! What the clipboard holds, for New Note from Clipboard (ADR-0064 rule 5):
//! files copied in the Finder, pictures, a web address with the title the
//! copying app gave it, plain text, and the address of the web page text was
//! copied from, where Safari gives it. Services hand over their selection on
//! a pasteboard too, read the same way (`crate::serve_new_notes`, on the Mac).
//!
//! The Mac reads `NSPasteboard` ([`appkit`]), the iPhone and iPad
//! `UIPasteboard` ([`uikit`]); both give a [`Clipboard`].

use std::path::PathBuf;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{
    NSData, NSDictionary, NSPropertyListMutabilityOptions, NSPropertyListSerialization, NSString,
};

#[cfg(target_os = "macos")]
mod appkit;
#[cfg(target_os = "ios")]
mod uikit;

#[cfg(target_os = "macos")]
pub use appkit::read_clipboard;
#[cfg(target_os = "macos")]
pub(crate) use appkit::read_pasteboard;
#[cfg(target_os = "ios")]
pub use uikit::read_clipboard;

/// The types of a web archive, which `WebKit` apps such as Safari put beside
/// selected text: its UTI, and the older name some apps still use.
pub(crate) const WEB_ARCHIVE: [&str; 2] =
    ["com.apple.webarchive", "Apple Web Archive pasteboard type"];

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
    /// Files copied in the Finder, in their order; none on the iPhone.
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

/// The address of a web archive's main resource, if it is a web page's.
pub(crate) fn page_url(archive: &NSData) -> Option<String> {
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
}
