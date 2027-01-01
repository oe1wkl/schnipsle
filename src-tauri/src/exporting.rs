// SPDX-License-Identifier: Apache-2.0
//! Exporting notes (ADR-0010, ADR-0021) for File › Export…: where to, the
//! export, and showing the result. A PDF is printed on the main thread, which
//! the export waits for (ADR-0022), so this runs only from an `async` command.
//!
//! On iOS there is no save dialog: an export goes into a folder of the app's
//! own and is then handed to the share sheet, from which it can be saved to
//! Files, sent or printed. On macOS Share… does the same, with the share menu.
//! Several notes can also go into a zip archive, one file per note. Print makes
//! the PDF as a shared export does and hands it to the print panel (ADR-0059).
//! A Schnipsle archive (ADR-0061) is the vault's own files in a zip: files only
//! in iCloud are downloaded first, then the zip is written as the files are read.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use schnipsle_core::book::Book;
use schnipsle_core::vault::{Vault, not_downloaded};
use schnipsle_export::{
    ArchiveInput, ArchivePlan, ArchiveReport, Format, HtmlExporter, Input, Layout, OdtExporter,
    Options, PandocExporter, Report, ScoreBlock, export_to, pdfs_to_download, plan_archive,
    write_archive,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter as _, State};

use crate::{AppState, CmdResult, CommandError, with_vault};

/// How long an export waits for iCloud while no file arrives (ADR-0061 rule 5,
/// ADR-0071 rule 9).
const DOWNLOAD_STALLS_AFTER: Duration = Duration::from_mins(1);

/// How often an export looks whether its files arrived from iCloud.
const DOWNLOAD_CHECK_EVERY: Duration = Duration::from_secs(1);

/// The most files only in iCloud an error names.
const NOT_DOWNLOADED_NAMED: usize = 10;

/// How often an archive reports its progress while it writes.
const PROGRESS_EVERY: Duration = Duration::from_millis(200);

/// What an archive is doing, sent as `archive-progress` events.
#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum ArchiveProgress {
    /// Waiting for `left` files from iCloud.
    Downloading { left: usize },
    /// Written `done` of `total` bytes.
    Writing { done: u64, total: u64 },
}

/// How many PDFs an export still waits for from iCloud, sent as
/// `export-downloading` events; 0 once it goes on.
#[derive(Clone, Serialize)]
struct Downloading {
    left: usize,
}

/// What the dialog can offer on this computer.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportChoices {
    formats: Vec<Format>,
    /// The version of the Pandoc in use, on desktop (ADR-0010).
    pandoc: Option<String>,
    /// Why the Pandoc chosen in the settings does not run (ADR-0039).
    pandoc_problem: Option<String>,
    /// An export can be shared afterwards ([`share_export`]): on macOS and iOS.
    share: bool,
}

/// Whether an export is shared afterwards ([`share_export`]) rather than
/// written to a place picked first, and so started by buttons of its own
/// rather than from the File menu: on iOS.
#[tauri::command]
pub async fn exports_are_shared() -> bool {
    cfg!(mobile)
}

/// The formats this computer can write. Looks for Pandoc each time, so one
/// installed meanwhile counts.
#[tauri::command]
pub async fn export_choices(app: AppHandle) -> ExportChoices {
    let mut formats = vec![Format::Html];
    if cfg!(any(target_os = "macos", target_os = "ios")) {
        formats.push(Format::Pdf);
    }
    formats.push(Format::Odt);
    let (pandoc, pandoc_problem) = match crate::settings::pandoc(&app) {
        Ok(pandoc) => (pandoc.map(|pandoc| pandoc.version().to_owned()), None),
        Err(problem) => (None, Some(problem)),
    };
    if pandoc.is_some() {
        formats.extend([Format::Docx, Format::Epub]);
    }
    ExportChoices {
        formats,
        pandoc,
        pandoc_problem,
        share: cfg!(any(target_os = "macos", target_os = "ios")),
    }
}

