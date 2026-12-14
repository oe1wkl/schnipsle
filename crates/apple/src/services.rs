// SPDX-License-Identifier: Apache-2.0
//! "New Schnipsle Note" in the Services menu of every app, for selected text
//! and links, and in the Finder, for selected files (ADR-0064 rule 7).
//!
//! `Info.macos.plist` declares the services (`NSServices`), each with a
//! message: [`FROM_TEXT`], [`FROM_FILES`] and [`FROM_LINK`].
//! Text comes with the web archive Safari makes of it, if it is from a web
//! page, for the page's address. `AppKit` sends it, with the
//! selection on a pasteboard, to the object set as the app's services
//! provider, launching the app first if it is not running. The pasteboard is
//! only good while the message lasts, so the provider [`serve_new_notes`]
//! sets reads it at once, as the clipboard is read, and hands on what it
//! holds.

use std::cell::RefCell;
use std::io;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSApplication, NSPasteboard};
use objc2_foundation::NSString;

use crate::clipboard::{Clipboard, read_pasteboard};

/// The `NSMessage` of the service for selected text, as `Info.macos.plist`
/// declares it.
pub const FROM_TEXT: &str = "newNoteFromText";
/// The `NSMessage` of the service for files selected in the Finder.
pub const FROM_FILES: &str = "newNoteFromFiles";
/// The `NSMessage` of the service for a link.
pub const FROM_LINK: &str = "newNoteFromLink";

/// What each service's message calls.
struct Served(Box<dyn Fn(Clipboard)>);

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SchnipsleServicesProvider"]
    #[ivars = Served]
    struct Provider;

    // The selectors are `NSMessage` followed by the arguments every service
    // gets: the pasteboard, the service's `NSUserData`, and a place for an
    // error message, which these leave empty.
    impl Provider {
        #[unsafe(method(newNoteFromText:userData:error:))]
        fn from_text(
            &self,
            board: Option<&NSPasteboard>,
            _data: Option<&NSString>,
            _error: *mut *mut NSString,
        ) {
            self.serve(board);
        }

        #[unsafe(method(newNoteFromFiles:userData:error:))]
        fn from_files(
            &self,
            board: Option<&NSPasteboard>,
            _data: Option<&NSString>,
            _error: *mut *mut NSString,
        ) {
            self.serve(board);
        }

        #[unsafe(method(newNoteFromLink:userData:error:))]
        fn from_link(
            &self,
            board: Option<&NSPasteboard>,
            _data: Option<&NSString>,
            _error: *mut *mut NSString,
        ) {
            self.serve(board);
        }
    }
);

impl Provider {
    fn new(mtm: MainThreadMarker, served: Served) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(served);
        // SAFETY: `init` of `NSObject`, on an allocated instance.
        unsafe { msg_send![super(this), init] }
    }

    fn serve(&self, board: Option<&NSPasteboard>) {
        if let Some(board) = board {
            (self.ivars().0)(read_pasteboard(board));
        }
    }
}

thread_local! {
    /// The provider, alive for the app's lifetime.
    static PROVIDER: RefCell<Option<Retained<Provider>>> = const { RefCell::new(None) };
}

