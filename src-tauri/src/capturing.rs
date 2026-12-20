// SPDX-License-Identifier: Apache-2.0
//! Quick capture (ADR-0064) as commands: New Note from Clipboard (the Mac
//! and the iPhone), files given to the app (dropped on its Dock icon, opened
//! with it), files dropped on the note list, and on the Mac the service "New
//! Schnipsle Note" (rule 7); and what the share extension left (rule 9).
//! Each way in only collects what to capture; `schnipsle_core::capture`
//! writes the notes.
//!
//! Files given to the app and what Services sent wait here until the page
//! takes them, so that a drop or a service that starts the app is made into
//! notes once the vault is open. More than [`ASK_ABOVE`] files at once wait
//! for the user's OK.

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

/// What Services sent, waiting for the page (ADR-0064 rule 7): the
/// selection of each service chosen, in order.
#[cfg(target_os = "macos")]
#[derive(Default)]
pub struct Served(Mutex<Vec<schnipsle_apple::Clipboard>>);

#[cfg(target_os = "macos")]
impl Served {
    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<schnipsle_apple::Clipboard>> {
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
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        // On the iPhone, iOS may ask the user first; this waits for that,
        // off the main thread.
        let clipboard = schnipsle_apple::read_clipboard();
        with_vault(&state, |vault| {
            if clipboard.files.len() > ASK_ABOVE && !confirmed {
                return Ok(CaptureReport {
                    to_confirm: Some(clipboard.files.len()),
                    ..CaptureReport::default()
                });
            }
            let report = capture_board(&state, vault, clipboard, &untitled, &picture)?;
            read_texts(&app, &state, vault, &report);
            Ok(report)
        })
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    {
        let _ = (app, state, confirmed, untitled, picture);
        Err(CommandError::other(
            "New Note from Clipboard is on the Mac and the iPhone only",
        ))
    }
}

/// The notes what the clipboard or a service's pasteboard holds makes:
/// files a note each; else pictures, text and a web address one note.
#[cfg(any(target_os = "macos", target_os = "ios"))]
fn capture_board(
    state: &AppState,
    vault: &Vault,
    board: schnipsle_apple::Clipboard,
    untitled: &str,
    picture: &str,
) -> CmdResult<CaptureReport> {
    if !board.files.is_empty() {
        return Ok(capture_paths(state, vault, &board.files));
    }
    let capture = from_clipboard(board, untitled, picture).ok_or_else(|| CommandError {
        kind: "emptyClipboard",
        message: "The clipboard holds nothing a note can take".into(),
        current_hash: None,
        value: None,
    })?;
    let captured = vault.capture(&capture)?;
    Ok(CaptureReport {
        notes: vec![record(state, vault, captured)],
        ..CaptureReport::default()
    })
}

/// The note the clipboard's pictures, text and web address make; `None` if
/// it holds none of them.
#[cfg(any(target_os = "macos", target_os = "ios"))]
fn from_clipboard(
    clipboard: schnipsle_apple::Clipboard,
    untitled: &str,
    picture: &str,
) -> Option<schnipsle_core::capture::Capture> {
    // A link, else the page text from Safari came from.
    let url = clipboard
        .url
        .or(clipboard.page_url)
        .map(|u| u.trim().to_owned());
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

/// Makes the app answer the service "New Schnipsle Note" (ADR-0064 rule 7),
/// which `Info.macos.plist` declares. Call in `setup`.
#[cfg(target_os = "macos")]
pub fn serve(app: &AppHandle) {
    let handle = app.clone();
    if let Err(e) = schnipsle_apple::serve_new_notes(move |board| served(&handle, board)) {
        eprintln!("the Services menu items do not work: {e}");
    }
}

/// What a service sent (ADR-0064 rule 7): kept until the page takes it, with
/// the main window brought to the front, where the page opens the note made.
#[cfg(target_os = "macos")]
pub fn served(app: &AppHandle, board: schnipsle_apple::Clipboard) {
    use tauri::{Emitter as _, Manager as _};
    if board == schnipsle_apple::Clipboard::default() {
        return;
    }
    app.state::<AppState>().served.lock().push(board);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
    let _ = app.emit_to("main", "served", ());
}

/// Makes what Services sent into notes: selected text one note, selected
/// files a note each. With more than [`ASK_ABOVE`] files and not
/// `confirmed`, only says how many wait. Without a vault they keep waiting.
/// `untitled` and `picture` as for [`capture_clipboard`].
#[tauri::command]
#[allow(
    clippy::needless_pass_by_value,
    reason = "commands take their arguments by value"
)]
pub async fn capture_served(
    app: AppHandle,
    state: State<'_, AppState>,
    confirmed: bool,
    untitled: String,
    picture: String,
) -> CmdResult<CaptureReport> {
    #[cfg(target_os = "macos")]
    {
        let boards = state.served.lock().clone();
        if boards.is_empty() {
            return Ok(CaptureReport::default());
        }
        let files: usize = boards.iter().map(|board| board.files.len()).sum();
        if files > ASK_ABOVE && !confirmed {
            return Ok(CaptureReport {
                to_confirm: Some(files),
                ..CaptureReport::default()
            });
        }
        let taken = boards.len();
        let report = with_vault(&state, |vault| {
            let mut report = CaptureReport::default();
            for board in boards {
                let name = served_name(&board);
                match capture_board(&state, vault, board, &untitled, &picture) {
                    Ok(made) => {
                        report.notes.extend(made.notes);
                        report.folders.extend(made.folders);
                        report.failed.extend(made.failed);
                    }
                    // The selection is still where it came from (rule 4).
                    Err(e) => report.failed.push(Failure {
                        name,
                        message: e.message,
                    }),
                }
            }
            read_texts(&app, &state, vault, &report);
            Ok(report)
        })?;
        // What a service sent meanwhile waits for the next call.
        let mut served = state.served.lock();
        let made = taken.min(served.len());
        served.drain(..made);
        Ok(report)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, state, confirmed, untitled, picture);
        Ok(CaptureReport::default())
    }
}

