// SPDX-License-Identifier: Apache-2.0
//! Quick entry (ADR-0064 rules 6 and 8): a form with a title, text, tags and
//! files, which Save writes as one note through `Vault::capture`. On the
//! desktop it is a window of its own over every other app ([`panel`]); on the
//! iPhone and iPad it is a sheet over the main page, opened from New's menu.
//!
//! What the form holds is kept in `quick-entry.json` in the app's data folder
//! as the user types ([`Draft`]), so closing it or quitting the app keeps it;
//! only Save and Discard remove it. Files added to it are copied into
//! `quick-entry-files/` beside it until then.
//!
//! A `schnipsle://new` link (rule 8), from a bookmarklet, Shortcuts or any
//! other app, opens the form and fills it in with the link's title, text,
//! address and tags, unless it holds an entry not yet saved; only the user's
//! Save writes the note.

#[cfg(desktop)]
pub mod panel;

use std::io;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use schnipsle_core::capture::{Draft, NewLink};
use serde::Serialize;
use tauri::{AppHandle, Emitter as _, Manager as _, State};

use crate::capturing::{CapturedNote, record};
use crate::{AppState, CmdResult, CommandError, folder_name, header, with_vault};

/// The form's draft, in the app's data folder.
const DRAFT_FILE: &str = "quick-entry.json";

/// The copies of the draft's files, in the app's data folder.
const FILES_DIR: &str = "quick-entry-files";

/// What the last link brought, until the form takes it.
#[derive(Default)]
pub struct WaitingLink(Mutex<Option<NewLink>>);

/// Removes copies of files that no draft holds any more. Call in `setup`.
pub fn tidy(app: &AppHandle) {
    if let Ok(dir) = files_dir(app) {
        let draft = load_draft(app).ok().flatten().unwrap_or_default();
        if let Err(e) = draft.tidy(&dir) {
            eprintln!("old files of the quick entry form not removed: {e}");
        }
    }
}

/// A `schnipsle://new` link (ADR-0064 rule 8): opens the form, which fills
/// itself in with what the link brought when it next asks for its state.
/// Any other link of the app's scheme is ignored. The scheme is declared with
/// `CFBundleURLTypes` in `Info.macos.plist` and `Info.ios.plist`.
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub fn link(app: &AppHandle, link: &str) {
    let Some(entry) = NewLink::parse(link) else {
        eprintln!("a schnipsle: link other than schnipsle://new is ignored");
        return;
    };
    *app.state::<WaitingLink>()
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(entry);
    #[cfg(target_os = "macos")]
    {
        // macOS brings Schnipsle to the front for the link; the app the user
        // was in gets it back when the panel closes.
        schnipsle_apple::note_link();
        panel::show(app);
    }
    // The page opens its sheet. A page that does not listen yet, as when the
    // link started the app, asks `quick_entry_link_waits` once a vault is open.
    #[cfg(target_os = "ios")]
    let _ = app.emit("quick-entry-link", ());
}

/// Whether a link waits for the form, for the iPhone's page.
#[tauri::command]
pub async fn quick_entry_link_waits(waiting: State<'_, WaitingLink>) -> CmdResult<bool> {
    Ok(waiting
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_some())
}

fn draft_file(app: &AppHandle) -> CmdResult<PathBuf> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(CommandError::other)?
        .join(DRAFT_FILE))
}

fn files_dir(app: &AppHandle) -> CmdResult<PathBuf> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(CommandError::other)?
        .join(FILES_DIR))
}

/// Forgets the draft and its copies of files, after Save or Discard.
fn forget_draft(app: &AppHandle) -> CmdResult<()> {
    Draft::remove(&draft_file(app)?).map_err(CommandError::other)?;
    Draft::default()
        .tidy(&files_dir(app)?)
        .map_err(CommandError::other)
}

/// The draft kept, if any. A damaged file is set aside under another name,
/// not overwritten, and the form starts empty.
fn load_draft(app: &AppHandle) -> CmdResult<Option<Draft>> {
    let file = draft_file(app)?;
    match Draft::load(&file) {
        Ok(draft) => Ok(draft),
        Err(e) if e.kind() == io::ErrorKind::InvalidData => {
            let aside =
                file.with_extension(format!("damaged-{}.json", schnipsle_core::stamp::now_ms()));
            eprintln!(
                "the quick entry draft is damaged ({e}); kept as {}",
                aside.display()
            );
            std::fs::rename(&file, &aside).map_err(CommandError::other)?;
            Ok(None)
        }
        Err(e) => Err(CommandError::other(e)),
    }
}

/// What the form shows when it opens.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryState {
    /// What the form held when it was last closed, if anything.
    draft: Option<Draft>,
    /// The tags field of a new entry: the open vault's inbox tag with its
    /// `#`, or empty.
    new_tags: String,
    /// The open vault's name, where Save writes; `None` if none is open.
    vault: Option<String>,
    /// Why the open vault is read-only, if it is.
    read_only: Option<String>,
    /// What a link brought since the form last asked, which fills in the
    /// form if it holds nothing yet; `None` until a vault is open.
    link: Option<NewLink>,
}

