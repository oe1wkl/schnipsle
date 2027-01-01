// SPDX-License-Identifier: Apache-2.0
//! Schnipsle app shell: exposes `schnipsle-core` to the UI as Tauri commands.
//!
//! The UI never touches vault files; every file operation goes through a command
//! here (ADR-0003). Commands that may show system UI or wait for iOS are `async`,
//! so they run off the main thread.

mod capturing;
mod closing;
mod collecting;
mod documents;
mod exporting;
mod importing;
mod indexing;
mod manual;
mod measuring;
mod quick_entry;
mod retagging;
mod settings;
mod smart_folders;
mod songs;
#[cfg(desktop)]
mod strings;
#[cfg(desktop)]
mod updating;
mod vault_location;
mod watching;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use schnipsle_core::default_vault;
use schnipsle_core::layout::VAULT_FILE;
use schnipsle_core::{
    AddedAttachment, Comparison, Coordinator, Folder, FolderSort, LinkTarget, MovedNotes, NewNote,
    NoteContent, NoteEntry, OtherUsed, SavedNote, SearchHit, SortOrder, StrayNotes, Tag, TagFolder,
    TagSuggestion, TrashedNote, Vault, VaultError, Version, WordCount,
};
use serde::Serialize;
use tauri::State;

/// The currently opened vault, if any, and the watch reporting its changes.
#[derive(Default)]
struct AppState {
    vault: Mutex<Option<Vault>>,
    watch: Mutex<Option<watching::VaultWatch>>,
    /// A picked folder that is not a vault yet; [`create_vault`] makes it one
    /// once the user agreed.
    pending: Mutex<Option<PathBuf>>,
    /// The search index of the open vault (ADR-0009).
    index: indexing::SharedIndex,
    /// The import dry run the UI shows.
    import: importing::PendingImport,
    /// The last rename or removal of a tag in all notes, for Undo (ADR-0040,
    /// ADR-0065).
    last_retag: retagging::LastRetag,
    /// Files given to the app that wait for the page (ADR-0064).
    given: capturing::GivenFiles,
    /// What Services sent, waiting for the page (ADR-0064 rule 7).
    #[cfg(target_os = "macos")]
    served: capturing::Served,
}

/// Error sent to the UI: a machine-readable `kind` plus a message.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CommandError {
    kind: &'static str,
    message: String,
    /// For conflicts: the hash now on disk, to overwrite deliberately.
    current_hash: Option<String>,
    /// The path or name the error is about, so the UI can word it in its
    /// own language (ADR-0041 rule 5); `message` is the English text.
    value: Option<String>,
}

impl CommandError {
    // Takes ownership so it can be used as `.map_err(CommandError::other)`.
    #[allow(clippy::needless_pass_by_value)]
    fn other(message: impl ToString) -> Self {
        Self {
            kind: "other",
            message: message.to_string(),
            current_hash: None,
            value: None,
        }
    }
}

impl From<VaultError> for CommandError {
    fn from(e: VaultError) -> Self {
        let message = e.to_string();
        // On the iPhone a path is a long container path: the folder's name.
        let shown = |path: &Path| {
            Some(if cfg!(target_os = "ios") {
                folder_name(path)
            } else {
                path.display().to_string()
            })
        };
        let (kind, current_hash, value) = match e {
            VaultError::Conflict { current_hash, path } => ("conflict", current_hash, Some(path)),
            VaultError::NotDownloaded(path) => ("notDownloaded", None, Some(path)),
            VaultError::AlreadyExists(path) => ("alreadyExists", None, Some(path)),
            VaultError::InvalidPath(path) => ("invalidPath", None, Some(path)),
            VaultError::NotADirectory(path) => ("notADirectory", None, shown(&path)),
            VaultError::NotAVault(path) => ("notAVault", None, shown(&path)),
            VaultError::InsideVault(path) => ("insideVault", None, shown(&path)),
            VaultError::ReadOnly(_) => ("readOnly", None, None),
            VaultError::InvalidId(id) => ("invalidId", None, Some(id)),
            VaultError::Io(_) => ("io", None, None),
        };
        Self {
            kind,
            message,
            current_hash,
            value,
        }
    }
}

type CmdResult<T> = Result<T, CommandError>;

/// What the UI needs to know about an opened vault.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VaultInfo {
    name: String,
    path: String,
    /// Where the vault is, as the Files app (iPhone) or Finder (Mac) says it,
    /// or as `~/…` (Mac); shown instead of the long path. `None` where the
    /// path is shown (`vault_location::place`).
    place: Option<schnipsle_core::place::Place>,
    /// Why the vault is read-only (format.md §2), if it is.
    read_only: Option<String>,
}

/// The result of picking or restoring a folder.
#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Opened {
    /// The folder is a vault and is now open.
    Vault(VaultInfo),
    /// The folder is not a vault yet. With the user's consent,
    /// [`create_vault`] moves `items` into `notes/` and opens it.
    Setup {
        name: String,
        path: String,
        items: Vec<String>,
        notes: usize,
        /// Items only in iCloud; their download has been requested.
        not_downloaded: Vec<String>,
    },
}

/// The platform's file coordination (ADR-0015).
fn coordinator() -> Arc<dyn Coordinator> {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    return Arc::new(schnipsle_apple::FileCoordinator);
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    return Arc::new(schnipsle_core::Uncoordinated);
}

/// Adds the platform's sync conflict versions (ADR-0006) and its way of
/// listing folders (ADR-0047).
fn with_platform(vault: Vault) -> Vault {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    return vault
        .with_sync_conflicts(Arc::new(schnipsle_apple::ICloudVersions))
        .with_folder_lister(Arc::new(schnipsle_apple::BulkLister));
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    return vault;
}

fn folder_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// Opens the folder at `path` if it is a vault (format.md §1), else tells the
/// UI what making it one would move. Never changes anything.
fn open_folder(app: &tauri::AppHandle, state: &AppState, path: &Path) -> CmdResult<Opened> {
    let start = std::time::Instant::now();
    match Vault::open_with(path, coordinator()) {
        Ok(vault) => {
            let info = remember(app, state, vault)?;
            measuring::record("openVault", start.elapsed(), measuring::Detail::default());
            return Ok(Opened::Vault(info));
        }
        Err(VaultError::NotAVault(_)) => {}
        Err(e @ VaultError::NotDownloaded(_)) => {
            request_download(app, &path.join(VAULT_FILE));
            return Err(e.into());
        }
        Err(e) => return Err(e.into()),
    }
    match schnipsle_core::inspect(path, coordinator())? {
        Folder::NoVault {
            items,
            notes,
            not_downloaded,
        } => {
            for name in &not_downloaded {
                request_download(app, &path.join(name));
            }
            *state.pending.lock().map_err(CommandError::other)? = Some(path.to_owned());
            Ok(Opened::Setup {
                name: folder_name(path),
                path: path.display().to_string(),
                items,
                notes,
                not_downloaded,
            })
        }
        Folder::InsideVault { root } => Err(VaultError::InsideVault(root).into()),
        // vault.yaml arrived since the attempt above: open it.
        Folder::Vault | Folder::VaultNotDownloaded => Ok(Opened::Vault(remember(
            app,
            state,
            Vault::open_with(path, coordinator())?,
        )?)),
    }
}