/// What a message about a service's selection calls it: its first line of
/// text, else its web address.
#[cfg(target_os = "macos")]
fn served_name(board: &schnipsle_apple::Clipboard) -> String {
    const LONGEST: usize = 60;
    let line = board
        .text
        .as_deref()
        .and_then(|text| text.lines().map(str::trim).find(|line| !line.is_empty()))
        .or(board.url.as_deref())
        .unwrap_or_default();
    if line.chars().count() > LONGEST {
        let cut: String = line.chars().take(LONGEST - 1).collect();
        format!("{}…", cut.trim_end())
    } else {
        line.to_owned()
    }
}

/// Forgets what Services sent, when the user does not want it.
#[tauri::command]
pub async fn discard_served(state: State<'_, AppState>) -> CmdResult<()> {
    #[cfg(target_os = "macos")]
    state.served.lock().clear();
    #[cfg(not(target_os = "macos"))]
    let _ = state;
    Ok(())
}

/// Forgets the files given to the app, when the user does not want them.
#[tauri::command]
pub async fn discard_given_files(state: State<'_, AppState>) -> CmdResult<()> {
    state.given.lock().clear();
    Ok(())
}

/// The app group the app has in common with its share extension. The Mac's is
/// named after the team, as such a group needs no provisioning profile there.
#[cfg(any(target_os = "macos", target_os = "ios"))]
const APP_GROUP: &str = if cfg!(target_os = "ios") {
    IPHONE_GROUP
} else {
    MAC_GROUP
};
#[cfg(any(target_os = "macos", target_os = "ios"))]
const IPHONE_GROUP: &str = "group.cc.kraml.schnipsle";
#[cfg(any(target_os = "macos", target_os = "ios"))]
const MAC_GROUP: &str = "F44LJ6Y4F9.cc.kraml.schnipsle";

/// The folder in it where the extension leaves what was shared.
#[cfg(any(target_os = "macos", target_os = "ios"))]
const SHARED_INBOX: &str = "shared";

