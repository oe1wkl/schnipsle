// SPDX-License-Identifier: Apache-2.0
//! The quick entry panel (ADR-0064 rule 6), on the desktop: a small window
//! over every other app with a title, text, tags and files, which Save
//! (⌘Return) writes as one note through `Vault::capture`. It opens with a
//! global shortcut picked in Settings, from File › Quick Entry… and from the
//! Dock icon's menu, also while the main window is hidden or minimised.
//!
//! The window is made when the panel first opens and is hidden, not closed,
//! afterwards. What the panel holds is kept in `quick-entry.json` in the app's
//! data folder as the user types ([`Draft`]), so closing the panel or quitting
//! the app keeps it; only Save and Discard remove it. Files dropped on the
//! panel are copied into `quick-entry-files/` beside it until then.
//!
//! On the Mac the window is made a non-activating `NSPanel` (tauri-nspanel):
//! it takes the keyboard without bringing the app to the front, so it shows
//! over an app in full screen too, and the app the user was in keeps the
//! front and gets the keyboard back when the panel closes. An ordinary window
//! of an app with a Dock icon cannot show over another app's full screen.
//!
//! The panel takes drops as a web page does, not through Tauri's handler,
//! which would take every drop for itself: text dragged from another app
//! then goes into the field it is dropped on, and files are read by the
//! page and sent here.
//!
//! A `schnipsle://new` link (rule 8), from a bookmarklet, Shortcuts or any
//! other app, opens the panel and fills it in with the link's title, text,
//! address and tags, unless the panel holds an entry not yet saved; only
//! the user's Save writes the note.

use std::io;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use schnipsle_core::capture::{Draft, NewLink};
use serde::Serialize;
use tauri::plugin::TauriPlugin;
use tauri::{
    AppHandle, Emitter as _, Manager as _, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    Window, WindowEvent, Wry,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt as _, Modifiers, Shortcut, ShortcutState};

use crate::capturing::{CapturedNote, record};
use crate::{
    AppState, CmdResult, CommandError, folder_name, header, settings, strings, with_vault,
};

/// The panel window's label.
pub const LABEL: &str = "quick-entry";

/// The id of File › Quick Entry… and of the Dock menu's item.
pub const MENU_ID: &str = "quick-entry";

/// The panel's draft, in the app's data folder.
const DRAFT_FILE: &str = "quick-entry.json";

/// The copies of the draft's files, in the app's data folder.
const FILES_DIR: &str = "quick-entry-files";

#[cfg(target_os = "macos")]
tauri_nspanel::tauri_panel! {
    panel!(QuickEntryPanel {
        config: {
            can_become_key_window: true,
            can_become_main_window: false,
            is_floating_panel: true
        }
    })
}

/// The shortcut that opens the panel now, and why the one picked does not,
/// if it does not.
#[derive(Default)]
pub struct QuickEntry {
    registered: Mutex<Option<Shortcut>>,
    problem: Mutex<Option<String>>,
    /// What the last link brought, until the panel takes it.
    link: Mutex<Option<NewLink>>,
}

impl QuickEntry {
    /// Why the shortcut picked in Settings does not open the panel, if it
    /// does not.
    pub fn problem(&self) -> Option<String> {
        self.problem
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// The global shortcut plugin, which opens the panel when the shortcut is
/// pressed.
pub fn shortcut_plugin() -> TauriPlugin<Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                show(app);
            }
        })
        .build()
}

/// Takes up the shortcut picked in Settings, puts Quick Entry… into the Dock
/// icon's menu, and removes copies of files that no draft holds any more.
/// Call in `setup`.
pub fn setup(app: &AppHandle) {
    if let Ok(dir) = files_dir(app) {
        let draft = load_draft(app).ok().flatten().unwrap_or_default();
        if let Err(e) = draft.tidy(&dir) {
            eprintln!("old files of the quick entry panel not removed: {e}");
        }
    }
    let keys = settings::load(app).ok().and_then(|settings| {
        settings
            .quick_entry_shortcut()
            .map(|(keys, _)| keys.to_owned())
    });
    if let Some(keys) = keys {
        let quick = app.state::<QuickEntry>();
        let problem = parse(&keys)
            .and_then(|shortcut| take_up(app, &quick, Some(shortcut)))
            .err()
            .map(|e| e.message);
        if let Some(problem) = &problem {
            eprintln!("the quick entry shortcut {keys} does not work: {problem}");
        }
        *quick.problem.lock().unwrap_or_else(PoisonError::into_inner) = problem;
    }
    #[cfg(target_os = "macos")]
    {
        let handle = app.clone();
        let added =
            schnipsle_apple::set_dock_menu(&[(MENU_ID, strings::menu().quick_entry)], move |id| {
                if id == MENU_ID {
                    show(&handle);
                }
            });
        if let Err(e) = added {
            eprintln!("Quick Entry… is not in the Dock menu: {e}");
        }
    }
}

