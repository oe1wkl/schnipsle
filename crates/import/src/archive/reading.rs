// SPDX-License-Identifier: Apache-2.0
//! Reading an archive (format.md §13): a zip file or the folder unpacked
//! from one, with the safety checks of §13.3 rule 11, and its files sorted
//! by what the import does with them.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use schnipsle_core::VaultError;
use schnipsle_core::archive::ARCHIVE_FILE;
use schnipsle_core::attachments::attachment_hash;
use schnipsle_core::stamp::is_ulid;
use unicode_normalization::UnicodeNormalization as _;

use crate::pipeline::ImportError;

pub(super) const NOTES: &str = "notes/";
pub(super) const ATTACHMENTS: &str = "attachments/";
pub(super) const NOTESAPP: &str = ".notesapp/";
pub(super) const HISTORY: &str = ".notesapp/history/";
pub(super) const TRASH: &str = ".notesapp/trash/";
pub(super) const SMART_FOLDERS: &str = ".notesapp/smart-folders.yaml";
/// The folder Finder's Compress adds beside the archive's folder, with the
/// resource forks and attributes of the files (`._name`): skipped (rule 11).
pub(super) const MACOSX: &str = "__MACOSX/";

/// Where the archive's files are.
#[derive(Debug, Clone)]
pub(super) enum Location {
    /// A zip file: the entry of each file by its path in the archive's
    /// folder, and the zip's size and modification time when read.
    Zip {
        file: PathBuf,
        entries: HashMap<String, usize>,
        seen: (u64, Option<SystemTime>),
    },
    /// An unpacked archive: the archive's folder.
    Folder(PathBuf),
}

/// An archive opened for reading.
pub(super) enum Opened<'a> {
    Zip {
        zip: zip::ZipArchive<fs::File>,
        entries: &'a HashMap<String, usize>,
    },
    Folder(&'a Path),
}

impl<'a> Opened<'a> {
    /// Opens the archive at `location` again, for the import: a zip that
    /// changed since the dry run is refused.
    pub(super) fn open(location: &'a Location) -> Result<Self, ImportError> {
        match location {
            Location::Zip {
                file,
                entries,
                seen,
            } => {
                let changed = || {
                    ImportError::Source(format!(
                        "{} changed since the dry run; choose it again.",
                        display_name(file)
                    ))
                };
                let opened = fs::File::open(file).map_err(|_| changed())?;
                if stamp_of(&opened) != *seen {
                    return Err(changed());
                }
                let zip = zip::ZipArchive::new(opened).map_err(|_| changed())?;
                Ok(Self::Zip { zip, entries })
            }
            Location::Folder(root) => Ok(Self::Folder(root)),
        }
    }

    /// Calls `f` with a reader of the file at `rel`, relative to the
    /// archive's folder.
    pub(super) fn with<T>(
        &mut self,
        rel: &str,
        f: impl FnOnce(&mut dyn Read) -> Result<T, VaultError>,
    ) -> Result<T, VaultError> {
        match self {
            Self::Zip { zip, entries } => {
                let index = entries.get(rel).copied().ok_or_else(|| {
                    io::Error::new(io::ErrorKind::NotFound, format!("{rel} is not in the zip"))
                })?;
                let mut entry = zip.by_index(index).map_err(io::Error::other)?;
                f(&mut entry)
            }
            Self::Folder(root) => {
                let mut file = fs::File::open(full_path(root, rel))?;
                f(&mut file)
            }
        }
    }

    /// The file at `rel` whole.
    pub(super) fn read(&mut self, rel: &str) -> Result<Vec<u8>, VaultError> {
        self.with(rel, |source| {
            let mut bytes = Vec::new();
            source.read_to_end(&mut bytes)?;
            Ok(bytes)
        })
    }
}

/// The size and modification time of a file, to notice a change.
fn stamp_of(file: &fs::File) -> (u64, Option<SystemTime>) {
    file.metadata()
        .map_or((0, None), |m| (m.len(), m.modified().ok()))
}

/// `root` joined with the `/`-separated `rel`.
fn full_path(root: &Path, rel: &str) -> PathBuf {
    rel.split('/')
        .fold(root.to_owned(), |full, part| full.join(part))
}

