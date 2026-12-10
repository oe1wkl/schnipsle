// SPDX-License-Identifier: Apache-2.0
//! PDFs shown in notes (format.md §5.5, ADR-0062): the page sizes, and one
//! page drawn as a picture. `PDFKit` draws them on Apple's platforms; others
//! get their own renderer behind the same commands later (N-05).
//!
//! Both resolve the link as `read_linked_file` does and refuse a file that
//! is not on this device before anything reads it. Drawing blocks, so it
//! runs on a blocking thread, never on the runtime's own or the main thread.

use serde::Serialize;
use tauri::State;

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
}
