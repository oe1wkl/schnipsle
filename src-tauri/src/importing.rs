// SPDX-License-Identifier: Apache-2.0
//! Importing notes (ADR-0012, ADR-0019, format.md §12) as commands, on the
//! desktop only: pick the export, a dry run whose report the UI shows, then
//! the import of exactly that plan with progress events, and the index
//! updated for the notes it wrote. File › Imports… lists the runs, and one
//! can be undone after its own dry run (format.md §12.4). A Schnipsle
//! archive (ADR-0061, format.md §13.3) has its own dry run but is imported,
//! logged and undone the same way. A Yojimbo library (ADR-0067) is read
//! with the Mac's help for its notes' text and its web archives' PDFs.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use schnipsle_core::ImportLogError;
use schnipsle_import::{
    Env, ImportError, ImportRun, Outcome, Plan, Source, SystemEnv, Undo, UndoAction, apple_notes,
    archive, html, markdown, simplenote, yojimbo,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter as _, State};

use crate::{AppState, CmdResult, CommandError, indexing, with_vault};

/// The dry run the user is looking at, with the root of its vault: Import
/// writes exactly this plan, never one made afresh.
#[derive(Default)]
pub struct PendingImport(Mutex<Option<(PathBuf, Plan)>>);

impl From<ImportError> for CommandError {
    fn from(e: ImportError) -> Self {
        let message = e.to_string();
        let kind = match e {
            ImportError::Vault(v) | ImportError::Log(ImportLogError::Vault(v)) => return v.into(),
            ImportError::Log(_) => "importLog",
            ImportError::Source(_) => "importSource",
        };
        Self {
            kind,
            message,
            current_hash: None,
            value: None,
        }
    }
}

/// The app's clock and ids, and the text of PDFs for the text files an
/// import writes beside its attachments (ADR-0067 rule 9).
struct AppEnv;

impl Env for AppEnv {
    fn now_ms(&self) -> u64 {
        SystemEnv.now_ms()
    }

    fn new_id(&self) -> io::Result<String> {
        SystemEnv.new_id()
    }

    fn document_text(&self, file: &Path) -> io::Result<Vec<String>> {
        indexing::read_pdf(file)
    }
}

/// What the Yojimbo import needs of the Mac, done on its main thread: the
/// text of notes (ADR-0067 rule 6) and PDFs of web archives (rule 7).
#[cfg(target_os = "macos")]
struct MacHelpers(AppHandle);

#[cfg(target_os = "macos")]
impl MacHelpers {
    /// Runs `work` on the main thread and waits for the result it passes on.
    fn on_main<T: Send + 'static>(
        &self,
        work: impl FnOnce(Box<dyn FnOnce(io::Result<T>)>) + Send + 'static,
    ) -> io::Result<T> {
        let (sender, receiver) = std::sync::mpsc::channel();
        self.0
            .run_on_main_thread(move || {
                work(Box::new(move |result| {
                    let _ = sender.send(result);
                }));
            })
            .map_err(io::Error::other)?;
        receiver
            .recv_timeout(std::time::Duration::from_mins(2))
            .map_err(|_| io::Error::other("it did not finish in two minutes"))?
    }
}

#[cfg(target_os = "macos")]
impl yojimbo::Helpers for MacHelpers {
    fn note_html(&self, archive: &[u8]) -> io::Result<String> {
        let archive = archive.to_vec();
        self.on_main(move |done| done(schnipsle_apple::html_of_archived_text(&archive)))
    }

    fn web_archive_pdf(
        &self,
        archive: &[u8],
        addresses: &[String],
        title: &str,
    ) -> io::Result<Vec<u8>> {
        let (archive, addresses, title) = (archive.to_vec(), addresses.to_vec(), title.to_owned());
        self.on_main(move |done| {
            let (width, height) = schnipsle_apple::default_paper();
            let page = schnipsle_apple::WebArchivePage {
                archive,
                addresses,
                width,
                height,
                // 10 mm, as a browser prints a page.
                margin: 28.0,
                title,
            };
            schnipsle_apple::print_web_archive(page, done);
        })
    }
}

/// Reads the Yojimbo library at `input` with `options`, after checking the
/// prefix for tags made only of digits (ADR-0067 rule 8).
fn read_yojimbo(
    app: &AppHandle,
    input: &Path,
    options: &yojimbo::Options,
) -> CmdResult<schnipsle_import::Batch> {
    let prefix = options.number_prefix.trim().trim_start_matches('#');
    let levels: Vec<String> = prefix
        .split('/')
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect();
    if !prefix.is_empty() && schnipsle_import::folder_tag(&levels).as_deref() != Some(prefix) {
        return Err(CommandError {
            kind: "notATag",
            message: format!("#{prefix} is not a tag"),
            current_hash: None,
            value: Some(prefix.to_owned()),
        });
    }
    let options = yojimbo::Options {
        number_prefix: prefix.to_owned(),
        kinds: options.kinds,
    };
    #[cfg(target_os = "macos")]
    let helpers = MacHelpers(app.clone());
    #[cfg(not(target_os = "macos"))]
    let helpers = {
        let _ = app;
        yojimbo::NoHelpers
    };
    Ok(yojimbo::read(input, &options, &helpers)?)
}

