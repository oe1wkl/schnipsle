// SPDX-License-Identifier: Apache-2.0
//! The Schnipsle archive (ADR-0061, format.md §13): a vault in a zip file,
//! holding the chosen notes byte for byte, the attachments they link to and,
//! as chosen, their history and the trash, with a new `vault.yaml` and the
//! manifest `.notesapp/archive.yaml`. Unpacked, it is a vault.
//!
//! [`plan_archive`] decides what goes in and finds files that are only in
//! iCloud, so the app can have them downloaded first (ADR-0050);
//! [`write_archive`] then writes the zip as it reads the files, one at a
//! time, into a temporary file beside the target that is renamed when it is
//! complete. A file that cannot be read stops the export, with its name: an
//! archive never leaves a file out without saying so.

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::io::{self, BufWriter, Write as _};
use std::path::Path;

use comrak::nodes::NodeValue;
use comrak::{Arena, parse_document};
use schnipsle_core::archive::{ARCHIVE_FILE, ARCHIVE_FORMAT, Chosen, Manifest};
use schnipsle_core::attachments::LinkTarget;
use schnipsle_core::front_matter;
use schnipsle_core::history::HISTORY_DIR;
use schnipsle_core::layout::{ATTACHMENTS_DIR, NOTES_DIR, VAULT_FILE, VaultIdentity};
use schnipsle_core::listing::is_dataless;
use schnipsle_core::stamp::{is_ulid, now_ms, rfc3339_utc};
use schnipsle_core::tags::{normalize, parse_options};
use schnipsle_core::trash::TRASH_DIR;
use schnipsle_core::vault::{Result, Vault, VaultError, not_downloaded, title_of};
use serde::{Deserialize, Serialize};
use zip::ZipWriter;

use crate::output::check_target;
use crate::zipped::{dated, method_for, seconds_of};
use crate::{Problem, ProblemKind};

/// The name of the archive's folder when its file has none.
const DEFAULT_FOLDER: &str = "Archive";

/// What goes into an archive (ADR-0061 rules 1 to 4).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveInput {
    /// What the notes are, for the manifest; [`Chosen::Vault`] for the whole
    /// vault, which is every file of it.
    pub chosen: Chosen,
    /// The tag (without `#`), smart folder or search, for the manifest.
    #[serde(default)]
    pub name: Option<String>,
    /// The notes by their path relative to `notes/`; not read for the whole vault.
    #[serde(default)]
    pub notes: Vec<String>,
    /// With the history: the snapshots of the notes and the attachments they
    /// link to; for the whole vault, all of `.notesapp/history/`.
    pub history: bool,
    /// With the trash; for the whole vault only.
    #[serde(default)]
    pub trash: bool,
}

impl ArchiveInput {
    fn whole_vault(&self) -> bool {
        self.chosen == Chosen::Vault
    }
}

/// What an archive will hold, see [`plan_archive`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArchivePlan {
    /// The files to copy, relative to the vault root with `/`, in order.
    files: BTreeSet<String>,
    /// Files the archive should hold that are only in iCloud.
    not_downloaded: BTreeSet<String>,
    /// Their size, for the progress.
    bytes: u64,
    /// The notes among `files`.
    notes: usize,
    problems: Vec<Problem>,
    left_out: BTreeSet<String>,
}

impl ArchivePlan {
    /// Files the archive should hold that are only in iCloud, relative to the
    /// vault root: to be downloaded before [`write_archive`] (ADR-0050). Their
    /// links are not known yet, so plan again once they are there.
    #[must_use]
    pub fn not_downloaded(&self) -> Vec<&str> {
        self.not_downloaded.iter().map(String::as_str).collect()
    }

    /// The files to copy, relative to the vault root, in the order they go
    /// into the archive.
    #[must_use]
    pub fn files(&self) -> Vec<&str> {
        self.files.iter().map(String::as_str).collect()
    }

    /// The number of notes it holds.
    #[must_use]
    pub const fn notes(&self) -> usize {
        self.notes
    }
}