/// Asks iCloud for a file; failures only mean the user has to wait longer.
fn request_download(app: &tauri::AppHandle, file: &Path) {
    if let Err(e) = vault_location::download(app, file) {
        eprintln!(
            "download of {} not requested: {}",
            file.display(),
            e.message
        );
    }
}

/// Makes `vault` the open vault and starts watching it.
fn remember(app: &tauri::AppHandle, state: &AppState, vault: Vault) -> CmdResult<VaultInfo> {
    let ids = indexing::IndexIds::new(state.index.clone(), vault.root().to_owned());
    let vault = with_platform(vault).with_notes_by_id(Arc::new(ids));
    let path = vault.root();
    let info = VaultInfo {
        name: vault
            .identity()
            .and_then(|i| i.name.clone())
            .unwrap_or_else(|| folder_name(path)),
        path: path.display().to_string(),
        place: vault_location::place(app, path),
        read_only: vault.read_only().map(str::to_owned),
    };
    *state.pending.lock().map_err(CommandError::other)? = None;
    // Stop watching the previous vault before the new one is reported.
    let mut watch = state.watch.lock().map_err(CommandError::other)?;
    *watch = None;
    // Without events the UI still re-checks when it becomes visible, so a
    // watch that fails to start must not keep the vault from opening.
    *watch = watching::start(app, &vault, state.index.clone())
        .inspect_err(|e| eprintln!("vault changes will not be reported: {e}"))
        .ok();
    state.index.open_for(app, &vault);
    tidy_in_background(&vault);
    *state.vault.lock().map_err(CommandError::other)? = Some(vault);
    // An open quick entry panel shows where Save writes, and its inbox tag.
    #[cfg(desktop)]
    let _ = tauri::Emitter::emit_to(app, quick_entry::panel::LABEL, "quick-entry-vault", ());
    Ok(info)
}

/// Without holding up the UI: clears temporary files a crash left behind,
/// keeping their text in the history (ADR-0042), then applies the history
/// retention (ADR-0011).
fn tidy_in_background(vault: &Vault) {
    let vault = vault.clone();
    let spawned = std::thread::Builder::new()
        .name("vault-tidy".into())
        .spawn(move || {
            let now = schnipsle_core::stamp::now_ms();
            match vault.clear_leftovers(now) {
                Err(VaultError::ReadOnly(_)) => {}
                Ok(found) => {
                    for note in &found.stored {
                        eprintln!("text left by a crash stored in the history of {note}");
                    }
                    for (file, why) in &found.kept {
                        eprintln!("temporary file {file} kept: {why}");
                    }
                }
                Err(e) => eprintln!("temporary files not checked: {e}"),
            }
            match vault.thin_history(vault.retention(), now) {
                Ok(0) | Err(VaultError::ReadOnly(_)) => {}
                Ok(n) => eprintln!("history: {n} old snapshots removed"),
                Err(e) => eprintln!("history not thinned: {e}"),
            }
        });
    if let Err(e) = spawned {
        eprintln!("vault not tidied: {e}");
    }
}

/// Updates the index for notes the app itself wrote: on iOS no event reports
/// them (the presenter ignores its own coordinated writes).
fn reindex(state: &AppState, vault: &Vault, keys: &[String]) {
    state.index.update(vault, keys);
}

fn with_vault<T>(state: &AppState, f: impl FnOnce(&Vault) -> CmdResult<T>) -> CmdResult<T> {
    // Clone out of the lock: file coordination can wait for iCloud, and that
    // must not hold up every other command.
    let vault = state
        .vault
        .lock()
        .map_err(CommandError::other)?
        .clone()
        .ok_or_else(|| CommandError {
            kind: "noVault",
            message: "No vault folder is open".into(),
            current_hash: None,
            value: None,
        })?;
    f(&vault)
}