/// Makes what the share extension left into notes, in the order shared
/// (ADR-0064 rule 9). What cannot be made into a note stays for the next
/// time, and the report says why. Does nothing in an app signed without the
/// app group, as `pnpm tauri dev` makes it on the Mac.
#[tauri::command]
pub async fn capture_shared(
    app: AppHandle,
    state: State<'_, AppState>,
) -> CmdResult<CaptureReport> {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        use schnipsle_core::shared;

        // A page loaded anew may ask while its predecessor's call still runs;
        // the same entry must not be made into a note twice.
        static FILING: Mutex<()> = Mutex::new(());
        let Some(group) = schnipsle_apple::group_folder(APP_GROUP) else {
            return Ok(CaptureReport::default());
        };
        let inbox = group.join(SHARED_INBOX);
        with_vault(&state, |vault| {
            let _filing = FILING
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let mut report = CaptureReport::default();
            for entry in shared::waiting(&inbox).map_err(CommandError::other)? {
                let filed = vault.file_shared(&entry);
                for captured in filed.notes {
                    report.notes.push(record(&state, vault, captured));
                }
                if let Some((name, e)) = filed.failed {
                    report.failed.push(Failure {
                        name,
                        message: CommandError::from(e).message,
                    });
                }
            }
            if let Err(e) = shared::tidy(&inbox) {
                eprintln!("leftovers of the share extension not removed: {e}");
            }
            read_texts(&app, &state, vault, &report);
            Ok(report)
        })
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    {
        let _ = (app, state);
        Ok(CaptureReport::default())
    }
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

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn the_share_extension_and_the_app_use_the_same_inbox() {
        let swift = include_str!("../gen/apple/SchnipsleShare/SharedEntry.swift");
        for (group, entitlements) in [
            (
                IPHONE_GROUP,
                [
                    include_str!("../gen/apple/schnipsle_iOS/schnipsle_iOS.entitlements"),
                    include_str!("../gen/apple/SchnipsleShare/SchnipsleShare.entitlements"),
                ],
            ),
            (
                MAC_GROUP,
                [
                    include_str!("../Entitlements.plist"),
                    include_str!("../macos/SchnipsleShare/SchnipsleShare.entitlements"),
                ],
            ),
        ] {
            assert!(swift.contains(&format!("\"{group}\"")), "{group}");
            for file in entitlements {
                assert!(
                    file.contains(&format!("<string>{group}</string>")),
                    "{group}"
                );
            }
        }
        assert!(swift.contains(&format!("\"{SHARED_INBOX}\"")));
    }

    /// What follows `<key>NSExtensionActivationRule</key>`, its spaces removed.
    fn activation_rule(plist: &str) -> String {
        let (_, rule) = plist
            .split_once("<key>NSExtensionActivationRule</key>")
            .unwrap();
        let (rule, _) = rule.split_once("</dict>").unwrap();
        rule.split_whitespace().collect()
    }

    #[test]
    fn both_share_extensions_take_the_same_things() {
        assert_eq!(
            activation_rule(include_str!("../macos/SchnipsleShare/Info.plist")),
            activation_rule(include_str!("../gen/apple/SchnipsleShare/Info.plist")),
        );
    }

    #[test]
    fn info_plist_declares_the_services_the_provider_answers() {
        let plist = include_str!("../Info.macos.plist");
        for message in [
            schnipsle_apple::FROM_TEXT,
            schnipsle_apple::FROM_FILES,
            schnipsle_apple::FROM_LINK,
        ] {
            assert!(
                plist.contains(&format!("<string>{message}</string>")),
                "{message} is not declared"
            );
        }
    }

    #[test]
    fn text_from_a_web_page_keeps_the_pages_address() {
        let capture = from_clipboard(
            schnipsle_apple::Clipboard {
                text: Some("Dipol am Balkon".to_owned()),
                page_url: Some("https://oe1wkl.at/antennen".to_owned()),
                ..schnipsle_apple::Clipboard::default()
            },
            "Picture 13 Dec",
            "Picture",
        )
        .unwrap();
        assert_eq!(capture.text.as_deref(), Some("Dipol am Balkon"));
        assert_eq!(capture.url.as_deref(), Some("https://oe1wkl.at/antennen"));
        assert_eq!(capture.title, None);
        // A link of its own wins, with its title.
        let link = from_clipboard(
            schnipsle_apple::Clipboard {
                url: Some("https://oe1wkl.at/".to_owned()),
                url_title: Some("OE1WKL".to_owned()),
                page_url: Some("https://example.org/".to_owned()),
                ..schnipsle_apple::Clipboard::default()
            },
            "Picture 13 Dec",
            "Picture",
        )
        .unwrap();
        assert_eq!(link.url.as_deref(), Some("https://oe1wkl.at/"));
        assert_eq!(link.title.as_deref(), Some("OE1WKL"));
        // A picture alone gets the title it is given.
        let picture = from_clipboard(
            schnipsle_apple::Clipboard {
                pictures: vec![schnipsle_apple::ClipboardPicture {
                    extension: "png",
                    bytes: vec![1, 2, 3],
                }],
                ..schnipsle_apple::Clipboard::default()
            },
            "Picture 13 Dec",
            "Picture",
        )
        .unwrap();
        assert_eq!(picture.title.as_deref(), Some("Picture 13 Dec"));
        assert_eq!(picture.files[0].name, "Picture.png");
    }

    #[test]
    fn a_selection_is_named_by_its_first_line() {
        let board = |text: &str| schnipsle_apple::Clipboard {
            text: Some(text.to_owned()),
            ..schnipsle_apple::Clipboard::default()
        };
        assert_eq!(
            served_name(&board("\n  Antenne am Balkon \nDipol")),
            "Antenne am Balkon"
        );
        let long =
            "Ein sehr langer erster Satz, der nicht in eine Meldung passt, weil er so lang ist";
        let name = served_name(&board(long));
        assert_eq!(name.chars().count(), 60);
        assert!(name.ends_with('…'));
        let url = schnipsle_apple::Clipboard {
            url: Some("https://oe1wkl.at".to_owned()),
            ..schnipsle_apple::Clipboard::default()
        };
        assert_eq!(served_name(&url), "https://oe1wkl.at");
    }
}