/// The file or folder name of `path`, NFC, for the report and the log.
pub(super) fn display_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().nfc().collect(),
    )
}

/// The import stops: `name` is an entry it must not read (rule 11).
fn unsafe_entry(input: &Path, name: &str, why: &str) -> ImportError {
    ImportError::Source(format!(
        "{} cannot be imported: the entry “{name}” {why}. Nothing was imported.",
        display_name(input)
    ))
}

pub(super) fn not_an_archive(input: &Path, why: &str) -> ImportError {
    ImportError::Source(format!(
        "{} is not a Schnipsle archive: {why}.",
        display_name(input)
    ))
}

/// Opens the archive at `input`, a zip or a folder, and lists its files
/// (relative to its folder), after the safety checks of rule 11; and whether
/// a zip has a `__MACOSX/` folder beside the archive's, which is skipped.
pub(super) fn locate(input: &Path) -> Result<(Location, Vec<String>, bool), ImportError> {
    if input.is_dir() {
        if !full_path(input, ARCHIVE_FILE).is_file() {
            return Err(not_an_archive(input, "it has no .notesapp/archive.yaml"));
        }
        let mut files = Vec::new();
        walk(input, input, &mut files)?;
        return Ok((Location::Folder(input.to_owned()), files, false));
    }
    let cannot = |e: &dyn std::fmt::Display| {
        ImportError::Source(format!("{} cannot be read: {e}", display_name(input)))
    };
    let file = fs::File::open(input).map_err(|e| cannot(&e))?;
    let seen = stamp_of(&file);
    let mut zip = zip::ZipArchive::new(file).map_err(|e| cannot(&e))?;
    let mut names = Vec::with_capacity(zip.len());
    for index in 0..zip.len() {
        let entry = zip.by_index_raw(index).map_err(|e| cannot(&e))?;
        let name = entry.name().map_err(|e| cannot(&e))?.into_owned();
        let leaves = name.starts_with('/')
            || name.contains('\\')
            || name.split('/').any(|part| part == "..")
            || entry.enclosed_name().is_none();
        if leaves {
            return Err(unsafe_entry(input, &name, "leaves the archive's folder"));
        }
        if entry.is_symlink() {
            return Err(unsafe_entry(input, &name, "is a symbolic link"));
        }
        names.push((name, index, entry.is_dir()));
    }
    let manifests: Vec<&str> = names
        .iter()
        .filter_map(|(name, _, _)| name.strip_suffix(&format!("/{ARCHIVE_FILE}")))
        .filter(|folder| !folder.is_empty() && !folder.contains('/'))
        .collect();
    let [folder] = manifests.as_slice() else {
        return Err(not_an_archive(
            input,
            if manifests.is_empty() {
                "it has no folder with .notesapp/archive.yaml"
            } else {
                "it has more than one folder with .notesapp/archive.yaml"
            },
        ));
    };
    let prefix = format!("{folder}/");
    let mut entries = HashMap::new();
    let mut files = Vec::new();
    let mut macosx = false;
    for (name, index, is_dir) in &names {
        let Some(rel) = name.strip_prefix(&prefix) else {
            if name.trim_end_matches('/') == *folder {
                continue;
            }
            if name.starts_with(MACOSX) {
                macosx = true;
                continue;
            }
            return Err(unsafe_entry(
                input,
                name,
                "lies outside the archive's folder",
            ));
        };
        if *is_dir || rel.is_empty() {
            continue;
        }
        entries.insert(rel.to_owned(), *index);
        files.push(rel.to_owned());
    }
    let location = Location::Zip {
        file: input.to_owned(),
        entries,
        seen,
    };
    Ok((location, files, macosx))
}

/// Lists the files below `dir` of the unpacked archive at `root`.
fn walk(root: &Path, dir: &Path, files: &mut Vec<String>) -> Result<(), ImportError> {
    let cannot =
        |e: &io::Error| ImportError::Source(format!("{} cannot be read: {e}", display_name(dir)));
    let mut entries: Vec<_> = fs::read_dir(dir)
        .map_err(|e| cannot(&e))?
        .collect::<io::Result<_>>()
        .map_err(|e| cannot(&e))?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let kind = fs::symlink_metadata(&path)
            .map_err(|e| cannot(&e))?
            .file_type();
        if kind.is_symlink() {
            return Err(unsafe_entry(root, &rel, "is a symbolic link"));
        }
        if kind.is_dir() {
            walk(root, &path, files)?;
        } else if kind.is_file() {
            if path.to_str().is_none() {
                return Err(unsafe_entry(root, &rel, "has a name that is not UTF-8"));
            }
            files.push(rel);
        } else {
            return Err(unsafe_entry(root, &rel, "is not a file"));
        }
    }
    Ok(())
}