/// The shortcut `keys` stand for, as the shortcut library reads them
/// (`Control+Alt+KeyN`), if they make one that may open the panel: with ⌃
/// or ⌥, so that it does not take a shortcut that every app's menu uses
/// (⌘ and ⇧ alone).
fn parse(keys: &str) -> CmdResult<Shortcut> {
    let shortcut: Shortcut = keys.parse().map_err(|e| CommandError {
        kind: "notAShortcut",
        value: Some(keys.to_owned()),
        ..CommandError::other(format!("{keys} is not a shortcut: {e}"))
    })?;
    if !shortcut
        .mods
        .intersects(Modifiers::CONTROL | Modifiers::ALT)
    {
        return Err(CommandError {
            kind: "shortcutNeedsModifier",
            value: Some(keys.to_owned()),
            ..CommandError::other(format!("{keys} needs Control or Option"))
        });
    }
    Ok(shortcut)
}

/// Makes `shortcut` the one that opens the panel, or none. If it cannot be
/// registered (another app has it), the one before stays.
fn take_up(app: &AppHandle, quick: &QuickEntry, shortcut: Option<Shortcut>) -> CmdResult<()> {
    let mut registered = quick
        .registered
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if *registered == shortcut {
        return Ok(());
    }
    let shortcuts = app.global_shortcut();
    if let Some(old) = *registered {
        shortcuts.unregister(old).map_err(CommandError::other)?;
        *registered = None;
    }
    if let Some(new) = shortcut {
        if let Err(e) = shortcuts.register(new) {
            *registered = None;
            return Err(CommandError {
                kind: "shortcutTaken",
                ..CommandError::other(format!("the shortcut cannot be used: {e}"))
            });
        }
        *registered = Some(new);
    }
    Ok(())
}

/// Makes `keys` (as the shortcut library reads them) the shortcut that
/// opens the panel, or none. Refused, and the shortcut before stays, if they
/// are no shortcut, lack ⌃ and ⌥, or cannot be registered.
pub fn set_shortcut(app: &AppHandle, keys: Option<&str>) -> CmdResult<()> {
    let quick = app.state::<QuickEntry>();
    let shortcut = keys.map(parse).transpose()?;
    let before = *quick
        .registered
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Err(e) = take_up(app, &quick, shortcut) {
        // The one before goes on working.
        let _ = take_up(app, &quick, before);
        return Err(e);
    }
    *quick.problem.lock().unwrap_or_else(PoisonError::into_inner) = None;
    Ok(())
}

/// A `schnipsle://new` link (ADR-0064 rule 8): opens the panel, which fills
/// itself in with what the link brought when it next asks for its state.
/// Any other link of the app's scheme is ignored. Only the Mac takes links
/// so far (`CFBundleURLTypes` in `Info.macos.plist`).
#[cfg(target_os = "macos")]
pub fn link(app: &AppHandle, link: &str) {
    let Some(entry) = NewLink::parse(link) else {
        eprintln!("a schnipsle: link other than schnipsle://new is ignored");
        return;
    };
    *app.state::<QuickEntry>()
        .link
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(entry);
    // macOS brings Schnipsle to the front for the link; the app the user
    // was in gets it back when the panel closes.
    schnipsle_apple::note_link();
    show(app);
}

/// Opens the panel, made the first time, over every other app, and gives it
/// the keyboard. Returns at once; the work is done on the main thread.
pub fn show(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let window = match handle.get_webview_window(LABEL) {
            Some(window) => window,
            None => match build(&handle) {
                Ok(window) => window,
                Err(e) => {
                    eprintln!("the quick entry panel cannot be opened: {e}");
                    return;
                }
            },
        };
        bring_up(&handle, &window);
        let _ = handle.emit_to(LABEL, "quick-entry-shown", ());
    });
}

/// Puts the panel in front of every window and gives it the keyboard. On
/// the Mac the app is not brought to the front: the panel stays on the
/// Space the user is on, also over an app in full screen.
#[cfg(target_os = "macos")]
fn bring_up(app: &AppHandle, _window: &WebviewWindow) {
    use tauri_nspanel::ManagerExt as _;
    match app.get_webview_panel(LABEL) {
        Ok(panel) => {
            panel.order_front_regardless();
            panel.make_key_window();
        }
        Err(e) => eprintln!("the quick entry panel cannot be shown: {e:?}"),
    }
}

#[cfg(not(target_os = "macos"))]
fn bring_up(_app: &AppHandle, window: &WebviewWindow) {
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}

fn build(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("quick-entry.html".into()))
        .title(strings::menu().quick_entry_window)
        .inner_size(480.0, 420.0)
        .min_inner_size(360.0, 320.0)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .minimizable(false)
        .maximizable(false)
        .center()
        .visible(false)
        .disable_drag_drop_handler()
        .build()?;
    #[cfg(target_os = "macos")]
    make_panel(&window)?;
    Ok(window)
}

