// SPDX-License-Identifier: Apache-2.0
//! Quick Look for a file of a note on the Mac, such as a PDF it shows
//! (ADR-0062 rule 5): the system's preview panel, with every page, search,
//! and Open with Preview.
//!
//! The shared `QLPreviewPanel` shows what the first object in the responder
//! chain that accepts to control it provides. The app's window has none of
//! its own, so a small controller is put into the chain behind the window
//! once and gives the panel the one file asked for.

use std::cell::RefCell;
use std::io;
use std::path::Path;

use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSApplication, NSResponder};
use objc2_foundation::{NSInteger, NSURL};
use objc2_quick_look_ui::{QLPreviewItem, QLPreviewPanel, QLPreviewPanelDataSource};

/// What the controller shows: the file asked for last.
#[derive(Default)]
struct Shown {
    url: RefCell<Option<Retained<NSURL>>>,
}

define_class!(
    #[unsafe(super(NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SchnipsleQuickLookController"]
    #[ivars = Shown]
    struct Controller;

    impl Controller {
        #[unsafe(method(acceptsPreviewPanelControl:))]
        fn accepts(&self, _panel: Option<&QLPreviewPanel>) -> bool {
            self.ivars().url.borrow().is_some()
        }

        #[unsafe(method(beginPreviewPanelControl:))]
        fn begin(&self, panel: Option<&QLPreviewPanel>) {
            if let Some(panel) = panel {
                // SAFETY: the panel asks its controller to set itself as the
                // data source; `self` lives as long as the window's chain.
                unsafe { panel.setDataSource(Some(ProtocolObject::from_ref(self))) };
            }
        }

        #[unsafe(method(endPreviewPanelControl:))]
        fn end(&self, panel: Option<&QLPreviewPanel>) {
            if let Some(panel) = panel {
                // SAFETY: the controller gives up the panel it controlled.
                unsafe { panel.setDataSource(None) };
            }
        }
    }

    unsafe impl NSObjectProtocol for Controller {}

    unsafe impl QLPreviewPanelDataSource for Controller {
        #[unsafe(method(numberOfPreviewItemsInPreviewPanel:))]
        fn count(&self, _panel: Option<&QLPreviewPanel>) -> NSInteger {
            NSInteger::from(self.ivars().url.borrow().is_some())
        }

        #[unsafe(method_id(previewPanel:previewItemAtIndex:))]
        fn item(
            &self,
            _panel: Option<&QLPreviewPanel>,
            _index: NSInteger,
        ) -> Option<Retained<ProtocolObject<dyn QLPreviewItem>>> {
            self.ivars()
                .url
                .borrow()
                .clone()
                .map(ProtocolObject::from_retained)
        }
    }
);

impl Controller {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Shown::default());
        // SAFETY: `init` of `NSResponder`, on an allocated instance.
        unsafe { msg_send![super(this), init] }
    }
}

thread_local! {
    /// The controller, once it is in the window's responder chain.
    static CONTROLLER: RefCell<Option<Retained<Controller>>> = const { RefCell::new(None) };
}

/// Shows the file at `path` in the Quick Look panel, or in the panel already
/// open. Returns at once. Call on the main thread.
///
/// # Errors
/// If not on the main thread, or there is no window to show it for.
pub fn quick_look(path: &Path) -> io::Result<()> {
    let mtm = MainThreadMarker::new()
        .ok_or_else(|| io::Error::other("Quick Look can only be shown from the main thread"))?;
    let url = NSURL::from_file_path(path)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a file path"))?;
    let app = NSApplication::sharedApplication(mtm);
    let window = app
        .keyWindow()
        .or_else(|| app.mainWindow())
        .ok_or_else(|| io::Error::other("There is no window to show Quick Look for"))?;

    let controller = CONTROLLER.with_borrow_mut(|slot| {
        slot.get_or_insert_with(|| {
            let controller = Controller::new(mtm);
            // Behind the window, before whatever came after it.
            // SAFETY: the window is live; reading its next responder.
            let after = unsafe { window.nextResponder() };
            // SAFETY: links the controller to the rest of the chain, on the main thread.
            unsafe { controller.setNextResponder(after.as_deref()) };
            let responder: &NSResponder = &controller;
            // SAFETY: the window keeps the controller in its chain; the
            // controller also lives in `CONTROLLER` for the app's lifetime.
            unsafe { window.setNextResponder(Some(responder)) };
            controller
        })
        .clone()
    });
    controller.ivars().url.replace(Some(url));

    // SAFETY: on the main thread, as the marker shows.
    let panel = unsafe { QLPreviewPanel::sharedPreviewPanel(mtm) }
        .ok_or_else(|| io::Error::other("Quick Look is not available"))?;
    // SAFETY: the panel finds its controller in the chain of the key window.
    unsafe { panel.updateController() };
    if panel.isVisible() {
        // SAFETY: the panel is controlled by `controller`, which has the new file.
        unsafe { panel.reloadData() };
    } else {
        panel.makeKeyAndOrderFront(None);
    }
    Ok(())
}
