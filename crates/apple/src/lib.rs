// SPDX-License-Identifier: Apache-2.0
//! Apple platform services for Schnipsle (ADR-0015).
//!
//! [`FileCoordinator`] implements `schnipsle_core::Coordinator` with
//! `NSFileCoordinator`, so vault reads and writes on macOS and iOS cooperate with
//! iCloud Drive and other apps (format.md §10). [`VaultPresenter`] is an
//! `NSFilePresenter` on the vault folder that reports changes made elsewhere, and
//! [`ICloudVersions`] lists and resolves iCloud conflict versions (ADR-0006).
//! [`print_pdf`] turns an HTML page into a PDF with real pages (ADR-0022), and
//! [`find_anchors`] finds the texts of the links that printing on iOS loses (ADR-0037).
//! On macOS, [`share_files`] shows the share menu for an export,
//! [`print_document`] the print panel for a PDF (ADR-0059), and
//! [`ask_before_terminating`] holds back quitting until the open note is saved
//! (ADR-0042). [`send_edit_action`] hands Undo and Redo to the key window
//! (ADR-0066). [`set_dock_menu`] adds items to the Dock icon's menu, and
//! [`serve_new_notes`] answers the app's services (ADR-0064). [`group_folder`]
//! finds the folder the app shares with its share extension.
//! [`pdf_info`] and [`pdf_page`] draw a PDF's pages for its note, and on macOS
//! [`quick_look`] shows it in the Quick Look panel (ADR-0062).
//! [`convert_picture`] turns a picture many programs cannot show into one they can
//! (ADR-0027), and [`is_turned`] tells one that only its orientation turns upright
//! (ADR-0028).
//! [`footprint`] reads the app's memory, and [`device_model`] and
//! [`system_version`] tell what it runs on, for the measurements of ADR-0045.
//! [`BulkLister`] lists folders with their files' times and sizes in a few
//! system calls (ADR-0047), and [`download`] asks iCloud for a file that is
//! not on this device (ADR-0050).
//!
//! This is one of two crates allowed to use `unsafe`. Every `unsafe` block carries
//! a `// SAFETY:` comment, and the public API is safe. On other platforms the
//! crate is empty.

#[cfg(any(target_os = "macos", target_os = "ios"))]
mod anchors;
#[cfg(any(target_os = "macos", target_os = "ios"))]
mod clipboard;
#[cfg(any(target_os = "macos", target_os = "ios"))]
mod coordinator;
#[cfg(target_os = "macos")]
mod dock_menu;
#[cfg(any(target_os = "macos", target_os = "ios"))]
mod download;
#[cfg(target_os = "macos")]
mod edit_action;
#[cfg(target_os = "macos")]
mod front_app;
#[cfg(any(target_os = "macos", target_os = "ios"))]
mod group;
#[cfg(any(target_os = "macos", target_os = "ios"))]
mod listing;

#[cfg(target_os = "macos")]
mod pdf;
#[cfg(target_os = "ios")]
mod pdf_ios;
#[cfg(any(target_os = "macos", target_os = "ios"))]
mod pdf_pages;
#[cfg(any(target_os = "macos", target_os = "ios"))]
mod picture;
#[cfg(any(target_os = "macos", target_os = "ios"))]
mod presenter;
#[cfg(target_os = "macos")]
mod print_panel;
#[cfg(any(target_os = "macos", target_os = "ios"))]
mod process;
#[cfg(target_os = "macos")]
mod quick_look;
#[cfg(target_os = "macos")]
mod rich_text;
#[cfg(target_os = "macos")]
mod services;
#[cfg(target_os = "macos")]
mod share;
#[cfg(target_os = "macos")]
mod terminate;
#[cfg(any(target_os = "macos", target_os = "ios"))]
mod versions;

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use anchors::{AnchorText, FoundLine, find_anchors};
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use clipboard::{Clipboard, ClipboardPicture, read_clipboard};
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use coordinator::FileCoordinator;
#[cfg(target_os = "macos")]
pub use dock_menu::set_dock_menu;
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use download::download;
#[cfg(target_os = "macos")]
pub use edit_action::{EditAction, send_edit_action};
#[cfg(target_os = "macos")]
pub use front_app::{give_front_back, note_link, watch_front_app};
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use group::group_folder;
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use listing::BulkLister;
#[cfg(target_os = "macos")]
pub use pdf::{PdfPage, WebArchivePage, default_paper, print_pdf, print_web_archive};
#[cfg(target_os = "ios")]
pub use pdf_ios::{PdfPage, print_pdf};
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use pdf_pages::{PageImage, PageKind, PageSize, PdfInfo, pdf_info, pdf_page, pdf_text};
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use picture::{ConvertedPicture, convert_picture, is_turned};
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use presenter::VaultPresenter;
#[cfg(target_os = "macos")]
pub use print_panel::print_document;
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use process::{Footprint, device_model, footprint, system_version};
#[cfg(target_os = "macos")]
pub use quick_look::quick_look;
#[cfg(target_os = "macos")]
pub use rich_text::html_of_archived_text;
#[cfg(target_os = "macos")]
pub use services::{FROM_FILES, FROM_LINK, FROM_TEXT, serve_new_notes};
#[cfg(target_os = "macos")]
pub use share::share_files;
#[cfg(target_os = "macos")]
pub use terminate::{ask_before_terminating, reply_to_terminate};
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use versions::ICloudVersions;