/// Asks where the export goes: a file for one document, which the save dialog
/// asks about replacing, a zip archive, otherwise a folder. `None` if the user
/// cancelled. To be shared ([`share_export`] afterwards), as with `share` on
/// macOS and always on iOS, nothing is asked: the place is in a folder of the
/// app's own. `format` names one document; a Schnipsle archive has none.
#[tauri::command]
pub async fn pick_export(
    app: AppHandle,
    format: Option<Format>,
    layout: Layout,
    title: Option<String>,
    share: Option<bool>,
) -> CmdResult<Option<String>> {
    let format = format.unwrap_or(Format::Html);
    if share == Some(true) || cfg!(mobile) {
        let to =
            schnipsle_export::share_target(&share_base(&app)?, title.as_deref(), format, layout)
                .map_err(crate::CommandError::other)?;
        return Ok(Some(to.display().to_string()));
    }
    #[cfg(desktop)]
    {
        use tauri_plugin_dialog::DialogExt as _;
        let dialog = app.dialog().file();
        let picked = if layout == Layout::SingleFile {
            let (filter, extension) = (filter_name(format), format.extension());
            dialog
                .add_filter(filter, &[extension])
                .set_file_name(schnipsle_export::suggested_file_name(
                    title.as_deref(),
                    format,
                ))
                .blocking_save_file()
        } else if layout == Layout::Zip {
            dialog
                .add_filter("Zip archive", &["zip"])
                .set_file_name(schnipsle_export::suggested_archive_name(title.as_deref()))
                .blocking_save_file()
        } else {
            dialog
                .set_can_create_directories(true)
                .blocking_pick_folder()
        };
        let Some(picked) = picked else {
            return Ok(None);
        };
        let path = picked.into_path().map_err(crate::CommandError::other)?;
        Ok(Some(path.display().to_string()))
    }
    #[cfg(mobile)]
    unreachable!("exports are always shared on mobile")
}

/// The folder exports to be shared go to, emptied each time: in the app's own
/// temporary folder on iOS; on the desktop, where the temporary folder is
/// every app's, in the app's own caches.
fn share_base(app: &AppHandle) -> CmdResult<PathBuf> {
    if cfg!(mobile) {
        Ok(std::env::temp_dir().join("exports"))
    } else {
        use tauri::Manager as _;
        let caches = app
            .path()
            .app_cache_dir()
            .map_err(crate::CommandError::other)?;
        Ok(caches.join("exports"))
    }
}

/// Shows the share sheet for an export on iOS, and waits until it closes:
/// whether something was done with it. On macOS shows the share menu next to
/// `anchor` (left, top, width, height in the page), and returns at once.
#[tauri::command]
pub async fn share_export(
    app: AppHandle,
    path: String,
    anchor: Option<[f64; 4]>,
) -> CmdResult<bool> {
    #[cfg(target_os = "ios")]
    {
        use tauri_plugin_vault_access::VaultAccessExt as _;
        let _ = anchor;
        app.vault_access()
            .share(&path)
            .map_err(crate::CommandError::other)
    }
    #[cfg(target_os = "macos")]
    {
        let (sender, receiver) = std::sync::mpsc::channel();
        let anchor = anchor.unwrap_or([0.0, 0.0, 1.0, 1.0]);
        app.run_on_main_thread(move || {
            let _ = sender.send(schnipsle_apple::share_files(Path::new(&path), anchor));
        })
        .map_err(crate::CommandError::other)?;
        receiver
            .recv()
            .map_err(crate::CommandError::other)?
            .map_err(crate::CommandError::other)?;
        Ok(true)
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    {
        let _ = (app, path, anchor);
        Err(crate::CommandError::other(
            "Sharing an export is not available on this platform",
        ))
    }
}

/// Prints an exported PDF (ADR-0059): the print panel as a sheet on the
/// window on macOS, `AirPrint`'s panel on iOS. Waits until the panel closes:
/// whether it printed (`false` if the user cancelled).
#[tauri::command]
pub async fn print_export(app: AppHandle, path: String, title: String) -> CmdResult<bool> {
    #[cfg(target_os = "ios")]
    {
        use tauri_plugin_vault_access::VaultAccessExt as _;
        app.vault_access()
            .print(&path, &title)
            .map_err(crate::CommandError::other)
    }
    #[cfg(target_os = "macos")]
    {
        let (sender, receiver) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            schnipsle_apple::print_document(Path::new(&path), &title, move |result| {
                let _ = sender.send(result);
            });
        })
        .map_err(crate::CommandError::other)?;
        // No time limit: the panel waits for the user.
        receiver
            .recv()
            .map_err(crate::CommandError::other)?
            .map_err(crate::CommandError::other)
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    {
        let _ = (app, path, title);
        Err(crate::CommandError::other(
            "Printing is not available on this platform yet",
        ))
    }
}