/// What an archive holds, for the report. Serialized with camelCase names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveReport {
    /// The notes in its `notes/`.
    pub notes: usize,
    /// All files in it, `vault.yaml` and the manifest included.
    pub files: usize,
    /// The size of the zip file.
    pub bytes: u64,
    /// Links of its notes to notes and files it does not hold, which stay as
    /// written (ADR-0061 rule 1).
    pub problems: Vec<Problem>,
    /// Files of the vault it cannot hold, relative to the vault root: symbolic
    /// links and other things that are not files.
    pub left_out: Vec<String>,
}

/// Decides what an archive of `input` holds. Reads the chosen notes and, with
/// the history, their snapshots, to find the attachments they link to; for
/// the whole vault it only lists the files.
///
/// # Errors
/// [`VaultError::InvalidPath`] for a chosen path that is not a note; I/O
/// errors, such as for a chosen note that is not there. A file only in iCloud
/// is no error but listed in [`ArchivePlan::not_downloaded`].
pub fn plan_archive(vault: &Vault, input: &ArchiveInput) -> Result<ArchivePlan> {
    let mut plan = ArchivePlan::default();
    if input.whole_vault() {
        plan.walk(vault.root(), "", input)?;
    } else {
        plan.selection(vault, input)?;
    }
    Ok(plan)
}

/// Writes the archive of `plan` to the zip file `to`, replacing what is there
/// (the save dialog has asked). `app` names what wrote it, for the manifest;
/// `progress` gets the bytes copied so far and of all files.
///
/// # Errors
/// [`VaultError::Io`] for a target inside the vault; [`VaultError::NotDownloaded`]
/// if a file is only in iCloud, now or when it is read; I/O errors. Nothing is
/// written then: the zip is renamed to `to` only when it is complete.
pub fn write_archive(
    vault: &Vault,
    input: &ArchiveInput,
    plan: &ArchivePlan,
    to: &Path,
    app: &str,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<ArchiveReport> {
    check_target(vault, to)?;
    if let Some(path) = plan.not_downloaded.first() {
        return Err(VaultError::NotDownloaded(path.clone()));
    }
    let source = vault
        .identity()
        .ok_or_else(|| io::Error::other("The vault's file .notesapp/vault.yaml is damaged"))?;
    let vault_name = source.name.clone().or_else(|| {
        vault
            .root()
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
    });
    let now = now_ms();
    let manifest = Manifest {
        format: ARCHIVE_FORMAT,
        created: rfc3339_utc(now),
        app: Some(app.to_owned()),
        vault_id: source.id.clone(),
        vault_name: vault_name.clone(),
        chosen: Some(input.chosen),
        name: input.name.clone().filter(|_| {
            matches!(
                input.chosen,
                Chosen::Tag | Chosen::SmartFolder | Chosen::Search
            )
        }),
        history: Some(input.history),
        trash: Some(input.whole_vault() && input.trash),
        notes: Some(u64::try_from(plan.notes).unwrap_or(u64::MAX)),
    };
    let identity = VaultIdentity::fresh(vault_name)?;

    let folder = to
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_FOLDER.to_owned());
    let parent = to
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let temp = tempfile::Builder::new()
        .prefix(".")
        .suffix(".zip.part")
        .tempfile_in(parent)?;
    let mut zip = ZipWriter::new(BufWriter::new(temp.as_file().try_clone()?));

    let written = [
        (VAULT_FILE, identity.to_yaml()),
        (ARCHIVE_FILE, manifest.to_yaml()),
    ];
    let seconds = now / 1000;
    for (path, text) in &written {
        let options = dated(seconds)?.compression_method(method_for(path));
        zip.start_file(format!("{folder}/{path}"), options)
            .map_err(io::Error::other)?;
        zip.write_all(text.as_bytes())?;
    }
    let mut done = 0;
    progress(done, plan.bytes);
    for path in &plan.files {
        let meta = fs::symlink_metadata(vault.full_path(path))?;
        let modified = meta.modified().map_or(seconds, seconds_of);
        let options = dated(modified)?
            .compression_method(method_for(path))
            .large_file(meta.len() >= 0xFFFF_FFFF);
        zip.start_file(format!("{folder}/{path}"), options)
            .map_err(io::Error::other)?;
        done += vault.copy_file(path, &mut zip)?;
        progress(done, plan.bytes.max(done));
    }
    let file = zip
        .finish()
        .map_err(io::Error::other)?
        .into_inner()
        .map_err(io::IntoInnerError::into_error)?;
    file.sync_all()?;
    let bytes = file.metadata()?.len();
    drop(file);
    temp.persist(to).map_err(|e| e.error)?;
    Ok(ArchiveReport {
        notes: plan.notes,
        files: plan.files.len() + written.len(),
        bytes,
        problems: plan.problems.clone(),
        left_out: plan.left_out.iter().cloned().collect(),
    })
}