/// The dry run's report and what the dialog shows around it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    plan: Plan,
    /// The folder or file read.
    path: String,
    /// Apple Notes: whether the export has the metadata file; false for
    /// other sources.
    has_metadata: bool,
}

/// Progress of [`apply_import`], sent as `import-progress`.
#[derive(Clone, Serialize)]
struct Progress {
    done: usize,
    total: usize,
}

/// Lets the user pick the export of `source`: the folder of an Apple Notes
/// export, the zip (or `notes.json`) of a Simplenote export, a folder of
/// HTML or Markdown files or, with `file`, one of them; a Schnipsle archive's
/// zip with `file`, else the folder unpacked from it; Yojimbo's folder,
/// which starts at `~/Yojimbo`. `None` if cancelled.
#[tauri::command]
pub async fn pick_import(
    app: AppHandle,
    source: Source,
    file: Option<bool>,
) -> CmdResult<Option<String>> {
    #[cfg(desktop)]
    {
        use tauri_plugin_dialog::DialogExt as _;
        let dialog = app.dialog().file();
        let picked = match source {
            Source::Simplenote => dialog
                .add_filter("Simplenote export", &["zip", "json"])
                .blocking_pick_file(),
            Source::SchnipsleArchive if file == Some(true) => dialog
                .add_filter("Schnipsle archive", &["zip"])
                .blocking_pick_file(),
            Source::Html if file == Some(true) => dialog
                .add_filter("HTML file", &["html", "htm"])
                .blocking_pick_file(),
            Source::Markdown if file == Some(true) => dialog
                .add_filter(
                    "Markdown or ChordPro file",
                    &[
                        "md", "markdown", "mdown", "mkd", "mkdn", "cho", "crd", "chopro",
                        "chordpro",
                    ],
                )
                .blocking_pick_file(),
            Source::Yojimbo => {
                let home = std::env::var_os("HOME").map(PathBuf::from);
                match home.map(|h| h.join("Yojimbo")).filter(|y| y.is_dir()) {
                    Some(yojimbo) => dialog.set_directory(yojimbo),
                    None => dialog,
                }
                .blocking_pick_folder()
            }
            _ => dialog.blocking_pick_folder(),
        };
        let Some(picked) = picked else {
            return Ok(None);
        };
        let path = picked.into_path().map_err(CommandError::other)?;
        Ok(Some(path.display().to_string()))
    }
    #[cfg(mobile)]
    {
        let _ = (app, source, file);
        Err(desktop_only())
    }
}

#[cfg(mobile)]
fn desktop_only() -> CommandError {
    CommandError::other("Import is available in Schnipsle on the Mac")
}

/// The tags typed for an import, without `#` (format.md §12.1 rule 5), or
/// the first word that is not a tag as a `notATag` error.
fn typed_tags(tags: Option<&str>) -> CmdResult<Vec<String>> {
    schnipsle_import::typed_tags(tags.unwrap_or_default()).map_err(|name| CommandError {
        kind: "notATag",
        message: format!("#{name} is not a tag"),
        current_hash: None,
        value: Some(name),
    })
}

/// Checks the tags typed for an import as soon as the field is left, before
/// any export is chosen (ADR-0043 rule 1); returns them without `#`.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes command arguments by value
pub fn check_import_tags(tags: String) -> CmdResult<Vec<String>> {
    typed_tags(Some(&tags))
}

/// The dry run: reads the export at `path` and plans the import into the
/// open vault, with the tags typed in `tags` added to every note
/// (format.md §12.1 rule 5); an archive takes no tags (§13.3 rule 1). A
/// Yojimbo library is read with the dialog's `yojimbo` choices.
/// Writes nothing; the plan waits for [`apply_import`].
#[tauri::command]
pub async fn plan_import(
    app: AppHandle,
    state: State<'_, AppState>,
    source: Source,
    path: String,
    tags: Option<String>,
    yojimbo: Option<yojimbo::Options>,
) -> CmdResult<ImportPreview> {
    let tags = typed_tags(tags.as_deref())?;
    let input = PathBuf::from(&path);
    let batch = match source {
        Source::AppleNotes => Some(apple_notes::read(&input)?),
        Source::Simplenote => Some(simplenote::read(&input)?),
        Source::Html => Some(html::read(&input)?),
        Source::Markdown => Some(markdown::read(&input)?),
        Source::Yojimbo => Some(read_yojimbo(&app, &input, &yojimbo.unwrap_or_default())?),
        Source::SchnipsleArchive => None,
    };
    let has_metadata =
        source == Source::AppleNotes && input.join(apple_notes::METADATA_FILE).is_file();
    with_vault(&state, |v| {
        schnipsle_import::check_input(v, &input)?;
        let plan = match &batch {
            Some(batch) => schnipsle_import::plan_tagged(v, batch, &tags, &SystemEnv)?,
            None => archive::plan(v, &input)?,
        };
        *state.import.0.lock().map_err(CommandError::other)? =
            Some((v.root().to_owned(), plan.clone()));
        Ok(ImportPreview {
            plan,
            path,
            has_metadata,
        })
    })
}