#[cfg(desktop)]
const fn filter_name(format: Format) -> &'static str {
    match format {
        Format::Html => "HTML page",
        Format::Pdf => "PDF document",
        Format::Odt => "OpenDocument text",
        Format::Docx => "Word document",
        Format::Epub => "EPUB e-book",
    }
}

/// Shows an exported file in Finder, or opens the folder of an export.
#[tauri::command]
pub async fn reveal_export(path: String) -> CmdResult<()> {
    let path = Path::new(&path);
    if path.is_dir() {
        return crate::open_with_system(path);
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("/usr/bin/open")
            .arg("-R")
            .arg(path)
            .status()
            .map_err(crate::CommandError::other)?;
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        crate::open_with_system(path.parent().unwrap_or(path))
    }
}

/// The book of the note at `path`, for the dialog to offer exporting it as a
/// book (ADR-0049 rule 1): the notes it links to, in order, and the links it
/// leaves out.
#[tauri::command]
pub async fn book_of(state: State<'_, AppState>, path: String) -> CmdResult<Book> {
    with_vault(&state, |vault| Ok(vault.book(&path)?))
}

/// The `abc` blocks of the notes of `input`, for the dialog to engrave before
/// it calls [`export_notes`] (ADR-0033).
#[tauri::command]
pub async fn export_scores(state: State<'_, AppState>, input: Input) -> CmdResult<Vec<ScoreBlock>> {
    with_vault(&state, |vault| {
        Ok(schnipsle_export::score_blocks(vault, &input))
    })
}

/// Whether the notes of `input` show a PDF, so the dialog offers to add its
/// pages (ADR-0071 rule 3).
#[tauri::command]
pub async fn export_shows_pdfs(state: State<'_, AppState>, input: Input) -> CmdResult<bool> {
    let vault = with_vault(&state, |vault| Ok(vault.clone()))?;
    // Reads every note until one does: not on the runtime's own threads.
    tauri::async_runtime::spawn_blocking(move || schnipsle_export::shows_pdfs(&vault, &input))
        .await
        .map_err(CommandError::other)
}

/// Asks iCloud for the PDFs the notes of `input` show that are not on this
/// device, and waits for them, sending `export-downloading` events. Goes on
/// without those that do not arrive, which the report names (ADR-0071 rule 9).
fn download_shown_pdfs(app: &AppHandle, vault: &Vault, input: &Input) {
    let mut missing = pdfs_to_download(vault, input);
    if missing.is_empty() {
        return;
    }
    for file in &missing {
        crate::request_download(app, file);
    }
    let mut since = Instant::now();
    while !missing.is_empty() && since.elapsed() < DOWNLOAD_STALLS_AFTER {
        let left = missing.len();
        let _ = app.emit("export-downloading", Downloading { left });
        std::thread::sleep(DOWNLOAD_CHECK_EVERY);
        missing.retain(|file| not_downloaded(file));
        if missing.len() < left {
            since = Instant::now(); // one arrived
        }
    }
    let _ = app.emit("export-downloading", Downloading { left: 0 });
}