/// A link of a note that may lead to a note or a file, as written.
enum Link {
    /// An inline link or picture, by its destination.
    Destination(String),
    /// `[[Title]]` or `[[Title|label]]`, by its title.
    Title(String),
}

/// The links of `text`, in order. Links in code are none.
fn links_of(text: &str) -> Vec<Link> {
    let arena = Arena::new();
    let root = parse_document(&arena, text, &parse_options());
    root.descendants()
        .filter_map(|node| match &node.data().value {
            NodeValue::Link(link) | NodeValue::Image(link) => {
                Some(Link::Destination(link.url.clone()))
            }
            NodeValue::WikiLink(link) => {
                let title = link.url.trim();
                (!title.is_empty()).then(|| Link::Title(title.to_owned()))
            }
            _ => None,
        })
        .collect()
}

/// Whether `path` (relative to the vault root) is `dir` or below it.
fn under(path: &str, dir: &str) -> bool {
    path.strip_prefix(dir)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// The file name of a note's path without `.md`, its title's fallback.
fn stem_of(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.get(..name.len().saturating_sub(3)).unwrap_or(name)
}

impl ArchivePlan {
    /// Adds the file at `path` (relative to the vault root), or lists it as
    /// not downloaded or as left out.
    fn add(&mut self, vault: &Vault, path: &str) {
        if self.files.contains(path) || self.not_downloaded.contains(path) {
            return;
        }
        let full = vault.full_path(path);
        if not_downloaded(&full) {
            self.not_downloaded.insert(path.to_owned());
            return;
        }
        match fs::symlink_metadata(&full) {
            Ok(meta) if meta.is_file() => {
                self.bytes += meta.len();
                self.files.insert(path.to_owned());
            }
            Ok(_) => {
                self.left_out.insert(path.to_owned());
            }
            Err(_) => {} // a link to nothing, as in the vault
        }
    }

    /// Lists every file of the vault below `dir`, whose path from the root is
    /// `prefix`, except hidden ones and those `input` leaves out.
    fn walk(&mut self, dir: &Path, prefix: &str, input: &ArchiveInput) -> io::Result<()> {
        let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<io::Result<_>>()?;
        entries.sort_by_key(fs::DirEntry::file_name);
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            // iCloud's stand-in for a file not downloaded: `.Name.icloud`.
            if let Some(real) = name
                .strip_prefix('.')
                .and_then(|n| n.strip_suffix(".icloud"))
                .filter(|real| !real.is_empty())
            {
                let path = format!("{prefix}{real}");
                if visible(real, &path) && holds(&path, input) {
                    self.not_downloaded.insert(path);
                }
                continue;
            }
            let path = format!("{prefix}{name}");
            if !visible(&name, &path) || !holds(&path, input) {
                continue;
            }
            let meta = entry.metadata()?; // of a symbolic link itself
            if meta.is_dir() {
                self.walk(&entry.path(), &format!("{path}/"), input)?;
            } else if !meta.is_file() {
                self.left_out.insert(path);
            } else if is_dataless(&meta) {
                self.not_downloaded.insert(path);
            } else {
                let note = Path::new(&name)
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("md"));
                if note && under(&path, NOTES_DIR) {
                    self.notes += 1;
                }
                self.bytes += meta.len();
                self.files.insert(path);
            }
        }
        Ok(())
    }

    /// Plans the chosen notes, the attachments they link to and, with the
    /// history, their snapshots and the attachments those link to.
    fn selection(&mut self, vault: &Vault, input: &ArchiveInput) -> Result<()> {
        let chosen: BTreeSet<&str> = input.notes.iter().map(String::as_str).collect();
        let mut read = Vec::new();
        for &path in &chosen {
            vault.note_file(path)?;
            let file = format!("{NOTES_DIR}/{path}");
            match vault.read_file(&file) {
                Ok(bytes) => {
                    self.bytes += u64::try_from(bytes.len()).unwrap_or(u64::MAX);
                    self.notes += 1;
                    self.files.insert(file);
                    read.push((path, String::from_utf8_lossy(&bytes).into_owned()));
                }
                Err(VaultError::NotDownloaded(_)) => {
                    self.not_downloaded.insert(file);
                }
                Err(e) => return Err(e),
            }
        }
        let titles: HashSet<String> = read
            .iter()
            .map(|(path, text)| normalize(title_of(text, stem_of(path)).trim()))
            .collect();
        let mut ids = BTreeSet::new();
        for (path, text) in &read {
            let title = title_of(text, stem_of(path));
            let mut problem = |kind, target: &str| {
                let problem = Problem {
                    path: (*path).to_owned(),
                    title: title.clone(),
                    kind,
                    target: target.to_owned(),
                };
                if !self.problems.contains(&problem) {
                    self.problems.push(problem);
                }
            };
            let mut files = Vec::new();
            for link in links_of(text) {
                match link {
                    Link::Title(linked) => {
                        if !titles.contains(&normalize(&linked)) {
                            problem(ProblemKind::NoteNotExported, &linked);
                        }
                    }
                    Link::Destination(url) => match vault.link_target(path, &url) {
                        Ok(LinkTarget::Note(note)) if !chosen.contains(note.as_str()) => {
                            problem(ProblemKind::NoteNotExported, &url);
                        }
                        Ok(LinkTarget::File(file)) | Err(VaultError::NotDownloaded(file)) => {
                            if under(&file, ATTACHMENTS_DIR) {
                                files.push(file);
                            } else if under(&file, NOTES_DIR)
                                && file.to_ascii_lowercase().ends_with(".md")
                            {
                                let note = &file[NOTES_DIR.len() + 1..];
                                if !chosen.contains(note) {
                                    problem(ProblemKind::NoteNotExported, &url);
                                }
                            } else if vault.full_path(&file).is_file() {
                                problem(ProblemKind::AttachmentNotIncluded, &url);
                            }
                        }
                        _ => {} // the web, a note of the archive, or nothing
                    },
                }
            }
            for file in files {
                self.attachment(vault, &file);
            }
            if input.history
                && let Some(id) = front_matter::get(text, "id").filter(|id| is_ulid(id))
            {
                ids.insert((id.to_ascii_uppercase(), *path));
            }
        }
        let mut seen = HashSet::new();
        for (id, path) in ids {
            if seen.insert(id.clone()) {
                self.history(vault, &id, path)?;
            }
        }
        Ok(())
    }

    /// Adds the attachment at `path` (relative to the vault root) and its
    /// sidecars: its record and its text (format.md §6, ADR-0063 rule 6).
    fn attachment(&mut self, vault: &Vault, path: &str) {
        self.add(vault, path);
        for sidecar in [format!("{path}.yaml"), format!("{path}.txt")] {
            let full = vault.full_path(&sidecar);
            if full.exists() || not_downloaded(&full) {
                self.add(vault, &sidecar);
            }
        }
    }

    /// Adds the snapshots of the note with `id`, now at `path` (relative to
    /// `notes/`), and the attachments they link to from there.
    fn history(&mut self, vault: &Vault, id: &str, path: &str) -> Result<()> {
        let dir = vault.root().join(HISTORY_DIR).join(id);
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        let mut names = Vec::new();
        for entry in entries {
            let name = entry?.file_name().to_string_lossy().into_owned();
            let real = name
                .strip_prefix('.')
                .and_then(|n| n.strip_suffix(".icloud"))
                .unwrap_or(&name);
            if real.ends_with(".md.zst") && !real.starts_with('.') {
                names.push(real.to_owned());
            }
        }
        names.sort();
        names.dedup();
        for name in names {
            let file = format!("{HISTORY_DIR}/{id}/{name}");
            self.add(vault, &file);
            if !self.files.contains(&file) {
                continue;
            }
            let text = vault.read_snapshot(id, &name)?;
            for link in links_of(&text) {
                let Link::Destination(url) = link else {
                    continue;
                };
                if let Ok(LinkTarget::File(file)) | Err(VaultError::NotDownloaded(file)) =
                    vault.link_target(path, &url)
                    && under(&file, ATTACHMENTS_DIR)
                {
                    self.attachment(vault, &file);
                }
            }
        }
        Ok(())
    }
}

