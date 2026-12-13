// SPDX-License-Identifier: Apache-2.0
//! Quick capture (ADR-0064) as commands, the first step: New Note from
//! Clipboard, files given to the app (dropped on its Dock icon, opened with
//! it) and files dropped on the note list. Each way in only collects what to
//! capture; `schnipsle_core::capture` writes the notes.
//!
//! Files given to the app wait here until the page takes them, so that a drop
//! that starts the app is made into notes once the vault is open. More than
//! [`ASK_ABOVE`] files at once wait for the user's OK.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use schnipsle_core::Vault;
use schnipsle_core::capture::{Captured, CapturedFile};
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::{AppState, CmdResult, CommandError, header, indexing, reindex, with_vault};

/// More files than this at once become notes only after the user agrees
/// (ADR-0064 rule 3).
const ASK_ABOVE: usize = 10;

/// Files given to the app, waiting for the page to take them.
#[derive(Default)]
pub struct GivenFiles(Mutex<Vec<PathBuf>>);

impl GivenFiles {
    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<PathBuf>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// What a capture made. Serialized with camelCase names.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureReport {
    /// The notes made, in order.
    pub notes: Vec<CapturedNote>,
    /// The names of folders, which are not taken.
    pub folders: Vec<String>,
    /// Files that did not become notes, with why.
    pub failed: Vec<Failure>,
    /// Set if nothing was written: this many files wait for the user's OK.
    pub to_confirm: Option<usize>,
}

/// A note made, with the notes that had its attachments already.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CapturedNote {
    #[serde(flatten)]
    pub captured: Captured,
    /// The titles of other notes that link to its attachments.
    pub also_in: Vec<String>,
}

/// A file that did not become a note.
#[derive(Debug, Serialize)]
pub struct Failure {
    pub name: String,
    pub message: String,
}

/// Indexes a captured note and names the notes that link to its
/// attachments already.
pub(crate) fn record(state: &AppState, vault: &Vault, captured: Captured) -> CapturedNote {
    let mut also_in: Vec<String> = Vec::new();
    for path in &captured.known_attachments {
        let notes = state
            .index
            .read(vault, |index| index.notes_linking(path))
            .and_then(Result::ok)
            .unwrap_or_default();
        for (_, title) in notes {
            if !also_in.contains(&title) {
                also_in.push(title);
            }
        }
    }
    reindex(state, vault, &[indexing::note_key(&captured.path)]);
    CapturedNote { captured, also_in }
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// One document note per file; folders are named, not taken.
fn capture_paths(state: &AppState, vault: &Vault, paths: &[PathBuf]) -> CaptureReport {
    let mut report = CaptureReport::default();
    for path in paths {
        if path.is_dir() {
            report.folders.push(file_name(path));
            continue;
        }
        let captured = CapturedFile::read(path)
            .map_err(|e| e.to_string())
            .and_then(|file| {
                vault
                    .capture_file(&file, &[], true)
                    .map_err(|e| CommandError::from(e).message)
            });
        match captured {
            Ok(captured) => report.notes.push(record(state, vault, captured)),
            Err(message) => report.failed.push(Failure {
                name: file_name(path),
                message,
            }),
        }
    }
    report
}

/// Reads the PDFs of new notes for their text, in the background (ADR-0063).
fn read_texts(app: &AppHandle, state: &AppState, vault: &Vault, report: &CaptureReport) {
    if !report.notes.is_empty() {
        state.index.read_texts(app, vault, None);
    }
}

/// New Note from Clipboard (ADR-0064 rule 5): files copied in the Finder
/// become a note each; else pictures, text and a web address become one
/// note. `untitled` is the title of a note with only pictures; `picture`
/// names its pictures (`Picture.png`, `Picture 2.png`, …).
#[tauri::command]
#[allow(
    clippy::needless_pass_by_value,
    reason = "commands take their arguments by value"
)]
pub async fn capture_clipboard(
    app: AppHandle,
    state: State<'_, AppState>,
    confirmed: bool,
    untitled: String,
    picture: String,
) -> CmdResult<CaptureReport> {
    #[cfg(target_os = "macos")]
    {
        let clipboard = schnipsle_apple::read_clipboard();
        with_vault(&state, |vault| {
            if !clipboard.files.is_empty() {
                if clipboard.files.len() > ASK_ABOVE && !confirmed {
                    return Ok(CaptureReport {
                        to_confirm: Some(clipboard.files.len()),
                        ..CaptureReport::default()
                    });
                }
                let report = capture_paths(&state, vault, &clipboard.files);
                read_texts(&app, &state, vault, &report);
                return Ok(report);
            }
            let capture =
                from_clipboard(clipboard, &untitled, &picture).ok_or_else(|| CommandError {
                    kind: "emptyClipboard",
                    message: "The clipboard holds nothing a note can take".into(),
                    current_hash: None,
                    value: None,
                })?;
            let captured = vault.capture(&capture)?;
            let report = CaptureReport {
                notes: vec![record(&state, vault, captured)],
                ..CaptureReport::default()
            };
            read_texts(&app, &state, vault, &report);
            Ok(report)
        })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, state, confirmed, untitled, picture);
        Err(CommandError::other(
            "New Note from Clipboard is on the Mac only",
        ))
    }
}

