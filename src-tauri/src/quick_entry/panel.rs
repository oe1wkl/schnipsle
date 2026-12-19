// SPDX-License-Identifier: Apache-2.0
//! The quick entry panel's window (ADR-0064 rule 6), on the desktop: a small
//! window over every other app. It opens with a global shortcut picked in
//! Settings, from File › Quick Entry… and from the Dock icon's menu, also
//! while the main window is hidden or minimised.
//!
//! The window is made when the panel first opens and is hidden, not closed,
//! afterwards.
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

#[cfg(target_os = "macos")]
use std::io;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use schnipsle_core::capture::Draft;
use tauri::plugin::TauriPlugin;
use tauri::{
    AppHandle, Emitter as _, Manager as _, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window,
    WindowEvent, Wry,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt as _, Modifiers, Shortcut, ShortcutState};

use super::files_dir;
use crate::{CmdResult, CommandError, settings, strings};

/// The panel window's label.
pub const LABEL: &str = "quick-entry";

/// The id of File › Quick Entry… and of the Dock menu's item.
pub const MENU_ID: &str = "quick-entry";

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
pub struct PanelShortcut {
    registered: Mutex<Option<Shortcut>>,
    problem: Mutex<Option<String>>,
}

impl PanelShortcut {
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

/// Takes up the shortcut picked in Settings and puts Quick Entry… into the
/// Dock icon's menu. Call in `setup`.
pub fn setup(app: &AppHandle) {
    let keys = settings::load(app).ok().and_then(|settings| {
        settings
            .quick_entry_shortcut()
            .map(|(keys, _)| keys.to_owned())
    });
    if let Some(keys) = keys {
        let quick = app.state::<PanelShortcut>();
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
fn take_up(app: &AppHandle, quick: &PanelShortcut, shortcut: Option<Shortcut>) -> CmdResult<()> {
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
    let quick = app.state::<PanelShortcut>();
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

/// Closes the panel, keeping what it holds.
#[tauri::command]
#[allow(
    clippy::needless_pass_by_value,
    reason = "commands take their arguments by value"
)]
pub async fn close_quick_entry(app: AppHandle) {
    hide(&app);
}