/// Makes the app answer its services: each time the user chooses one,
/// `served` is called on the main thread with what the selection holds
/// (files selected in the Finder as [`Clipboard::files`], selected text as
/// [`Clipboard::text`] with [`Clipboard::page_url`], a link as
/// [`Clipboard::url`]). A second call replaces `served`. Call on the main
/// thread as the app starts (in Tauri, in `setup`), so a service that
/// launched the app finds its provider.
///
/// # Errors
/// If not on the main thread.
pub fn serve_new_notes(served: impl Fn(Clipboard) + 'static) -> io::Result<()> {
    let mtm = MainThreadMarker::new()
        .ok_or_else(|| io::Error::other("Services can only be set up from the main thread"))?;
    let provider = Provider::new(mtm, Served(Box::new(served)));
    let object: &AnyObject = provider.as_ref();
    // SAFETY: the provider answers the messages `Info.macos.plist` declares,
    // with the arguments AppKit sends them. `PROVIDER` keeps it alive for the
    // app's lifetime, whether or not AppKit retains it.
    unsafe { NSApplication::sharedApplication(mtm).setServicesProvider(Some(object)) };
    PROVIDER.with_borrow_mut(|slot| *slot = Some(provider));
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use objc2::runtime::ProtocolObject;
    use objc2_app_kit::{NSPasteboardItem, NSPasteboardWriting};
    use objc2_foundation::NSArray;

    use super::*;

    /// A pasteboard of its own with `items`, each a list of (type, string).
    fn board(items: &[&[(&str, &str)]]) -> Retained<NSPasteboard> {
        let board = NSPasteboard::pasteboardWithUniqueName();
        board.clearContents();
        let items: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> =
            items
                .iter()
                .map(|kinds| {
                    let item = NSPasteboardItem::new();
                    for (kind, value) in *kinds {
                        assert!(item.setString_forType(
                            &NSString::from_str(value),
                            &NSString::from_str(kind)
                        ));
                    }
                    ProtocolObject::from_retained(item)
                })
                .collect();
        assert!(board.writeObjects(&NSArray::from_retained_slice(&items)));
        board
    }

    /// Gives the pasteboard server back the pasteboard `board` made.
    fn release(board: &NSPasteboard) {
        // SAFETY: `releaseGlobally` takes no arguments and returns nothing;
        // the pasteboard is not used after it.
        let () = unsafe { msg_send![board, releaseGlobally] };
    }

    #[test]
    fn selected_text_is_read() {
        let board = board(&[&[(
            "public.utf8-plain-text",
            "Antenne am Balkon\nDipol, 2 × 10 m",
        )]]);
        let read = read_pasteboard(&board);
        release(&board);
        assert_eq!(
            read.text.as_deref(),
            Some("Antenne am Balkon\nDipol, 2 × 10 m")
        );
        assert!(read.files.is_empty());
    }

    #[test]
    fn text_from_a_web_page_brings_its_address() {
        let board = board(&[&[("public.utf8-plain-text", "Dipol am Balkon")]]);
        let archive = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict>\
             <key>WebMainResource</key><dict><key>WebResourceURL</key>\
             <string>https://oe1wkl.at/antennen</string></dict></dict></plist>";
        let items = board.pasteboardItems().unwrap();
        assert!(items.firstObject().unwrap().setData_forType(
            &objc2_foundation::NSData::with_bytes(archive.as_bytes()),
            &NSString::from_str("com.apple.webarchive"),
        ));
        let read = read_pasteboard(&board);
        release(&board);
        assert_eq!(read.text.as_deref(), Some("Dipol am Balkon"));
        assert_eq!(read.page_url.as_deref(), Some("https://oe1wkl.at/antennen"));
    }

    #[test]
    fn a_link_comes_with_its_title() {
        let board = board(&[&[
            ("public.url", "https://oe1wkl.at/"),
            ("public.url-name", "OE1WKL"),
        ]]);
        let read = read_pasteboard(&board);
        release(&board);
        assert_eq!(read.url.as_deref(), Some("https://oe1wkl.at/"));
        assert_eq!(read.url_title.as_deref(), Some("OE1WKL"));
    }

    #[test]
    fn selected_files_are_read_as_files_only() {
        // The Finder sends each file's name as text too.
        let board = board(&[
            &[
                ("public.file-url", "file:///tmp/Rechnung%20Huber.pdf"),
                ("public.utf8-plain-text", "Rechnung Huber.pdf"),
            ],
            &[("public.file-url", "file:///tmp/Scan.jpg")],
        ]);
        let read = read_pasteboard(&board);
        release(&board);
        assert_eq!(
            read.files,
            [
                PathBuf::from("/tmp/Rechnung Huber.pdf"),
                PathBuf::from("/tmp/Scan.jpg")
            ]
        );
        assert_eq!(read.text, None);
    }
}