/// The note the clipboard's pictures, text and web address make; `None` if
/// it holds none of them.
#[cfg(target_os = "macos")]
fn from_clipboard(
    clipboard: schnipsle_apple::Clipboard,
    untitled: &str,
    picture: &str,
) -> Option<schnipsle_core::capture::Capture> {
    let url = clipboard.url.map(|u| u.trim().to_owned());
    // Safari copies a link's address as its text too.
    let text = clipboard
        .text
        .filter(|t| !t.trim().is_empty() && Some(t.trim()) != url.as_deref());
    let files: Vec<CapturedFile> = clipboard
        .pictures
        .into_iter()
        .enumerate()
        .map(|(i, p)| CapturedFile {
            name: if i == 0 {
                format!("{picture}.{}", p.extension)
            } else {
                format!("{picture} {}.{}", i + 1, p.extension)
            },
            bytes: p.bytes,
            created_ms: None,
        })
        .collect();
    if url.is_none() && text.is_none() && files.is_empty() {
        return None;
    }
    let title = clipboard
        .url_title
        .filter(|t| url.is_some() && !t.trim().is_empty() && Some(t.trim()) != url.as_deref())
        .or_else(|| (url.is_none() && text.is_none()).then(|| untitled.to_owned()));
    Some(schnipsle_core::capture::Capture {
        title,
        text,
        url,
        files,
        inbox: true,
        ..schnipsle_core::capture::Capture::default()
    })
}

/// Files given to the app (its Dock icon, Open With): kept until the page
/// takes them (ADR-0064 rule 3). Only the Mac hands files to the app so far.
#[cfg(target_os = "macos")]
pub fn given(app: &AppHandle, paths: Vec<PathBuf>) {
    use tauri::{Emitter as _, Manager as _};
    if paths.is_empty() {
        return;
    }
    app.state::<AppState>().given.lock().extend(paths);
    let _ = app.emit("files-given", ());
}

/// Makes the files given to the app into notes, one each. With more than
/// [`ASK_ABOVE`] and not `confirmed`, only says how many wait. Without a
/// vault they keep waiting.
#[tauri::command]
pub async fn capture_given_files(
    app: AppHandle,
    state: State<'_, AppState>,
    confirmed: bool,
) -> CmdResult<CaptureReport> {
    let paths = state.given.lock().clone();
    if paths.is_empty() {
        return Ok(CaptureReport::default());
    }
    if paths.len() > ASK_ABOVE && !confirmed {
        return Ok(CaptureReport {
            to_confirm: Some(paths.len()),
            ..CaptureReport::default()
        });
    }
    let report = with_vault(&state, |vault| {
        let report = capture_paths(&state, vault, &paths);
        read_texts(&app, &state, vault, &report);
        Ok(report)
    })?;
    // Files given while these were made wait for the next call; files
    // discarded meanwhile are gone already.
    let mut given = state.given.lock();
    let made = paths.len().min(given.len());
    given.drain(..made);
    Ok(report)
}

/// Forgets the files given to the app, when the user does not want them.
#[tauri::command]
pub async fn discard_given_files(state: State<'_, AppState>) -> CmdResult<()> {
    state.given.lock().clear();
    Ok(())
}

/// Makes one file dropped on the note list into a document note. The body is
/// the file's bytes; the headers `x-name` (its name, percent-encoded) and
/// `x-modified` (its date in ms since the epoch, if known).
#[tauri::command]
pub async fn capture_dropped_file(
    app: AppHandle,
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> CmdResult<CapturedNote> {
    let name = header(&request, "x-name")?;
    let created_ms = header(&request, "x-modified")
        .ok()
        .and_then(|ms| ms.parse::<u64>().ok());
    let bytes = match request.body() {
        tauri::ipc::InvokeBody::Raw(bytes) => bytes.clone(),
        tauri::ipc::InvokeBody::Json(value) => {
            serde_json::from_value::<Vec<u8>>(value.clone()).map_err(CommandError::other)?
        }
    };
    let file = CapturedFile {
        name,
        bytes,
        created_ms,
    };
    with_vault(&state, |vault| {
        let captured = vault.capture_file(&file, &[], true)?;
        let note = record(&state, vault, captured);
        state.index.read_texts(&app, vault, None);
        Ok(note)
    })
}
