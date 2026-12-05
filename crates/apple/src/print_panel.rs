// SPDX-License-Identifier: Apache-2.0
//! Printing a PDF on the Mac with the system's print panel (ADR-0059).
//!
//! [`print_document`] opens the file with `PDFKit` and runs its print operation
//! as a sheet on the app's window, with the print panel (printer, copies,
//! pages, preview, Save as PDF) and the progress panel. Pages larger than the
//! printer's paper are scaled down to fit; none are enlarged. The result
//! arrives through a callback on the main thread once the sheet has closed.

use std::cell::Cell;
use std::ffi::c_void;
use std::io;
use std::path::Path;

use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObjectProtocol};
use objc2::{
    AnyThread as _, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel,
};
use objc2_app_kit::{NSApplication, NSPrintInfo, NSPrintOperation};
use objc2_foundation::{NSObject, NSString, NSURL};
use objc2_pdf_kit::{PDFDocument, PDFPrintScalingMode};

type Done = Box<dyn FnOnce(io::Result<bool>)>;

struct State {
    done: Cell<Option<Done>>,
    /// The document being printed, held until the operation has run.
    _document: Retained<PDFDocument>,
    /// The job itself, as nothing else holds on to it until it has finished.
    keep: Cell<Option<Retained<PanelJob>>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SchnipslePrintPanelJob"]
    #[ivars = State]
    struct PanelJob;

    unsafe impl NSObjectProtocol for PanelJob {}

    impl PanelJob {
        #[unsafe(method(printOperationDidRun:success:contextInfo:))]
        fn did_run(&self, _operation: &NSPrintOperation, success: Bool, _context: *mut c_void) {
            if let Some(done) = self.ivars().done.take() {
                done(Ok(success.as_bool()));
            }
            // Dropped last: `self` may go with it.
            let _job = self.ivars().keep.take();
        }
    }
);

impl PanelJob {
    fn new(mtm: MainThreadMarker, state: State) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(state);
        // SAFETY: `NSObject`'s init on a fresh object.
        unsafe { msg_send![super(this), init] }
    }
}

/// Shows the print panel for the PDF at `path`, as a sheet on the app's key
/// or main window, with `title` as the name of the print job. `done` gets
/// whether it printed (`false` if the user cancelled), on the main thread
/// once the sheet has closed. Call on the main thread.
pub fn print_document(path: &Path, title: &str, done: impl FnOnce(io::Result<bool>) + 'static) {
    let Some(mtm) = MainThreadMarker::new() else {
        done(Err(io::Error::other(
            "The print panel can only be shown from the main thread",
        )));
        return;
    };
    if let Err(e) = start(mtm, path, title, Box::new(done)) {
        // `start` hands `done` on only once the sheet is up, so it is still here.
        let (error, done) = *e;
        done(Err(error));
    }
}

type Failed = Box<(io::Error, Done)>;

fn start(mtm: MainThreadMarker, path: &Path, title: &str, done: Done) -> Result<(), Failed> {
    let fail = |why: &str, done: Done| -> Failed {
        Box::new((io::Error::other(format!("Could not print: {why}")), done))
    };
    let app = NSApplication::sharedApplication(mtm);
    let Some(window) = app.keyWindow().or_else(|| app.mainWindow()) else {
        return Err(fail("there is no window to show the print panel on", done));
    };
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    // SAFETY: a file URL; `initWithURL:` returns nil for a file that is not a PDF.
    let Some(document) = (unsafe { PDFDocument::initWithURL(PDFDocument::alloc(), &url) }) else {
        return Err(fail("the PDF could not be opened", done));
    };
    // The shared print info, so the printer and its settings carry over from
    // one print to the next, as in other apps.
    let info = NSPrintInfo::sharedPrintInfo();
    // SAFETY: a valid print info and a scaling mode PDFKit defines.
    let operation = unsafe {
        document.printOperationForPrintInfo_scalingMode_autoRotate(
            Some(&info),
            PDFPrintScalingMode::PageScaleDownToFit,
            true,
            mtm,
        )
    };
    let Some(operation) = operation else {
        return Err(fail("PDFKit made no print operation", done));
    };
    operation.setJobTitle(Some(&NSString::from_str(title)));
    operation.setShowsPrintPanel(true);
    operation.setShowsProgressPanel(true);
    let job = PanelJob::new(
        mtm,
        State {
            done: Cell::new(Some(done)),
            _document: document,
            keep: Cell::new(None),
        },
    );
    job.ivars().keep.set(Some(job.clone()));
    // SAFETY: the delegate lives until its selector has run (`keep`), and the
    // selector has the signature AppKit calls it with; no context is passed.
    unsafe {
        operation.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
            &window,
            Some(&job),
            Some(sel!(printOperationDidRun:success:contextInfo:)),
            std::ptr::null_mut(),
        );
    }
    Ok(())
}
