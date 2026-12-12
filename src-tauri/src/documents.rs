// SPDX-License-Identifier: Apache-2.0
//! PDFs shown in notes (format.md §5.5, ADR-0062): the page sizes, one page
//! drawn as a picture, Quick Look (for pictures in notes too), and the
//! download of a PDF only in iCloud.
//! `PDFKit` draws the pages on Apple's platforms; others get their own
//! renderer behind the same commands later (N-05).
//!
//! All resolve the link as `read_linked_file` does; all but the download
//! refuse a file that is not on this device before anything reads it.
//! Drawing blocks, so it runs on a blocking thread, never on the runtime's
//! own or the main thread.

use serde::Serialize;
use tauri::{AppHandle, State};

use crate::{AppState, CmdResult, CommandError, with_vault};

/// A page's size in points, as shown (turned pages swapped).
#[derive(Serialize)]
pub struct PageSize {
    width: f64,
    height: f64,
}

/// What the note needs before it draws a PDF's pages.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfInfo {
    pages: Vec<PageSize>,
    /// The file needs a password; its pages are not drawn.
    locked: bool,
}

/// The page sizes of the PDF a link in a note points to.
#[tauri::command]
pub async fn pdf_info(
    state: State<'_, AppState>,
    note_path: String,
    link: String,
) -> CmdResult<PdfInfo> {
    let vault = with_vault(&state, |vault| Ok(vault.clone()))?;
    blocking(move || {
        imp::info(&vault, &note_path, &link).map(|info| PdfInfo {
            pages: info
                .pages
                .into_iter()
                .map(|(width, height)| PageSize { width, height })
                .collect(),
            locked: info.locked,
        })
    })
    .await
}

/// Page `page` (from 0) of the PDF a link in a note points to, `width` pixels
/// wide, as a PNG or JPEG.
#[tauri::command]
pub async fn pdf_page(
    state: State<'_, AppState>,
    note_path: String,
    link: String,
    page: usize,
    width: usize,
) -> CmdResult<tauri::ipc::Response> {
    let vault = with_vault(&state, |vault| Ok(vault.clone()))?;
    blocking(move || imp::page(&vault, &note_path, &link, page, width))
        .await
        .map(tauri::ipc::Response::new)
}

/// Shows the file a link in a note points to in Quick Look, such as a PDF
/// (ADR-0062 rule 5) or a picture: the system's panel on the Mac, its viewer
/// on the iPhone. Returns once it is shown.
#[tauri::command]
pub async fn quick_look_linked(
    app: AppHandle,
    state: State<'_, AppState>,
    note_path: String,
    link: String,
) -> CmdResult<()> {
    let vault = with_vault(&state, |vault| Ok(vault.clone()))?;
    blocking(move || imp::quick_look(&app, &vault, &note_path, &link)).await
}

/// Asks iCloud to download the file a link in a note points to, such as a PDF
/// it shows (ADR-0062 rule 6). Returns at once; the note asks again for the
/// PDF until it is there.
#[tauri::command]
pub async fn download_linked_file(
    app: AppHandle,
    state: State<'_, AppState>,
    note_path: String,
    link: String,
) -> CmdResult<()> {
    let full = with_vault(&state, |vault| Ok(vault.linked_file(&note_path, &link)?))?;
    crate::vault_location::download(&app, &full)
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> CmdResult<T> + Send + 'static,
) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(CommandError::other)?
}

/// The kinds the UI tells apart, besides the vault's own (`notDownloaded`,
/// `invalidPath`): `notFound` (no file), `locked` (needs a password),
/// `notPdf` (`PDFKit` cannot open it) and `unsupported` (no renderer here).
fn error(kind: &'static str, message: impl ToString) -> CommandError {
    CommandError {
        kind,
        ..CommandError::other(message)
    }
}

/// The page sizes and lock of a PDF, independent of the platform's types.
struct Info {
    pages: Vec<(f64, f64)>,
    locked: bool,
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
mod imp {
    use std::io;

    use schnipsle_core::vault::{Vault, VaultError};

    use tauri::AppHandle;

    use super::{Info, error};
    use crate::{CmdResult, CommandError};

    pub(super) fn info(vault: &Vault, note_path: &str, link: &str) -> CmdResult<Info> {
        let info = vault
            .with_linked_file(note_path, link, |path| Ok(schnipsle_apple::pdf_info(path)?))
            .map_err(to_command_error)?;
        Ok(Info {
            pages: info.pages.iter().map(|p| (p.width, p.height)).collect(),
            locked: info.locked,
        })
    }

    pub(super) fn page(
        vault: &Vault,
        note_path: &str,
        link: &str,
        page: usize,
        width: usize,
    ) -> CmdResult<Vec<u8>> {
        vault
            .with_linked_file(note_path, link, |path| {
                Ok(schnipsle_apple::pdf_page(path, page, width)?.bytes)
            })
            .map_err(to_command_error)
    }

    pub(super) fn quick_look(
        app: &AppHandle,
        vault: &Vault,
        note_path: &str,
        link: &str,
    ) -> CmdResult<()> {
        // Checked as for drawing; Quick Look reads the file itself afterwards.
        let path = vault
            .with_linked_file(note_path, link, |path| Ok(path.to_owned()))
            .map_err(to_command_error)?;
        #[cfg(target_os = "macos")]
        {
            let (sender, receiver) = std::sync::mpsc::channel();
            app.run_on_main_thread(move || {
                let _ = sender.send(schnipsle_apple::quick_look(&path));
            })
            .map_err(CommandError::other)?;
            receiver
                .recv()
                .map_err(CommandError::other)?
                .map_err(CommandError::other)
        }
        #[cfg(target_os = "ios")]
        {
            use tauri_plugin_vault_access::VaultAccessExt as _;
            app.vault_access()
                .quick_look(&path.to_string_lossy())
                .map_err(CommandError::other)
        }
    }

    fn to_command_error(e: VaultError) -> CommandError {
        match e {
            VaultError::Io(io) => match io.kind() {
                io::ErrorKind::NotFound => error("notFound", io),
                io::ErrorKind::PermissionDenied => error("locked", io),
                io::ErrorKind::InvalidData => error("notPdf", io),
                _ => CommandError::other(io),
            },
            other => other.into(),
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "ios")))]
mod imp {
    use schnipsle_core::vault::Vault;
    use tauri::AppHandle;

    use super::{Info, error};
    use crate::CmdResult;

    const NOT_HERE: &str = "PDFs are not drawn on this platform yet";

    pub(super) fn info(_vault: &Vault, _note_path: &str, _link: &str) -> CmdResult<Info> {
        Err(error("unsupported", NOT_HERE))
    }

    pub(super) fn page(
        _vault: &Vault,
        _note_path: &str,
        _link: &str,
        _page: usize,
        _width: usize,
    ) -> CmdResult<Vec<u8>> {
        Err(error("unsupported", NOT_HERE))
    }

    pub(super) fn quick_look(
        _app: &AppHandle,
        _vault: &Vault,
        _note_path: &str,
        _link: &str,
    ) -> CmdResult<()> {
        Err(error("unsupported", NOT_HERE))
    }
}