/// Whether the item `name` at `path` (from the vault root) is not hidden:
/// its name does not start with `.`, or it is `.notesapp/` at the root.
fn visible(name: &str, path: &str) -> bool {
    !name.starts_with('.') || path == ".notesapp"
}

/// Whether a whole-vault archive of `input` holds the item at `path`: not the
/// vault's own `vault.yaml` (it gets a new one) or a manifest, and the history
/// and the trash only if chosen.
fn holds(path: &str, input: &ArchiveInput) -> bool {
    path != VAULT_FILE
        && path != ARCHIVE_FILE
        && (input.history || !under(path, HISTORY_DIR))
        && (input.trash || !under(path, TRASH_DIR))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole(history: bool, trash: bool) -> ArchiveInput {
        ArchiveInput {
            chosen: Chosen::Vault,
            name: None,
            notes: Vec::new(),
            history,
            trash,
        }
    }

    #[test]
    fn the_dialog_s_choices_are_understood() {
        let input: ArchiveInput = serde_json::from_str(
            r#"{"chosen": "tag", "name": "radio/qrp", "notes": ["a.md"], "history": false}"#,
        )
        .unwrap();
        assert_eq!(input.chosen, Chosen::Tag);
        assert_eq!(input.name.as_deref(), Some("radio/qrp"));
        assert!(!input.trash);
        let input: ArchiveInput =
            serde_json::from_str(r#"{"chosen": "vault", "history": true, "trash": true}"#).unwrap();
        assert!(input.whole_vault() && input.notes.is_empty());
    }

    #[test]
    fn paths_below_a_folder() {
        assert!(under("attachments/ab/x.png", "attachments"));
        assert!(under(".notesapp/history", HISTORY_DIR));
        assert!(!under(".notesapp/history-old/x", HISTORY_DIR));
        assert!(!under("notes2/a.md", NOTES_DIR));
        assert_eq!(stem_of("radio/Tuner.md"), "Tuner");
    }

    #[test]
    fn what_a_whole_vault_archive_leaves_out() {
        assert!(holds("notes/a.md", &whole(false, false)));
        assert!(holds(".notesapp/settings.yaml", &whole(false, false)));
        assert!(!holds(VAULT_FILE, &whole(true, true)));
        assert!(!holds(ARCHIVE_FILE, &whole(true, true)));
        assert!(!holds(".notesapp/history/X/a.md.zst", &whole(false, true)));
        assert!(holds(".notesapp/history/X/a.md.zst", &whole(true, false)));
        assert!(!holds(".notesapp/trash", &whole(true, false)));
        assert!(holds(".notesapp/trash/X.md", &whole(false, true)));
        assert!(visible(".notesapp", ".notesapp"));
        assert!(!visible(".notesapp", "notes/.notesapp"));
        assert!(!visible(".DS_Store", ".DS_Store"));
    }
}