/// Lets the user pick a vault folder; `None` if cancelled.
#[tauri::command]
async fn pick_vault(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> CmdResult<Option<Opened>> {
    match vault_location::pick(&app)? {
        Some(path) => open_folder(&app, &state, &path).map(Some),
        None => Ok(None),
    }
}

/// Re-opens the vault used last time, if it is still reachable.
#[tauri::command]
async fn restore_vault(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> CmdResult<Option<Opened>> {
    match vault_location::restore(&app)? {
        Some(path) => open_folder(&app, &state, &path).map(Some),
        None => Ok(None),
    }
}

/// What the first start did (ADR-0048 rules 1 to 5, ADR-0050 rules 2 to 4).
#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum FirstStart {
    /// This device has had a vault before: the UI asks for one as usual.
    NotFirst,
    /// The default vault is open.
    Opened {
        vault: VaultInfo,
        /// Made now, not found.
        made: bool,
        /// Why it is on this device only, if it is.
        local: Option<vault_location::LocalWhy>,
        /// The manual's book note in a vault made now, for the UI to open.
        manual: Option<String>,
    },
    /// iPhone: iCloud cannot be asked yet. The UI offers a folder on this
    /// device or one to choose, and calls [`wait_for_icloud`].
    Offline,
}

/// At a start with no vault remembered: makes or opens the default vault, if
/// this device has not had a vault before.
#[tauri::command]
async fn first_start(app: tauri::AppHandle, state: State<'_, AppState>) -> CmdResult<FirstStart> {
    if vault_location::had_vault(&app) {
        return Ok(FirstStart::NotFirst);
    }
    open_default_in(&app, &state, vault_location::default_folder(&app, false)?)
}

/// Waits until iCloud can be asked, after [`FirstStart::Offline`] (iPhone),
/// and gives the name of the vault there to open, if there is one. Opens
/// nothing.
#[tauri::command]
async fn wait_for_icloud(app: tauri::AppHandle) -> CmdResult<Option<String>> {
    let vault_location::DefaultFolder::ICloud { path, listed } =
        vault_location::default_folder(&app, true)?
    else {
        return Ok(None);
    };
    let listed = default_vault::Listed::from_paths(listed.iter().map(String::as_str));
    let choice = default_vault::choose(&path, |p| listed.spot(p, coordinator()))?;
    Ok((choice.spot == default_vault::Spot::Vault).then(|| folder_name(&choice.path)))
}

/// Makes or opens the default vault after [`FirstStart::Offline`]: on this
/// device (`local`), or in iCloud once it can be asked.
#[tauri::command]
async fn open_default_vault(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    local: bool,
) -> CmdResult<FirstStart> {
    let folder = if local {
        vault_location::DefaultFolder::Local {
            path: vault_location::local_folder(&app)?,
            why: vault_location::LocalWhy::Chosen,
        }
    } else {
        vault_location::default_folder(&app, true)?
    };
    open_default_in(&app, &state, folder)
}

fn open_default_in(
    app: &tauri::AppHandle,
    state: &AppState,
    folder: vault_location::DefaultFolder,
) -> CmdResult<FirstStart> {
    let (parent, listed, local) = match folder {
        vault_location::DefaultFolder::Offline => return Ok(FirstStart::Offline),
        vault_location::DefaultFolder::ICloud { path, listed } => (
            path,
            default_vault::Listed::from_paths(listed.iter().map(String::as_str)),
            None,
        ),
        vault_location::DefaultFolder::Local { path, why } => {
            (path, default_vault::Listed::default(), Some(why))
        }
    };
    let choice = default_vault::choose(&parent, |p| listed.spot(p, coordinator()))?;
    let vault = match default_vault::make_or_open(&choice, coordinator()) {
        Ok(vault) => vault,
        Err(_) if choice.spot == default_vault::Spot::Vault => wait_for_vault(app, &choice.path)?,
        Err(e) => return Err(e.into()),
    };
    vault_location::remember(app, vault.root())?;
    // ADR-0048 rule 3: the manual goes into a new vault at once; an existing
    // one gets the notes it lacks once its index knows which those are.
    let made = choice.spot != default_vault::Spot::Vault;
    let manual = if made {
        manual::add_to_new(&vault);
        vault.manual_book()
    } else {
        manual::add_after_sync(app, state, &vault);
        None
    };
    Ok(FirstStart::Opened {
        vault: remember(app, state, vault)?,
        made,
        local,
        manual,
    })
}

/// Opens the vault at `path` once iCloud has downloaded its `vault.yaml`, or
/// listed the folder on this device at all; gives up after a minute.
fn wait_for_vault(app: &tauri::AppHandle, path: &Path) -> CmdResult<Vault> {
    const WAIT: std::time::Duration = std::time::Duration::from_mins(1);
    const ASK_AGAIN: std::time::Duration = std::time::Duration::from_secs(5);
    let start = std::time::Instant::now();
    let mut asked: Option<std::time::Instant> = None;
    loop {
        match Vault::open_with(path, coordinator()) {
            Ok(vault) => return Ok(vault),
            Err(
                e @ (VaultError::NotDownloaded(_)
                | VaultError::NotAVault(_)
                | VaultError::NotADirectory(_)),
            ) => {
                if start.elapsed() >= WAIT {
                    return Err(e.into());
                }
                if asked.is_none_or(|at| at.elapsed() >= ASK_AGAIN) {
                    request_download(app, &path.join(VAULT_FILE));
                    asked = Some(std::time::Instant::now());
                }
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
            Err(e) => return Err(e.into()),
        }
    }
}

/// Makes the folder last reported as [`Opened::Setup`] a vault, moving its
/// contents into `notes/`, and opens it. Call only after the user agreed.
#[tauri::command]
async fn create_vault(app: tauri::AppHandle, state: State<'_, AppState>) -> CmdResult<VaultInfo> {
    let Some(path) = state.pending.lock().map_err(CommandError::other)?.take() else {
        return Err(CommandError::other(
            "No folder is waiting to become a vault",
        ));
    };
    match Vault::create_with(&path, coordinator()) {
        Ok(vault) => remember(&app, &state, vault),
        Err(e) => {
            if let VaultError::NotDownloaded(name) = &e {
                request_download(&app, &path.join(name));
            }
            // The user may fix the cause and try again.
            *state.pending.lock().map_err(CommandError::other)? = Some(path);
            Err(e.into())
        }
    }
}

#[tauri::command]
async fn list_notes(
    state: State<'_, AppState>,
    sort: Option<SortOrder>,
) -> CmdResult<Vec<NoteEntry>> {
    with_vault(&state, |v| {
        let sort = sort.unwrap_or_default();
        Ok(measuring::timed(
            "allNotes",
            || v.list_notes_by(sort),
            |n| measuring::notes(n.len()),
        )?)
    })
}

/// Notes outside `notes/`, e.g. written by an older build on another device.
#[tauri::command]
async fn stray_notes(state: State<'_, AppState>) -> CmdResult<StrayNotes> {
    with_vault(&state, |v| Ok(v.stray_notes()?))
}

/// Moves the notes outside `notes/` into it; call only after the user agreed.
/// Asks iCloud for the ones it skipped because they are not downloaded.
#[tauri::command]
async fn move_stray_notes(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> CmdResult<MovedNotes> {
    with_vault(&state, |v| {
        let not_downloaded = v.stray_notes()?.not_downloaded;
        for name in &not_downloaded {
            request_download(&app, &v.root().join(name));
        }
        let moved = v.move_stray_notes()?;
        state.index.sync_in_background(&app, v); // whole folders may have moved in
        Ok(moved)
    })
}

/// A header of an IPC request, percent-encoded by the UI (headers are ASCII).
fn header(request: &tauri::ipc::Request<'_>, name: &str) -> CmdResult<String> {
    request
        .headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .and_then(schnipsle_core::attachments::percent_decode)
        .ok_or_else(|| CommandError::other(format!("missing header {name}")))
}

/// Stores a file as an attachment (format.md §6) for a note and returns the
/// Markdown linking to it. The body is the file's bytes; the headers
/// `x-note` (note path) and `x-name` (original file name) are percent-encoded.
#[tauri::command]
async fn add_attachment(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> CmdResult<AddedAttachment> {
    let note = header(&request, "x-note")?;
    let name = header(&request, "x-name")?;
    let json_bytes;
    let bytes = match request.body() {
        tauri::ipc::InvokeBody::Raw(bytes) => bytes.as_slice(),
        // Android sends JSON only: an array of numbers.
        tauri::ipc::InvokeBody::Json(value) => {
            json_bytes =
                serde_json::from_value::<Vec<u8>>(value.clone()).map_err(CommandError::other)?;
            json_bytes.as_slice()
        }
    };
    with_vault(&state, |v| {
        let added = v.add_attachment(&note, &name, bytes)?;
        if schnipsle_core::documents::is_document_link(&added.path) {
            // Its text, in the background (ADR-0063 rule 4).
            state.index.read_texts(&app, v, Some(added.path.clone()));
        }
        Ok(added)
    })
}

/// The bytes of the file a link in a note points to (format.md §5.5), e.g. an
/// image to show in the editor.
#[tauri::command]
async fn read_linked_file(
    state: State<'_, AppState>,
    note_path: String,
    link: String,
) -> CmdResult<tauri::ipc::Response> {
    with_vault(&state, |v| {
        Ok(tauri::ipc::Response::new(
            v.read_linked_file(&note_path, &link)?,
        ))
    })
}

/// Opens what a link in a note points to (format.md §5.5): a web page or mail
/// address, or a file in the vault, with the system's default app. For a link
/// to another note, returns its path instead, for the UI to open.
#[tauri::command]
async fn open_link(
    state: State<'_, AppState>,
    note_path: String,
    link: String,
) -> CmdResult<Option<String>> {
    with_vault(&state, |v| match v.link_target(&note_path, &link)? {
        LinkTarget::Note(path) => Ok(Some(path)),
        LinkTarget::Web(url) => open_with_system(url).map(|()| None),
        LinkTarget::File(path) => open_with_system(v.full_path(&path)).map(|()| None),
    })
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
fn open_with_system(target: impl AsRef<std::ffi::OsStr>) -> CmdResult<()> {
    open::that_detached(target).map_err(CommandError::other)
}

#[cfg(any(target_os = "ios", target_os = "android"))]
fn open_with_system(_target: impl AsRef<std::ffi::OsStr>) -> CmdResult<()> {
    Err(CommandError::other(
        "Links to web pages and files cannot be opened on this device yet.",
    ))
}

/// Stores a version of a note in its history (ADR-0011): `text` if given,
/// else the file on disk; skipped if the history already ends with it.
#[tauri::command]
async fn snapshot_note(
    state: State<'_, AppState>,
    path: String,
    text: Option<String>,
) -> CmdResult<Option<String>> {
    with_vault(&state, |v| Ok(v.snapshot_note(&path, text.as_deref())?))
}

/// The versions in a note's history, newest first (ADR-0011).
#[tauri::command]
async fn list_versions(state: State<'_, AppState>, path: String) -> CmdResult<Vec<Version>> {
    with_vault(&state, |v| Ok(v.versions(&path)?))
}

#[tauri::command]
async fn read_version(state: State<'_, AppState>, path: String, name: String) -> CmdResult<String> {
    with_vault(&state, |v| Ok(v.read_version(&path, &name)?))
}

/// Compares two versions of a note (ADR-0038): the snapshot `before` (the
/// older) with `after`; a missing name stands for the note as it is on disk.
#[tauri::command]
async fn compare_versions(
    state: State<'_, AppState>,
    path: String,
    before: Option<String>,
    after: Option<String>,
) -> CmdResult<Comparison> {
    with_vault(&state, |v| {
        Ok(v.compare_versions(&path, before.as_deref(), after.as_deref())?)
    })
}

/// Makes a version the note's text again; the current text goes into the
/// history first. Returns what is now on disk.
#[tauri::command]
async fn restore_version(
    state: State<'_, AppState>,
    path: String,
    name: String,
    expected_hash: String,
) -> CmdResult<SavedNote> {
    with_vault(&state, |v| {
        let saved = v.restore_version(&path, &name, &expected_hash)?;
        reindex(&state, v, &[indexing::note_key(&path)]);
        Ok(saved)
    })
}

/// Creates a new note from a version, next to the note.
#[tauri::command]
async fn copy_version(
    state: State<'_, AppState>,
    path: String,
    name: String,
) -> CmdResult<NewNote> {
    with_vault(&state, |v| {
        let created = v.copy_version(&path, &name)?;
        reindex(&state, v, &[indexing::note_key(&created.path)]);
        Ok(created)
    })
}

/// Runs a query on the index of the open vault.
fn with_index<T>(
    state: &AppState,
    f: impl FnOnce(&schnipsle_core::Index) -> Result<T, schnipsle_core::IndexError>,
) -> CmdResult<T> {
    with_vault(state, |v| {
        state
            .index
            .read(v, f)
            .ok_or_else(|| CommandError {
                kind: "noIndex",
                message: "The search index is not available".into(),
                current_hash: None,
                value: None,
            })?
            .map_err(CommandError::other)
    })
}

/// The subfolders of the tag folder with `keys`, or the top level for none
/// (ADR-0008).
#[tauri::command]
async fn tag_folders(state: State<'_, AppState>, keys: Vec<String>) -> CmdResult<Vec<TagFolder>> {
    with_index(&state, |i| {
        measuring::timed(
            "tagFolders",
            || i.tag_folders(&keys),
            |f| measuring::Detail {
                folders: Some(f.len()),
                ..measuring::Detail::default()
            },
        )
    })
}

/// Tags listed at most while one is typed.
const SUGGESTED_TAGS: usize = 50;

/// The vault's tags matching `typed` (without `#`), the best match first, for
/// the list shown while a tag is typed in `note`.
#[tauri::command]
async fn suggest_tags(
    state: State<'_, AppState>,
    typed: String,
    note: Option<String>,
) -> CmdResult<Vec<TagSuggestion>> {
    with_index(&state, |i| {
        i.suggest_tags(&typed, note.as_deref(), SUGGESTED_TAGS)
    })
}

/// Full-text search (F-09) in the query language of
/// `docs/manual/notes/schnipsle-manual/query-language.md`; best matches first, with snippets.
/// `utc_offset_minutes` (local time minus UTC) makes `created:2026-10-23`
/// and `today` mean the user's local days. Without `sort` the best matches,
/// best first; with it all of them, in that order.
#[tauri::command]
async fn search_notes(
    state: State<'_, AppState>,
    query: String,
    sort: Option<FolderSort>,
    utc_offset_minutes: i32,
) -> CmdResult<Vec<SearchHit>> {
    with_index(&state, |i| {
        measuring::timed(
            "search",
            || match sort {
                None => i.search(&query, utc_offset_minutes),
                Some(sort) => i.search_sorted(&query, sort, utc_offset_minutes),
            },
            |hits| measuring::search(hits.len(), &query),
        )
    })
}

/// Number of notes without any tag.
#[tauri::command]
async fn untagged_count(state: State<'_, AppState>) -> CmdResult<usize> {
    with_index(&state, schnipsle_core::Index::untagged_count)
}

/// The notes of the tag folder with `keys`; the untagged notes for none.
#[tauri::command]
async fn notes_in_tags(
    state: State<'_, AppState>,
    keys: Vec<String>,
    sort: Option<SortOrder>,
) -> CmdResult<Vec<NoteEntry>> {
    let sort = sort.unwrap_or_default();
    with_index(&state, |i| {
        measuring::timed(
            "notesInTags",
            || i.notes_in(&keys, sort),
            |n| measuring::notes(n.len()),
        )
    })
}

/// Creates a note named after its title (format.md §3).
#[tauri::command]
async fn new_note(state: State<'_, AppState>, text: String) -> CmdResult<NewNote> {
    with_vault(&state, |v| {
        let created = v.create_titled("", &text)?;
        reindex(&state, v, &[indexing::note_key(&created.path)]);
        Ok(created)
    })
}

/// After the user left a note: renames it to match its title if that changed
/// since `title_at_open`. Returns its path, new or unchanged.
#[tauri::command]
async fn rename_after_edit(
    state: State<'_, AppState>,
    path: String,
    title_at_open: String,
) -> CmdResult<String> {
    with_vault(&state, |v| {
        let renamed = v.rename_after_edit(&path, &title_at_open)?;
        if renamed != path {
            reindex(
                &state,
                v,
                &[indexing::note_key(&path), indexing::note_key(&renamed)],
            );
        }
        Ok(renamed)
    })
}

/// Moves a note to the trash, unchanged (format.md §8).
#[tauri::command]
async fn trash_note(state: State<'_, AppState>, path: String) -> CmdResult<TrashedNote> {
    with_vault(&state, |v| {
        let trashed = v.trash_note(&path)?;
        let keys = [indexing::note_key(&path), indexing::trash_key(&trashed.key)];
        reindex(&state, v, &keys);
        Ok(trashed)
    })
}

#[tauri::command]
async fn list_trash(state: State<'_, AppState>) -> CmdResult<Vec<TrashedNote>> {
    with_vault(&state, |v| Ok(v.list_trash()?))
}

/// The text of a note in the trash, to read before restoring it.
#[tauri::command]
async fn read_trashed_note(state: State<'_, AppState>, key: String) -> CmdResult<String> {
    with_vault(&state, |v| Ok(v.read_trashed(&key)?))
}

/// Moves a note out of the trash; returns where it is now.
#[tauri::command]
async fn restore_note(state: State<'_, AppState>, key: String) -> CmdResult<String> {
    with_vault(&state, |v| {
        let restored = v.restore_note(&key)?;
        reindex(
            &state,
            v,
            &[indexing::trash_key(&key), indexing::note_key(&restored)],
        );
        Ok(restored)
    })
}

#[tauri::command]
async fn read_note(state: State<'_, AppState>, path: String) -> CmdResult<NoteContent> {
    with_vault(&state, |v| {
        Ok(measuring::timed(
            "readNote",
            || v.read_note(&path),
            |n| measuring::Detail {
                kilobytes: Some(n.text.len().div_ceil(1024)),
                ..measuring::Detail::default()
            },
        )?)
    })
}

/// Saves a note if it still has the content with `expected_hash`; returns the
/// text now on disk (with the front matter the core maintains) and its hash.
#[tauri::command]
async fn save_note(
    state: State<'_, AppState>,
    path: String,
    text: String,
    expected_hash: String,
) -> CmdResult<SavedNote> {
    with_vault(&state, |v| {
        let saved = v.write_note(&path, &text, &expected_hash)?;
        reindex(&state, v, &[indexing::note_key(&path)]);
        Ok(saved)
    })
}

/// Pins or unpins a note if it still has the content with `expected_hash`;
/// returns the text now on disk and its hash.
#[tauri::command]
async fn set_pinned(
    state: State<'_, AppState>,
    path: String,
    pinned: bool,
    expected_hash: String,
) -> CmdResult<SavedNote> {
    with_vault(&state, |v| {
        let saved = v.set_pinned(&path, pinned, &expected_hash)?;
        reindex(&state, v, &[indexing::note_key(&path)]);
        Ok(saved)
    })
}

#[tauri::command]
async fn create_note(
    state: State<'_, AppState>,
    path: String,
    text: String,
) -> CmdResult<SavedNote> {
    with_vault(&state, |v| {
        let saved = v.create_note(&path, &text)?;
        reindex(&state, v, &[indexing::note_key(&path)]);
        Ok(saved)
    })
}

/// "Keep mine" in the conflict banner (ADR-0042): stores the version on disk,
/// whose hash is `other_hash` (`None`: deleted elsewhere), in the note's
/// history, then writes `text`. Returns what is now on disk.
#[tauri::command]
async fn keep_mine(
    state: State<'_, AppState>,
    path: String,
    text: String,
    other_hash: Option<String>,
) -> CmdResult<SavedNote> {
    with_vault(&state, |v| {
        let saved = v.keep_mine(&path, &text, other_hash.as_deref())?;
        reindex(&state, v, &[indexing::note_key(&path)]);
        Ok(saved)
    })
}

/// "Use other version" in the conflict banner (ADR-0042): stores `text`, the
/// editor's version, in the note's history (or the trash, if the note was
/// deleted elsewhere) and returns the note as it is on disk.
#[tauri::command]
async fn use_other(state: State<'_, AppState>, path: String, text: String) -> CmdResult<OtherUsed> {
    with_vault(&state, |v| {
        let used = v.use_other(&path, &text)?;
        let mut keys = vec![indexing::note_key(&path)];
        if let Some(trashed) = &used.trashed {
            keys.push(indexing::trash_key(&trashed.key));
        }
        reindex(&state, v, &keys);
        Ok(used)
    })
}

/// Settles a sync conflict: `text` becomes the note, every other version goes
/// into its history (ADR-0006, ADR-0011). Returns the note as now on disk.
#[tauri::command]
async fn resolve_conflict(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    path: String,
    text: String,
    expected_hash: String,
) -> CmdResult<NoteContent> {
    with_vault(&state, |v| {
        let note = v.resolve_conflict(&path, &text, &expected_hash)?;
        // Copies with the same id may have been removed anywhere.
        state.index.sync_in_background(&app, v);
        Ok(note)
    })
}

/// Keeps a note and its copy with the same `id` as two notes; the one created
/// later gets a new `id` (format.md §4). Returns the note as now on disk.
#[tauri::command]
async fn keep_both(
    state: State<'_, AppState>,
    path: String,
    copy_path: String,
) -> CmdResult<NoteContent> {
    with_vault(&state, |v| {
        let note = v.keep_both(&path, &copy_path)?;
        reindex(
            &state,
            v,
            &[indexing::note_key(&path), indexing::note_key(&copy_path)],
        );
        Ok(note)
    })
}

/// Asks iCloud to download a note that is not on this device (macOS, iOS);
/// no-op elsewhere.
#[tauri::command]
async fn download_note(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> CmdResult<()> {
    let full = with_vault(&state, |v| Ok(v.note_file(&path)?))?;
    vault_location::download(&app, &full)
}

/// The words in the note `text`, or in the part `selected` of it (from, to, in
/// UTF-16 units), with a reading time.
#[tauri::command]
async fn count_words(text: String, selected: Option<(usize, usize)>) -> WordCount {
    schnipsle_core::count_words(&text, selected.map(|(from, to)| from..to))
}

/// Returns the hashtags found in a Markdown text (format.md §5.3).
#[tauri::command]
fn extract_tags(markdown: &str) -> Vec<Tag> {
    schnipsle_core::extract_tags(markdown)
}

/// The app's own menu bar (desktop). Unlike Tauri's default it has "Close
/// Window" only once, in the File menu, next to "New Note" (⌘N), "Open
/// Vault…" (⌘O), "Import…" and "Export…". A click on those is sent to the UI as a
/// `menu` event carrying the item id. Quit (⌘Q) is the app's own item too: the
/// system's calls `terminate:` at once, which tao does not let the app hold
/// back, so the open note would not be saved first (ADR-0042 rule 3).
/// Everything else is a standard system item.
#[cfg(desktop)]
#[allow(clippy::too_many_lines, reason = "the whole menu bar, in its order")]
fn install_menu(app: &tauri::App) -> tauri::Result<()> {
    use tauri::menu::{AboutMetadata, Menu, MenuItem, PredefinedMenuItem, Submenu};

    let handle = app.handle();
    let info = handle.package_info();
    let about = AboutMetadata {
        name: Some(info.name.clone()),
        version: Some(info.version.to_string()),
        copyright: handle.config().bundle.copyright.clone(),
        ..AboutMetadata::default()
    };
    let separator = || PredefinedMenuItem::separator(app);
    let text = strings::menu();

    let file = Submenu::with_items(
        app,
        text.file,
        true,
        &[
            &MenuItem::with_id(app, "new-note", text.new_note, true, Some("CmdOrCtrl+N"))?,
            &MenuItem::with_id(
                app,
                "new-note-from-clipboard",
                text.new_note_from_clipboard,
                true,
                Some("Ctrl+Cmd+V"),
            )?,
            &MenuItem::with_id(
                app,
                quick_entry::panel::MENU_ID,
                text.quick_entry,
                true,
                None::<&str>,
            )?,
            &MenuItem::with_id(
                app,
                "open-vault",
                text.open_vault,
                true,
                Some("CmdOrCtrl+O"),
            )?,
            &separator()?,
            &MenuItem::with_id(app, "make-book", text.make_book, true, None::<&str>)?,
            &separator()?,
            &MenuItem::with_id(app, "import", text.import, true, None::<&str>)?,
            &MenuItem::with_id(app, "imports", text.imports, true, None::<&str>)?,
            &MenuItem::with_id(app, "export", text.export, true, None::<&str>)?,
            &separator()?,
            &MenuItem::with_id(app, "print", text.print, true, Some("CmdOrCtrl+P"))?,
            &separator()?,
            #[cfg(not(target_os = "macos"))]
            &MenuItem::with_id(app, "settings", text.settings, true, Some("CmdOrCtrl+,"))?,
            #[cfg(not(target_os = "macos"))]
            &separator()?,
            &PredefinedMenuItem::close_window(app, None)?,
            #[cfg(not(target_os = "macos"))]
            &quit_item(app)?,
        ],
    )?;
    // On the Mac, Undo and Redo are the app's own, so that they reach edits
    // the web view does not know of (ADR-0066 rule 1).
    #[cfg(target_os = "macos")]
    let (undo, redo) = (
        MenuItem::with_id(app, "undo", text.undo, true, Some("CmdOrCtrl+Z"))?,
        MenuItem::with_id(app, "redo", text.redo, true, Some("CmdOrCtrl+Shift+Z"))?,
    );
    #[cfg(not(target_os = "macos"))]
    let (undo, redo) = (
        PredefinedMenuItem::undo(app, None)?,
        PredefinedMenuItem::redo(app, None)?,
    );
    let command = |id, label, keys| MenuItem::with_id(app, id, label, true, Some(keys));
    // In the open note (`ui/src/find.ts`).
    let find = Submenu::with_items(
        app,
        text.find,
        true,
        &[
            &command("find", text.find_in_note, "CmdOrCtrl+F")?,
            &command("find-replace", text.find_replace, "Alt+CmdOrCtrl+F")?,
            &command("find-next", text.find_next, "CmdOrCtrl+G")?,
            &command("find-previous", text.find_previous, "Shift+CmdOrCtrl+G")?,
        ],
    )?;
    let edit = Submenu::with_items(
        app,
        text.edit,
        true,
        &[
            &undo,
            &redo,
            &separator()?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
            &separator()?,
            &find,
            &separator()?,
            &MenuItem::with_id(app, "arrange", text.arrange, true, None::<&str>)?,
        ],
    )?;
    // The page says whether the sidebar is shown (`sidebar_shown`).
    let sidebar = MenuItem::with_id(
        app,
        "toggle-sidebar",
        text.hide_sidebar,
        true,
        Some("Ctrl+CmdOrCtrl+S"),
    )?;
    tauri::Manager::manage(app, SidebarItem(sidebar.clone()));
    let view = Submenu::with_items(
        app,
        text.view,
        true,
        &[
            &sidebar,
            &separator()?,
            &command("go-sidebar", text.go_to_sidebar, "Alt+CmdOrCtrl+1")?,
            &command("go-list", text.go_to_list, "Alt+CmdOrCtrl+2")?,
            &command("go-note", text.go_to_note, "Alt+CmdOrCtrl+3")?,
            &separator()?,
            // In the open note (`ui/src/folding.ts`).
            &command("outline", text.outline, "Shift+CmdOrCtrl+O")?,
            &command("fold", text.fold, "Alt+CmdOrCtrl+Left")?,
            &command("unfold", text.unfold, "Alt+CmdOrCtrl+Right")?,
            &command("fold-all", text.fold_all, "Alt+Shift+CmdOrCtrl+Left")?,
            &command("unfold-all", text.unfold_all, "Alt+Shift+CmdOrCtrl+Right")?,
        ],
    )?;
    let window = Submenu::with_items(
        app,
        text.window,
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
            #[cfg(target_os = "macos")]
            &PredefinedMenuItem::fullscreen(app, None)?,
        ],
    )?;

    let manual = MenuItem::with_id(app, "manual", text.manual, true, None::<&str>)?;
    let update_manual =
        MenuItem::with_id(app, "update-manual", text.update_manual, true, None::<&str>)?;
    let licences = MenuItem::with_id(app, "licences", text.licences, true, None::<&str>)?;
    #[cfg(target_os = "macos")]
    let help = Submenu::with_items(
        app,
        text.help,
        true,
        &[&manual, &update_manual, &separator()?, &licences],
    )?;
    #[cfg(target_os = "macos")]
    let menu = Menu::with_items(
        app,
        &[&app_menu(app, about)?, &file, &edit, &view, &window, &help],
    )?;
    #[cfg(not(target_os = "macos"))]
    let menu = {
        let help = Submenu::with_items(
            app,
            text.help,
            true,
            &[
                &manual,
                &update_manual,
                &separator()?,
                &licences,
                &MenuItem::with_id(app, "check-updates", text.check_updates, true, None::<&str>)?,
                &PredefinedMenuItem::about(app, None, Some(about))?,
            ],
        )?;
        Menu::with_items(app, &[&file, &edit, &view, &window, &help])?
    };
    #[cfg(target_os = "macos")]
    {
        window.set_as_windows_menu_for_nsapp()?;
        help.set_as_help_menu_for_nsapp()?;
    }

    app.set_menu(menu)?;
    app.on_menu_event(|app, event| menu_event(app, &event));
    Ok(())
}

/// View › Hide Sidebar, whose text follows the page.
#[cfg(desktop)]
struct SidebarItem(tauri::menu::MenuItem<tauri::Wry>);

/// The page shows or hides the sidebar (ADR-0068 rule 5): the View menu then
/// says what it would do next. Nothing to do on iOS, which has no menu.
#[tauri::command]
async fn sidebar_shown(app: tauri::AppHandle, shown: bool) -> CmdResult<()> {
    #[cfg(desktop)]
    if let Some(item) = tauri::Manager::try_state::<SidebarItem>(&app) {
        let text = strings::menu();
        item.0
            .set_text(if shown {
                text.hide_sidebar
            } else {
                text.show_sidebar
            })
            .map_err(CommandError::other)?;
    }
    #[cfg(not(desktop))]
    let _ = (app, shown);
    Ok(())
}

/// Hands the menu's own items to the page, opens the quick entry panel, and
/// quits after Quit.
#[cfg(desktop)]
fn menu_event(app: &tauri::AppHandle, event: &tauri::menu::MenuEvent) {
    use tauri::Emitter as _;
    let id = event.id().as_ref();
    if matches!(
        id,
        "new-note"
            | "new-note-from-clipboard"
            | "open-vault"
            | "make-book"
            | "arrange"
            | "import"
            | "imports"
            | "export"
            | "print"
            | "settings"
            | "manual"
            | "update-manual"
            | "licences"
            | "check-updates"
            | "find"
            | "find-replace"
            | "find-next"
            | "find-previous"
            | "toggle-sidebar"
            | "go-sidebar"
            | "go-list"
            | "go-note"
            | "outline"
            | "fold"
            | "unfold"
            | "fold-all"
            | "unfold-all"
    ) {
        let _ = app.emit("menu", id);
    } else if matches!(id, "undo" | "redo") {
        edit_step(app, id);
    } else if id == quick_entry::panel::MENU_ID {
        quick_entry::panel::show(app);
    } else if id == "quit" && closing::may_close(app) {
        app.exit(0);
    }
}

/// Edit › Undo or Edit › Redo (`id`): the main window's page takes the step
/// where it can and hands it back with [`native_edit_step`] where it cannot;
/// another window's web view takes it as with the standard items (ADR-0066
/// rule 2).
#[cfg(desktop)]
fn edit_step(app: &tauri::AppHandle, id: &str) {
    use tauri::{Emitter as _, Manager as _};
    let main = app
        .get_webview_window("main")
        .is_some_and(|w| w.is_focused().unwrap_or(false));
    if main {
        let _ = app.emit_to("main", "menu", id);
    } else {
        native_step(id == "redo");
    }
}

/// Sends Undo (or Redo, if `redo`) to the key window's text field, as the
/// standard menu items do. Must run on the main thread.
#[cfg(desktop)]
fn native_step(redo: bool) {
    #[cfg(target_os = "macos")]
    {
        use schnipsle_apple::EditAction;
        let _ = schnipsle_apple::send_edit_action(if redo {
            EditAction::Redo
        } else {
            EditAction::Undo
        });
    }
    #[cfg(not(target_os = "macos"))]
    let _ = redo;
}

/// Undo or Redo that the page hands back because a text field other than the
/// note has the focus (ADR-0066 rule 2).
#[tauri::command]
async fn native_edit_step(app: tauri::AppHandle, redo: bool) {
    #[cfg(desktop)]
    let _ = app.run_on_main_thread(move || native_step(redo));
    #[cfg(not(desktop))]
    let _ = (app, redo);
}

/// Quit (⌘Q), which waits for the page to save the open note
/// ([`closing::may_close`]).
#[cfg(desktop)]
fn quit_item(app: &tauri::App) -> tauri::Result<tauri::menu::MenuItem<tauri::Wry>> {
    let quit = strings::menu().quit;
    #[cfg(target_os = "macos")]
    let label = format!("{quit} {}", app.package_info().name);
    #[cfg(not(target_os = "macos"))]
    let label = quit;
    tauri::menu::MenuItem::with_id(app, "quit", label, true, Some("CmdOrCtrl+Q"))
}

/// The application menu of macOS, with Check for Updates… (ADR-0036) and
/// Settings… (ADR-0039).
#[cfg(target_os = "macos")]
fn app_menu(
    app: &tauri::App,
    about: tauri::menu::AboutMetadata,
) -> tauri::Result<tauri::menu::Submenu<tauri::Wry>> {
    use tauri::menu::{MenuItem, PredefinedMenuItem, Submenu};
    let separator = || PredefinedMenuItem::separator(app);
    Submenu::with_items(
        app,
        app.package_info().name.clone(),
        true,
        &[
            &PredefinedMenuItem::about(app, None, Some(about))?,
            &MenuItem::with_id(
                app,
                "check-updates",
                strings::menu().check_updates,
                true,
                None::<&str>,
            )?,
            &separator()?,
            &MenuItem::with_id(
                app,
                "settings",
                strings::menu().settings,
                true,
                Some("CmdOrCtrl+,"),
            )?,
            &separator()?,
            &PredefinedMenuItem::services(app, None)?,
            &separator()?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &separator()?,
            &quit_item(app)?,
        ],
    )
}

/// The iOS and Android entry point. The macro adds a public `start_app` without
/// docs, which only a private module keeps out of the crate's API.
#[cfg(mobile)]
mod mobile {
    #[tauri::mobile_entry_point]
    fn start() {
        super::run();
    }
}

/// Builds and runs the application.
///
/// # Panics
/// Panics if the Tauri runtime cannot start (e.g. no `WebView` available).
#[allow(clippy::too_many_lines, reason = "most of it is the list of commands")]
pub fn run() {
    measuring::note_start();
    let builder = tauri::Builder::default()
        .manage(AppState::default())
        .manage(closing::Closing::default())
        .manage(quick_entry::WaitingLink::default())
        .plugin(tauri_plugin_vault_access::init());
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(quick_entry::panel::shortcut_plugin())
        .manage(updating::Updates::default())
        .manage(quick_entry::panel::PanelShortcut::default())
        .setup(|app| {
            install_menu(app)?;
            #[cfg(target_os = "macos")]
            closing::hold_back_terminate(app.handle());
            quick_entry::tidy(app.handle());
            quick_entry::panel::setup(app.handle());
            #[cfg(target_os = "macos")]
            capturing::serve(app.handle());
            // A link's panel gives the front back to the app the user was
            // in (ADR-0064 rule 8).
            #[cfg(target_os = "macos")]
            if let Err(e) = schnipsle_apple::watch_front_app() {
                eprintln!("{e}");
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the quick entry panel only hides it; closing the main
            // window quits, once the open note is saved.
            if window.label() == quick_entry::panel::LABEL {
                quick_entry::panel::window_event(window, event);
            } else if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && !closing::may_close(tauri::Manager::app_handle(window))
            {
                api.prevent_close();
            }
        });
    // The quick entry panel is an NSPanel on the Mac (ADR-0064 rule 6).
    #[cfg(target_os = "macos")]
    let builder = builder.plugin(tauri_nspanel::init());
    #[cfg(mobile)]
    let builder = builder.setup(|app| {
        quick_entry::tidy(app.handle());
        Ok(())
    });
    builder
        .invoke_handler(tauri::generate_handler![
            closing::quit_heard,
            closing::quit_app,
            closing::quit_cancelled,
            pick_vault,
            restore_vault,
            create_vault,
            first_start,
            wait_for_icloud,
            open_default_vault,
            manual::open_manual,
            manual::add_manual,
            manual::plan_manual_update,
            manual::update_manual,
            manual::manual_update_due,
            list_notes,
            tag_folders,
            suggest_tags,
            search_notes,
            untagged_count,
            notes_in_tags,
            snapshot_note,
            list_versions,
            read_version,
            compare_versions,
            restore_version,
            copy_version,
            add_attachment,
            read_linked_file,
            documents::pdf_info,
            documents::pdf_page,
            documents::quick_look_linked,
            documents::download_linked_file,
            open_link,
            stray_notes,
            move_stray_notes,
            new_note,
            capturing::capture_clipboard,
            capturing::capture_given_files,
            capturing::discard_given_files,
            capturing::capture_served,
            capturing::discard_served,
            capturing::capture_shared,
            capturing::capture_dropped_file,
            rename_after_edit,
            trash_note,
            list_trash,
            read_trashed_note,
            restore_note,
            read_note,
            save_note,
            set_pinned,
            retagging::plan_tag_rename,
            retagging::rename_tag,
            retagging::plan_tag_removal,
            retagging::remove_tag,
            retagging::undo_tag_change,
            retagging::tag_removal_edits,
            smart_folders::list_smart_folders,
            smart_folders::add_smart_folder,
            smart_folders::update_smart_folder,
            smart_folders::sort_smart_folder,
            smart_folders::remove_smart_folder,
            smart_folders::move_smart_folder,
            smart_folders::smart_folder_notes,
            smart_folders::smart_folder_counts,
            create_note,
            keep_mine,
            use_other,
            resolve_conflict,
            keep_both,
            download_note,
            count_words,
            extract_tags,
            native_edit_step,
            sidebar_shown,
            songs::render_song,
            songs::apply_transposition,
            settings::read_settings,
            settings::history_to_thin,
            settings::write_settings,
            settings::read_device_settings,
            settings::set_update_check,
            settings::set_quick_entry_shortcut,
            settings::find_pandoc_again,
            settings::pick_pandoc,
            exporting::export_choices,
            exporting::exports_are_shared,
            exporting::pick_export,
            exporting::export_notes,
            exporting::export_archive,
            exporting::export_scores,
            exporting::book_of,
            exporting::export_shows_pdfs,
            collecting::make_book,
            collecting::missing_in_book,
            collecting::add_to_book,
            collecting::count_book_entries,
            collecting::book_entries,
            collecting::arrange_book_entries,
            exporting::reveal_export,
            exporting::share_export,
            exporting::print_export,
            importing::pick_import,
            importing::check_import_tags,
            importing::plan_import,
            importing::cancel_import,
            importing::apply_import,
            importing::list_imports,
            importing::plan_undo_import,
            importing::undo_import,
            importing::read_apple_notes_metadata,
            measuring::ui_started,
            measuring::ui_measured,
            measuring::diagnostics,
            quick_entry::quick_entry_state,
            quick_entry::quick_entry_link_waits,
            quick_entry::quick_entry_link_done,
            quick_entry::keep_quick_entry,
            quick_entry::discard_quick_entry,
            quick_entry::stage_quick_entry_file,
            quick_entry::unstage_quick_entry_file,
            quick_entry::read_quick_entry_file,
            #[cfg(desktop)]
            quick_entry::panel::pick_quick_entry_files,
            quick_entry::save_quick_entry,
            #[cfg(desktop)]
            quick_entry::panel::close_quick_entry,
            #[cfg(desktop)]
            updating::updates_if_due,
            #[cfg(desktop)]
            updating::check_for_updates,
            #[cfg(desktop)]
            updating::install_update,
            #[cfg(desktop)]
            updating::restart_after_update
        ])
        .build(tauri::generate_context!())
        .expect("error while building Schnipsle")
        .run(on_run_event);
}

/// Quitting waits until the page has saved the open note (ADR-0042); files
/// given to the app wait for the page to make them into notes (ADR-0064).
#[allow(
    clippy::needless_pass_by_value,
    reason = "the signature `App::run` asks for"
)]
fn on_run_event(app: &tauri::AppHandle, event: tauri::RunEvent) {
    // schnipsle://new links, and on the Mac files dropped on the Dock icon or
    // opened with the app (ADR-0064 rules 3 and 8).
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    if let tauri::RunEvent::Opened { urls } = &event {
        let (links, files): (Vec<_>, Vec<_>) = urls
            .iter()
            .partition(|u| u.scheme() == schnipsle_core::capture::LINK_SCHEME);
        for link in links {
            quick_entry::link(app, link.as_str());
        }
        // The iPhone's app declares no kinds of files, so it gets none.
        #[cfg(target_os = "macos")]
        capturing::given(
            app,
            files.iter().filter_map(|u| u.to_file_path().ok()).collect(),
        );
        #[cfg(target_os = "ios")]
        let _ = files;
    }
    #[cfg(desktop)]
    if let tauri::RunEvent::ExitRequested { api, .. } = event
        && !closing::may_close(app)
    {
        api.prevent_exit();
    }
    #[cfg(mobile)]
    let _ = (app, event);
}