/// Exports `input` to `to`, a file or a folder as `options` say. PDFs the notes
/// show are downloaded from iCloud first.
#[tauri::command]
pub async fn export_notes(
    app: AppHandle,
    state: State<'_, AppState>,
    format: Format,
    input: Input,
    options: Options,
    to: String,
) -> CmdResult<Report> {
    let to = Path::new(&to);
    let vault = with_vault(&state, |vault| {
        schnipsle_export::check_target(vault, to).map_err(|e| crate::CommandError {
            kind: "insideVault",
            ..crate::CommandError::other(e)
        })?;
        Ok(vault.clone())
    })?;
    let (handle, notes) = (app.clone(), input.clone());
    tauri::async_runtime::spawn_blocking(move || download_shown_pdfs(&handle, &vault, &notes))
        .await
        .map_err(CommandError::other)?;
    with_vault(&state, |vault| {
        let start = std::time::Instant::now();
        let report = match format {
            Format::Html => export_to(&HtmlExporter, vault, &input, &options, to)?,
            Format::Odt => export_to(&OdtExporter, vault, &input, &options, to)?,
            Format::Pdf => export_pdf(&app, vault, &input, options, to)?,
            Format::Docx | Format::Epub => {
                let pandoc = crate::settings::pandoc(&app)
                    .map_err(crate::CommandError::other)?
                    .ok_or_else(|| crate::CommandError::other("Pandoc is not there any more"))?;
                let exporter = PandocExporter::new(format, pandoc);
                export_to(&exporter, vault, &input, &options, to)?
            }
        };
        crate::measuring::record(
            "export",
            start.elapsed(),
            crate::measuring::Detail {
                format: Some(format.extension().to_owned()),
                ..crate::measuring::notes(input.notes.len())
            },
        );
        Ok(report)
    })
}

/// Writes a Schnipsle archive of `input` to the zip file `to` (ADR-0061),
/// sending `archive-progress` events: while files only in iCloud are
/// downloaded, then while the zip is written.
#[tauri::command]
pub async fn export_archive(
    app: AppHandle,
    state: State<'_, AppState>,
    input: ArchiveInput,
    to: String,
) -> CmdResult<ArchiveReport> {
    let vault = with_vault(&state, |vault| Ok(vault.clone()))?;
    let to = PathBuf::from(to);
    schnipsle_export::check_target(&vault, &to).map_err(|e| CommandError {
        kind: "insideVault",
        ..CommandError::other(e)
    })?;
    // Reading and waiting for iCloud block: not on the runtime's own threads.
    tauri::async_runtime::spawn_blocking(move || {
        let start = Instant::now();
        let plan = downloaded(&app, &vault, &input)?;
        let info = app.package_info();
        let writer = format!("{} {}", info.name, info.version);
        let mut last: Option<Instant> = None;
        let mut progress = |done: u64, total: u64| {
            if done == total || last.is_none_or(|at| at.elapsed() >= PROGRESS_EVERY) {
                last = Some(Instant::now());
                let _ = app.emit("archive-progress", ArchiveProgress::Writing { done, total });
            }
        };
        let report = write_archive(&vault, &input, &plan, &to, &writer, &mut progress)?;
        crate::measuring::record(
            "export",
            start.elapsed(),
            crate::measuring::Detail {
                format: Some("archive".to_owned()),
                ..crate::measuring::notes(report.notes)
            },
        );
        Ok(report)
    })
    .await
    .map_err(CommandError::other)?
}

/// The plan of an archive once iCloud has downloaded every file it holds
/// (ADR-0061 rule 5). Planned again after each file arrives, as a note just
/// downloaded can link to attachments that are not here either.
///
/// # Errors
/// `archiveNotDownloaded`, naming the files, if none arrived for a while.
fn downloaded(app: &AppHandle, vault: &Vault, input: &ArchiveInput) -> CmdResult<ArchivePlan> {
    let mut requested = BTreeSet::new();
    let mut waiting: BTreeSet<String> = BTreeSet::new();
    let mut since = Instant::now();
    loop {
        let plan = plan_archive(vault, input)?;
        let missing: BTreeSet<String> = plan
            .not_downloaded()
            .into_iter()
            .map(str::to_owned)
            .collect();
        if missing.is_empty() {
            return Ok(plan);
        }
        if waiting.iter().any(|path| !missing.contains(path)) {
            since = Instant::now(); // one arrived
        }
        if since.elapsed() >= DOWNLOAD_STALLS_AFTER {
            return Err(archive_not_downloaded(&missing));
        }
        for path in &missing {
            if requested.insert(path.clone()) {
                crate::request_download(app, &vault.full_path(path));
            }
        }
        let _ = app.emit(
            "archive-progress",
            ArchiveProgress::Downloading {
                left: missing.len(),
            },
        );
        waiting = missing;
        std::thread::sleep(DOWNLOAD_CHECK_EVERY);
    }
}

