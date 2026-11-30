// SPDX-License-Identifier: Apache-2.0
//! Updates of the desktop app (ADR-0036) through Tauri's updater, which reads
//! the manifest of the latest GitHub release (ADR-0056) and checks the
//! signature of what it downloads with the public key in `tauri.conf.json`.
//!
//! The page asks [`updates_if_due`] a little after the start; it looks only
//! while the settings switch is on and at most once a day, and says nothing
//! when GitHub cannot be reached. Check for Updates… asks [`check_for_updates`],
//! which looks at once and reports errors. Nothing is downloaded or installed
//! until the user agrees ([`install_update`]), and the app restarts only when
//! the user agrees ([`restart_after_update`]), saving the open note first like
//! Quit (ADR-0042).

use std::sync::{Mutex, PoisonError};

use schnipsle_core::DeviceSettings;
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, State};
use tauri_plugin_updater::{Update, UpdaterExt as _};

use crate::{CmdResult, CommandError, settings};

/// The update found last, kept until it is installed.
#[derive(Default)]
pub struct Updates(Mutex<Option<Update>>);

/// A newer version, for the page.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateView {
    /// The version on offer.
    version: String,
    /// The version running now.
    current: String,
    /// The release notes, as Markdown; empty if there are none.
    notes: String,
}

/// What a check asked for by the user found.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Checked {
    /// A newer version.
    Available(UpdateView),
    /// This version is the newest.
    #[serde(rename_all = "camelCase")]
    UpToDate { current: String },
}

/// Download progress, sent while [`install_update`] runs.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// Bytes downloaded so far.
    received: u64,
    /// The size of the download, if the server said.
    total: Option<u64>,
}

/// Looks for a newer version if the user lets the app look and it has not
/// looked today; `None` also when it did not look or could not.
#[tauri::command]
pub async fn updates_if_due(
    app: AppHandle,
    updates: State<'_, Updates>,
) -> CmdResult<Option<UpdateView>> {
    let file = settings::file(&app)?;
    let due = DeviceSettings::load(&file)
        .is_ok_and(|s| s.update_check_due(schnipsle_core::stamp::now_ms()));
    if !due {
        return Ok(None);
    }
    match look(&app, &updates).await {
        Ok(found) => Ok(found),
        Err(e) => {
            eprintln!("updates: no answer, will look again at the next start: {e}");
            Ok(None)
        }
    }
}

/// Looks for a newer version now (Check for Updates…), whether or not the
/// switch is on.
#[tauri::command]
pub async fn check_for_updates(app: AppHandle, updates: State<'_, Updates>) -> CmdResult<Checked> {
    let current = app.package_info().version.to_string();
    let found = look(&app, &updates).await.map_err(|e| CommandError {
        kind: "updateCheck",
        message: format!("Could not look for updates: {e}"),
        current_hash: None,
        value: Some(e),
    })?;
    Ok(found.map_or(Checked::UpToDate { current }, Checked::Available))
}

/// Downloads the update found last, checks its signature and puts it in
/// place of the running app; the new version runs after a restart.
#[tauri::command]
pub async fn install_update(
    updates: State<'_, Updates>,
    progress: Channel<Progress>,
) -> CmdResult<()> {
    let update = updates
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .ok_or_else(|| CommandError::other("There is no update to install."))?;
    let mut received = 0_u64;
    update
        .download_and_install(
            |chunk, total| {
                received += chunk as u64;
                let _ = progress.send(Progress { received, total });
            },
            || {},
        )
        .await
        .map_err(|e| CommandError {
            kind: "updateInstall",
            message: format!("The update could not be installed: {e}"),
            current_hash: None,
            value: Some(e.to_string()),
        })?;
    *updates.0.lock().unwrap_or_else(PoisonError::into_inner) = None;
    Ok(())
}

/// Restarts into the installed update. It goes through the same request as
/// Quit, so the page saves the open note first.
#[tauri::command]
#[allow(
    clippy::needless_pass_by_value,
    reason = "Tauri passes command arguments by value"
)]
pub fn restart_after_update(app: AppHandle) {
    app.request_restart();
}

/// Asks the release manifest for a newer version, keeps it for
/// [`install_update`] and notes the time of the check.
async fn look(app: &AppHandle, updates: &Updates) -> Result<Option<UpdateView>, String> {
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())?;
    note_checked(app);
    let view = update.as_ref().map(|u| UpdateView {
        version: u.version.clone(),
        current: u.current_version.clone(),
        notes: u.body.clone().unwrap_or_default(),
    });
    *updates.0.lock().unwrap_or_else(PoisonError::into_inner) = update;
    Ok(view)
}

/// Notes that the app looked for updates now. A failure only means it looks
/// again at the next start.
fn note_checked(app: &AppHandle) {
    let Ok(file) = settings::file(app) else {
        return;
    };
    let mut device = DeviceSettings::load(&file).unwrap_or_default();
    device.set_updates_checked(schnipsle_core::stamp::now_ms());
    if let Err(e) = device.save(&file) {
        eprintln!("updates: the time of the check was not saved: {e}");
    }
}