/// Forgets the dry run, e.g. when the dialog is cancelled.
#[tauri::command]
pub async fn cancel_import(state: State<'_, AppState>) -> CmdResult<()> {
    *state.import.0.lock().map_err(CommandError::other)? = None;
    Ok(())
}

/// Writes the plan of the last dry run, sending `import-progress` events,
/// and updates the index for the notes written and those it moved to the
/// trash. Call only after the user
/// chose Import.
#[tauri::command]
pub async fn apply_import(app: AppHandle, state: State<'_, AppState>) -> CmdResult<Outcome> {
    let pending = state.import.0.lock().map_err(CommandError::other)?.take();
    with_vault(&state, |v| {
        let Some((_, plan)) = pending.filter(|(root, _)| root == v.root()) else {
            return Err(CommandError::other(
                "There is no dry run for this vault; choose the export again",
            ));
        };
        let mut progress = |done, total| {
            let _ = app.emit("import-progress", Progress { done, total });
        };
        let outcome = schnipsle_import::apply_with_progress(v, plan, &AppEnv, &mut progress)?;
        let keys: Vec<String> = outcome
            .written
            .iter()
            .map(|w| indexing::note_key(&w.path))
            .chain(outcome.trashed.iter().map(|key| indexing::trash_key(key)))
            .collect();
        state.index.update(v, &keys);
        Ok(outcome)
    })
}

/// The import runs of the open vault, newest first.
#[tauri::command]
pub async fn list_imports(state: State<'_, AppState>) -> CmdResult<Vec<ImportRun>> {
    with_vault(&state, |v| Ok(schnipsle_import::runs(v)?))
}

/// The dry run of undoing the import `id`: what would happen to each note.
#[tauri::command]
pub async fn plan_undo_import(state: State<'_, AppState>, id: String) -> CmdResult<Undo> {
    with_vault(&state, |v| Ok(schnipsle_import::plan_undo(v, &id)?))
}

/// Undoes the import `id` and updates the index for the notes it moved to
/// the trash or restored. Call only after the user chose Undo.
#[tauri::command]
pub async fn undo_import(state: State<'_, AppState>, id: String) -> CmdResult<Undo> {
    with_vault(&state, |v| {
        let undone = schnipsle_import::undo(v, &id, &SystemEnv)?;
        let mut keys = Vec::new();
        for item in &undone.items {
            if let (UndoAction::Trash | UndoAction::Restore, Some(path)) = (item.action, &item.path)
            {
                keys.push(indexing::note_key(path));
            }
            if let (UndoAction::Trash, Some(key)) = (item.action, &item.trash_key) {
                keys.push(indexing::trash_key(key));
            }
        }
        state.index.update(v, &keys);
        Ok(undone)
    })
}

/// Runs `scripts/apple-notes-metadata.js` (built into the app) on the export
/// folder at `path`, which writes `apple-notes-metadata.json` there. Reads
/// Notes only; macOS asks the first time whether Schnipsle may control Notes.
/// Takes about half a minute for a few hundred notes.
#[tauri::command]
pub async fn read_apple_notes_metadata(path: String) -> CmdResult<String> {
    run_metadata_script(Path::new(&path))
}

#[cfg(target_os = "macos")]
fn run_metadata_script(export: &Path) -> CmdResult<String> {
    const SCRIPT: &str = include_str!("../../scripts/apple-notes-metadata.js");
    if !export.is_dir() {
        return Err(CommandError::other(format!(
            "{} is not a folder",
            export.display()
        )));
    }
    let dir = tempfile_dir()?;
    let script = dir.join("apple-notes-metadata.js");
    std::fs::write(&script, SCRIPT).map_err(CommandError::other)?;
    let output = std::process::Command::new("/usr/bin/osascript")
        .arg("-l")
        .arg("JavaScript")
        .arg(&script)
        .arg(export)
        .output()
        .map_err(CommandError::other)?;
    let _ = std::fs::remove_file(&script);
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned());
    }
    let error = String::from_utf8_lossy(&output.stderr);
    // -1743: the user (or an earlier answer) did not allow controlling Notes.
    let message = if error.contains("-1743") {
        "Schnipsle may not control Notes. Allow it in System Settings › Privacy & Security › \
         Automation, then try again."
            .to_owned()
    } else {
        format!("Reading Notes failed: {}", error.trim())
    };
    Err(CommandError {
        kind: "metadataScript",
        message,
        current_hash: None,
        value: None,
    })
}

/// A folder of our own for the script file.
#[cfg(target_os = "macos")]
fn tempfile_dir() -> CmdResult<PathBuf> {
    let dir = std::env::temp_dir().join("cc.kraml.schnipsle");
    std::fs::create_dir_all(&dir).map_err(CommandError::other)?;
    Ok(dir)
}

#[cfg(not(target_os = "macos"))]
fn run_metadata_script(_export: &Path) -> CmdResult<String> {
    Err(CommandError::other(
        "Reading the Notes metadata needs macOS; run the script on a Mac",
    ))
}