/// The error for files iCloud did not download: their paths below the vault,
/// one per line in `value`, the first [`NOT_DOWNLOADED_NAMED`] of them.
fn archive_not_downloaded(missing: &BTreeSet<String>) -> CommandError {
    let named: Vec<&str> = missing
        .iter()
        .take(NOT_DOWNLOADED_NAMED)
        .map(String::as_str)
        .collect();
    let more = missing.len() - named.len();
    let more = if more > 0 {
        format!(" and {more} more")
    } else {
        String::new()
    };
    let message = format!(
        "{} not downloaded from iCloud, so the archive was not written: {}{more}",
        if missing.len() == 1 {
            "A file is"
        } else {
            "Files are"
        },
        named.join(", ")
    );
    CommandError {
        kind: "archiveNotDownloaded",
        value: Some(named.join("\n")),
        ..CommandError::other(message)
    }
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
fn export_pdf(
    app: &AppHandle,
    vault: &schnipsle_core::vault::Vault,
    input: &Input,
    options: Options,
    to: &Path,
) -> CmdResult<Report> {
    let exporter = schnipsle_export::PdfExporter::new(printing::MainThreadPrinter(app.clone()));
    Ok(export_to(&exporter, vault, input, &options, to)?)
}

#[cfg(not(any(target_os = "macos", target_os = "ios")))]
fn export_pdf(
    _app: &AppHandle,
    _vault: &schnipsle_core::vault::Vault,
    _input: &Input,
    _options: Options,
    _to: &Path,
) -> CmdResult<Report> {
    Err(crate::CommandError::other(
        "PDF export is not available on this platform yet",
    ))
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
mod printing {
    use std::io;
    use std::sync::mpsc;
    use std::time::Duration;

    use schnipsle_apple::{PdfPage, print_pdf};
    #[cfg(target_os = "ios")]
    use schnipsle_export::{Anchor, Line, Place};
    use schnipsle_export::{PrintJob, Printer};
    use tauri::AppHandle;

    /// How long a print may take before the export gives up; a page of 36 MB takes about 2 s.
    const LIMIT: Duration = Duration::from_mins(5);

    /// Prints on the main thread and waits for it on this one.
    pub struct MainThreadPrinter(pub AppHandle);

    impl Printer for MainThreadPrinter {
        fn print(&self, job: PrintJob) -> io::Result<Vec<u8>> {
            let page = PdfPage {
                html: job.html,
                width: job.width,
                height: job.height,
                margin: job.margin,
                title: job.title,
            };
            let (sender, receiver) = mpsc::channel();
            self.0
                .run_on_main_thread(move || {
                    print_pdf(page, move |result| {
                        let _ = sender.send(result);
                    });
                })
                .map_err(io::Error::other)?;
            receiver
                .recv_timeout(LIMIT)
                .map_err(|_| io::Error::other("Printing the PDF did not finish"))?
        }

        /// The print path of iOS loses the links; they are found by their texts
        /// (ADR-0037). On this thread, as `PDFKit` needs no other.
        #[cfg(target_os = "ios")]
        fn find_anchors(
            &self,
            pdf: &[u8],
            anchors: &[Anchor],
        ) -> Option<io::Result<Vec<Option<Place>>>> {
            let texts: Vec<schnipsle_apple::AnchorText<'_>> = anchors
                .iter()
                .map(|anchor| schnipsle_apple::AnchorText {
                    before: &anchor.before,
                    text: &anchor.text,
                    moves_on: anchor.moves_on(),
                })
                .collect();
            let found = schnipsle_apple::find_anchors(pdf, &texts).map(|found| {
                found
                    .into_iter()
                    .map(|lines| {
                        lines.map(|lines| Place {
                            lines: lines
                                .into_iter()
                                .map(|line| Line {
                                    page: line.page,
                                    rect: line.rect,
                                })
                                .collect(),
                        })
                    })
                    .collect()
            });
            Some(found)
        }
    }
}