/// What the form shows: the draft kept and the vault Save writes to.
#[tauri::command]
#[allow(
    clippy::needless_pass_by_value,
    reason = "commands take their arguments by value"
)]
pub async fn quick_entry_state(
    app: AppHandle,
    state: State<'_, AppState>,
    waiting: State<'_, WaitingLink>,
) -> CmdResult<EntryState> {
    let draft = load_draft(&app)?;
    let open = with_vault(&state, |vault| {
        let tag = vault
            .settings()
            .ok()
            .and_then(|s| s.inbox_tag().map(|tag| format!("#{tag}")))
            .unwrap_or_default();
        let name = vault
            .identity()
            .and_then(|i| i.name.clone())
            .unwrap_or_else(|| folder_name(vault.root()));
        Ok((tag, name, vault.read_only().map(str::to_owned)))
    })
    .ok();
    let (new_tags, vault, read_only) = match open {
        Some((tag, name, read_only)) => (tag, Some(name), read_only),
        None => (String::new(), None, None),
    };
    // Taken last, when nothing can fail any more, and only with a vault
    // open: its inbox tag goes before the link's tags. A link that started
    // the app waits for the vault, which tells the form when it opens.
    let link = vault.as_ref().and_then(|_| {
        waiting
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    });
    Ok(EntryState {
        draft,
        new_tags,
        vault,
        read_only,
        link,
    })
}

/// Keeps what the form holds, so that closing it or quitting the app does
/// not lose it.
#[tauri::command]
#[allow(
    clippy::needless_pass_by_value,
    reason = "commands take their arguments by value"
)]
pub async fn keep_quick_entry(app: AppHandle, draft: Draft) -> CmdResult<()> {
    draft.save(&draft_file(&app)?).map_err(CommandError::other)
}

/// Discard: forgets what the form held, with its copies of files.
#[tauri::command]
#[allow(
    clippy::needless_pass_by_value,
    reason = "commands take their arguments by value"
)]
pub async fn discard_quick_entry(app: AppHandle) -> CmdResult<()> {
    forget_draft(&app)
}

/// Keeps a copy of a file added to the form and returns its path. The
/// body is the file's bytes; the header `x-name` its name, percent-encoded.
#[tauri::command]
#[allow(
    clippy::needless_pass_by_value,
    reason = "commands take their arguments by value"
)]
pub async fn stage_quick_entry_file(
    app: AppHandle,
    request: tauri::ipc::Request<'_>,
) -> CmdResult<PathBuf> {
    let name = header(&request, "x-name")?;
    let bytes = match request.body() {
        tauri::ipc::InvokeBody::Raw(bytes) => bytes.as_slice(),
        tauri::ipc::InvokeBody::Json(_) => {
            return Err(CommandError::other("the file's bytes are missing"));
        }
    };
    Draft::stage(&files_dir(&app)?, &name, bytes).map_err(CommandError::other)
}

/// Removes the copy of a file taken off the form's list.
#[tauri::command]
#[allow(
    clippy::needless_pass_by_value,
    reason = "commands take their arguments by value"
)]
pub async fn unstage_quick_entry_file(app: AppHandle, path: PathBuf) -> CmdResult<()> {
    Draft::unstage(&files_dir(&app)?, &path).map_err(CommandError::other)
}

/// The bytes of a copy of a file on the form, for a picture it shows small.
#[tauri::command]
#[allow(
    clippy::needless_pass_by_value,
    reason = "commands take their arguments by value"
)]
pub async fn read_quick_entry_file(
    app: AppHandle,
    path: PathBuf,
) -> CmdResult<tauri::ipc::Response> {
    Draft::read_staged(&files_dir(&app)?, &path)
        .map(tauri::ipc::Response::new)
        .map_err(CommandError::other)
}

/// Save: writes the form's entry as one note (ADR-0064 rule 1), forgets
/// the draft, closes the panel and tells the main window. If the note
/// cannot be written, the form keeps everything and shows why (rule 4).
#[tauri::command]
#[allow(
    clippy::needless_pass_by_value,
    reason = "commands take their arguments by value"
)]
pub async fn save_quick_entry(
    app: AppHandle,
    state: State<'_, AppState>,
    draft: Draft,
) -> CmdResult<CapturedNote> {
    if !draft.has_content() {
        return Err(CommandError {
            kind: "nothingToSave",
            ..CommandError::other("There is nothing to save")
        });
    }
    let capture = draft.capture().map_err(CommandError::other)?;
    let note = with_vault(&state, |vault| {
        let captured = vault.capture(&capture)?;
        let note = record(&state, vault, captured);
        if !capture.files.is_empty() {
            // The text of a PDF, for search (ADR-0063).
            state.index.read_texts(&app, vault, None);
        }
        Ok(note)
    })?;
    if let Err(e) = forget_draft(&app) {
        eprintln!(
            "the quick entry draft was not removed after saving: {}",
            e.message
        );
    }
    let _ = app.emit("quick-entry-saved", &note);
    // The iPhone's page closes its sheet itself.
    #[cfg(desktop)]
    panel::hide(&app);
    Ok(note)
}

#[cfg(all(test, any(target_os = "macos", target_os = "ios")))]
mod tests {
    use schnipsle_core::capture::LINK_SCHEME;

    #[test]
    fn info_plists_declare_the_links_scheme() {
        for plist in [
            include_str!("../Info.macos.plist"),
            include_str!("../Info.ios.plist"),
        ] {
            let schemes = plist
                .split_once("<key>CFBundleURLSchemes</key>")
                .expect("CFBundleURLSchemes is declared")
                .1;
            let first = schemes
                .split_once("<string>")
                .and_then(|(_, rest)| rest.split_once("</string>"))
                .map(|(scheme, _)| scheme);
            assert_eq!(first, Some(LINK_SCHEME));
        }
    }
}