/// The archive's files, sorted by what the import does with them.
#[derive(Default)]
pub(super) struct Contents {
    /// Note files, by their path below `notes/`, sorted.
    pub(super) notes: Vec<String>,
    /// Snapshot names by the `id` (upper case) of their note.
    pub(super) history: BTreeMap<String, Vec<String>>,
    /// Keys of the archive's trash that have their `.md` and `.yaml`.
    pub(super) trash: Vec<String>,
    /// Attachments (paths in the archive), sorted.
    pub(super) attachments: Vec<String>,
    /// Sidecars of attachments.
    pub(super) records: Vec<String>,
    /// Files in `attachments/` that are not named as attachments are.
    pub(super) misnamed: Vec<String>,
    pub(super) smart_folders: bool,
    /// What is not imported (rule 11), for the report.
    pub(super) left_out: Vec<String>,
}

fn hidden(path: &str) -> bool {
    path.split('/').any(|part| part.starts_with('.'))
}

/// Sorts the archive's `files` (relative to its folder) by what the import
/// does with them; `macosx`: a `__MACOSX/` folder beside it is left out.
pub(super) fn contents(files: &[String], macosx: bool) -> Contents {
    let mut c = Contents::default();
    let mut outside = BTreeSet::new();
    if macosx {
        outside.insert(MACOSX.to_owned());
    }
    let mut trash_md = BTreeSet::new();
    let mut trash_yaml = BTreeSet::new();
    let all: HashSet<&str> = files.iter().map(String::as_str).collect();
    for file in files {
        if let Some(rest) = file.strip_prefix(NOTES) {
            if hidden(rest) {
                continue;
            }
            if rest.len() > 3 && rest.to_ascii_lowercase().ends_with(".md") {
                c.notes.push(rest.to_owned());
            } else {
                c.left_out.push(file.clone());
            }
        } else if file.starts_with(ATTACHMENTS) {
            if hidden(file) {
                continue;
            }
            if attachment_hash(file).is_some() {
                c.attachments.push(file.clone());
            } else if file
                .strip_suffix(".yaml")
                .is_some_and(|a| attachment_hash(a).is_some() && all.contains(a))
            {
                c.records.push(file.clone());
            } else {
                c.misnamed.push(file.clone());
            }
        } else if let Some(rest) = file.strip_prefix(HISTORY) {
            if let Some((id, name)) = rest.split_once('/')
                && is_ulid(id)
                && !name.contains('/')
                && !name.starts_with('.')
                && name.ends_with(".md.zst")
            {
                c.history
                    .entry(id.to_ascii_uppercase())
                    .or_default()
                    .push(name.to_owned());
            }
        } else if let Some(name) = file.strip_prefix(TRASH) {
            if let Some(key) = name.strip_suffix(".md") {
                trash_md.insert(key.to_owned());
            } else if let Some(key) = name.strip_suffix(".yaml") {
                trash_yaml.insert(key.to_owned());
            }
        } else if file == SMART_FOLDERS {
            c.smart_folders = true;
        } else if !file.starts_with(NOTESAPP) {
            match file.split_once('/') {
                Some((top, _)) => outside.insert(format!("{top}/")),
                None => outside.insert(file.clone()),
            };
        }
    }
    c.notes.sort();
    c.attachments.sort();
    c.records.sort();
    c.trash = trash_md
        .into_iter()
        .filter(|key| !key.contains('/') && trash_yaml.contains(key))
        .collect();
    c.left_out.splice(0..0, outside);
    c
}

/// Whether an iCloud placeholder `.name.icloud` stands for `full`.
pub(super) fn placeholder_exists(full: &Path) -> bool {
    let name = full
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    full.with_file_name(format!(".{name}.icloud")).exists()
}