/// Makes the window a floating panel that does not bring the app to the
/// front, on every Space and over apps in full screen.
#[cfg(target_os = "macos")]
fn make_panel(window: &WebviewWindow) -> tauri::Result<()> {
    use tauri_nspanel::{CollectionBehavior, PanelLevel, StyleMask, WebviewWindowExt as _};
    let panel = window.to_panel::<QuickEntryPanel>()?;
    panel.set_level(PanelLevel::Floating.value());
    panel
        .add_style_mask(StyleMask::empty().nonactivating_panel().into())
        .map_err(|e| tauri::Error::Io(io::Error::other(e.to_string())))?;
    panel.set_collection_behavior(
        CollectionBehavior::new()
            .full_screen_auxiliary()
            .can_join_all_spaces()
            .into(),
    );
    // A panel hides when its app stops being the front one; this one stays.
    panel.set_hides_on_deactivate(false);
    Ok(())
}

/// Hides the panel. The keyboard goes back to the app the user was in.
pub fn hide(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(window) = handle.get_webview_window(LABEL) {
            let _ = window.hide();
        }
        // After a link, the app the user was in.
        #[cfg(target_os = "macos")]
        schnipsle_apple::give_front_back();
    });
}

/// The panel's window events: closing it hides it, keeping what it holds.
pub fn window_event(window: &Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        api.prevent_close();
        hide(window.app_handle());
    }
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
/// not overwritten, and the panel starts empty.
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

/// What the panel shows when it opens.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelState {
    /// What the panel held when it was last closed, if anything.
    draft: Option<Draft>,
    /// The tags field of a new entry: the open vault's inbox tag with its
    /// `#`, or empty.
    new_tags: String,
    /// The open vault's name, where Save writes; `None` if none is open.
    vault: Option<String>,
    /// Why the open vault is read-only, if it is.
    read_only: Option<String>,
    /// What a link brought since the panel last asked, which fills in the
    /// panel if it holds nothing yet; `None` until a vault is open.
    link: Option<NewLink>,
}

/// What the panel shows: the draft kept and the vault Save writes to.
#[tauri::command]
#[allow(
    clippy::needless_pass_by_value,
    reason = "commands take their arguments by value"
)]
pub async fn quick_entry_state(
    app: AppHandle,
    state: State<'_, AppState>,
    quick: State<'_, QuickEntry>,
) -> CmdResult<PanelState> {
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
    // the app waits for the vault, which tells the panel when it opens.
    let link = vault.as_ref().and_then(|_| {
        quick
            .link
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    });
    Ok(PanelState {
        draft,
        new_tags,
        vault,
        read_only,
        link,
    })
}

/// Keeps what the panel holds, so that closing it or quitting the app does
/// not lose it.
#[tauri::command]
#[allow(
    clippy::needless_pass_by_value,
    reason = "commands take their arguments by value"
)]
pub async fn keep_quick_entry(app: AppHandle, draft: Draft) -> CmdResult<()> {
    draft.save(&draft_file(&app)?).map_err(CommandError::other)
}

/// Discard: forgets what the panel held, with its copies of files.
#[tauri::command]
#[allow(
    clippy::needless_pass_by_value,
    reason = "commands take their arguments by value"
)]
pub async fn discard_quick_entry(app: AppHandle) -> CmdResult<()> {
    forget_draft(&app)
}

/// Keeps a copy of a file dropped on the panel and returns its path. The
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

/// Removes the copy of a file taken off the panel's list.
#[tauri::command]
#[allow(
    clippy::needless_pass_by_value,
    reason = "commands take their arguments by value"
)]
pub async fn unstage_quick_entry_file(app: AppHandle, path: PathBuf) -> CmdResult<()> {
    Draft::unstage(&files_dir(&app)?, &path).map_err(CommandError::other)
}

/// The bytes of a copy of a file on the panel, for a picture it shows small.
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

/// Add Files…: copies of the files picked; none if the user cancelled.
#[tauri::command]
#[allow(
    clippy::needless_pass_by_value,
    reason = "commands take their arguments by value"
)]
pub async fn pick_quick_entry_files(app: AppHandle) -> CmdResult<Vec<PathBuf>> {
    use tauri_plugin_dialog::DialogExt as _;
    let mut dialog = app.dialog().file();
    if let Some(window) = app.get_webview_window(LABEL) {
        dialog = dialog.set_parent(&window);
    }
    let picked = dialog.blocking_pick_files().unwrap_or_default();
    let dir = files_dir(&app)?;
    picked
        .into_iter()
        .filter_map(|path| path.into_path().ok())
        .map(|path| Draft::stage_file(&dir, &path).map_err(CommandError::other))
        .collect()
}

/// Save: writes the panel's entry as one note (ADR-0064 rule 1), forgets
/// the draft, closes the panel and tells the main window. If the note
/// cannot be written, the panel keeps everything and shows why (rule 4).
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
    hide(&app);
    Ok(note)
}

/// Closes the panel, keeping what it holds.
#[tauri::command]
#[allow(
    clippy::needless_pass_by_value,
    reason = "commands take their arguments by value"
)]
pub async fn close_quick_entry(app: AppHandle) {
    hide(&app);
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use schnipsle_core::capture::LINK_SCHEME;

    #[test]
    fn info_plist_declares_the_links_scheme() {
        let plist = include_str!("../Info.macos.plist");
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
