// SPDX-License-Identifier: Apache-2.0
//! Data safety (N-04) of the archive import (ADR-0061, format.md §13.3).
//!
//! Random runs: two vaults trade archives, written by the exporter, while the
//! app and other programs change both, also between an import's dry run and
//! the import itself; now and then an import is undone. After each import and
//! each undo:
//!
//! - every version of a note that was in the vault before is still there: a
//!   note, in the history or in the trash;
//! - attachments, trashed notes and smart folders that were there are as they
//!   were, no snapshot is changed or removed, and no temporary file is left;
//! - the dry run wrote nothing, and its report lists every note of the
//!   archive; a note written is in the vault as the archive has it (rule 4
//!   gives one without `id` front matter) and in the import log; a note
//!   skipped has a reason, "changed meanwhile" only if something did;
//! - the same archive imported again right away writes nothing;
//! - an undo does what its dry run said (but a note found missing may turn
//!   up in the trash, put there by the same undo as a copy with its `id`),
//!   keeps the notes changed since the import and leaves alone the notes its
//!   log does not list.
//!
//! The kill test imports in a child process that is killed part way. The
//! vault then holds no note cut short and none the import log does not list;
//! undone, its notes are as before; imported again, they are as after an
//! import that ran through.
//!
//! `cargo test -p schnipsle-import --test archive_safety` runs four short
//! runs, the kill test and the read-only vaults. The long run (16 runs of
//! 500 steps) is ignored by default; CI runs it in the data-safety job with
//! `cargo test -p schnipsle-import --release --test archive_safety -- --ignored --nocapture`.
//! `SCHNIPSLE_SEED=<n>` repeats a run with that seed, printed on failure.

#[allow(dead_code, reason = "only the environment and the files are used here")]
mod support;

#[allow(
    dead_code,
    reason = "only the notes and the random numbers are used here"
)]
#[path = "../../core/tests/support/generate.rs"]
mod generate;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use generate::{Rng, generate};
use schnipsle_core::history::snapshot_text;
use schnipsle_core::smart_folders::FolderSort;
use schnipsle_core::stamp::is_ulid;
use schnipsle_core::vault::sha256_hex;
use schnipsle_core::{Chosen, ImportLog, Vault, VaultError, front_matter};
use schnipsle_export::{ArchiveInput, plan_archive, write_archive};
use schnipsle_import::{
    ImportError, Outcome, Plan, PlannedAction, SkipReason, Undo, UndoAction, apply, archive,
    plan_undo, runs, undo,
};
use support::TestEnv;

const NAMES: [&str; 2] = ["Mac", "iPhone"];

/// A note's path below `notes/`, if `rel` (relative to the vault root, or to
/// an archive's folder) is one.
fn note_path(rel: &str) -> Option<&str> {
    let path = rel.strip_prefix("notes/")?;
    let visible = !path.split('/').any(|part| part.starts_with('.'));
    (visible && is_md(path)).then_some(path)
}

fn is_md(path: &str) -> bool {
    Path::new(path).extension().is_some_and(|e| e == "md")
}

fn is_snapshot(rel: &str) -> bool {
    rel.starts_with(".notesapp/history/") && rel.ends_with(".md.zst")
}

fn is_trashed_note(rel: &str) -> bool {
    rel.starts_with(".notesapp/trash/") && is_md(rel)
}

fn id_of(text: &str) -> Option<String> {
    front_matter::get(text, "id").map(|id| id.to_ascii_uppercase())
}

/// The `id` of the trashed note at `rel`, as the import takes it: from its
/// front matter, else from its key (format.md §8).
fn trash_id(rel: &str, bytes: &[u8]) -> Option<String> {
    let key = rel.rsplit('/').next()?.strip_suffix(".md")?;
    front_matter::get(&String::from_utf8_lossy(bytes), "id")
        .filter(|id| is_ulid(id))
        .or_else(|| {
            let id = key.split_once('-').map_or(key, |(id, _)| id);
            is_ulid(id).then(|| id.to_owned())
        })
        .map(|id| id.to_ascii_uppercase())
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// What a vault holds that an import or an undo must keep.
struct Kept {
    /// Every file, by its path relative to the vault root.
    files: BTreeMap<String, Vec<u8>>,
    /// The smart folders: `id` → name and query.
    folders: BTreeMap<String, (String, String)>,
}

/// The smart folders of the vault at `root`: `id` → name and query.
fn folders_of(root: &Path) -> BTreeMap<String, (String, String)> {
    Vault::open(root)
        .unwrap()
        .smart_folders()
        .unwrap()
        .list()
        .into_iter()
        .map(|f| (f.id, (f.name, f.query)))
        .collect()
}

impl Kept {
    fn of(root: &Path) -> Self {
        Self {
            files: support::files(root),
            folders: folders_of(root),
        }
    }

    /// Note path below `notes/` → bytes.
    fn notes(&self) -> BTreeMap<&str, &Vec<u8>> {
        self.files
            .iter()
            .filter_map(|(rel, bytes)| note_path(rel).map(|path| (path, bytes)))
            .collect()
    }

    fn note(&self, path: &str) -> Option<&Vec<u8>> {
        self.files.get(&format!("notes/{path}"))
    }

    /// Hashes of every version in the vault: notes, trash and history.
    fn versions(&self) -> BTreeSet<String> {
        let mut all = BTreeSet::new();
        for (rel, bytes) in &self.files {
            if note_path(rel).is_some() || is_trashed_note(rel) {
                all.insert(sha256_hex(bytes));
            } else if is_snapshot(rel) {
                all.insert(sha256_hex(snapshot_text(bytes).unwrap().as_bytes()));
            }
        }
        all
    }
}

/// The notes and trashed notes of an archive.
struct ArchiveFiles {
    /// Path below `notes/` → text.
    notes: BTreeMap<String, String>,
    /// The notes in its trash: path below the archive's folder → bytes.
    trash: BTreeMap<String, Vec<u8>>,
}

impl ArchiveFiles {
    fn read(zip: &Path) -> Self {
        let mut archive = zip::ZipArchive::new(fs::File::open(zip).unwrap()).unwrap();
        let mut out = Self {
            notes: BTreeMap::new(),
            trash: BTreeMap::new(),
        };
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).unwrap();
            let name = entry.name().unwrap().into_owned();
            let Some((_, rel)) = name.split_once('/') else {
                continue;
            };
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            if let Some(path) = note_path(rel) {
                out.notes
                    .insert(path.to_owned(), String::from_utf8(bytes).unwrap());
            } else if is_trashed_note(rel) {
                out.trash.insert(rel.to_owned(), bytes);
            }
        }
        out
    }

    /// `true` if `text`, a note the import wrote for the item `source_id`,
    /// is a note of the archive: byte for byte, or with front matter added
    /// to one without `id` (rule 4).
    fn wrote(&self, source_id: &str, text: &str) -> bool {
        match source_id.strip_prefix("path:") {
            Some(path) => self.notes.get(path).is_some_and(|theirs| {
                id_of(text).is_some() && front_matter::body(theirs) == front_matter::body(text)
            }),
            None => self
                .notes
                .values()
                .any(|theirs| theirs == text && id_of(theirs).as_deref() == Some(source_id)),
        }
    }
}

/// The import log of `run` in the vault at `root`.
fn read_log(root: &Path, run: &str) -> Option<ImportLog> {
    let text = fs::read_to_string(root.join(format!(".notesapp/import-log/{run}.yaml"))).ok()?;
    ImportLog::parse(&text).ok()
}

/// Adds a line to the run's log, shown when a check fails.
macro_rules! say {
    ($run:expr, $($what:tt)*) => {
        $run.log.push(format!("{:5} {}", $run.step, format!($($what)*)))
    };
}

struct Run {
    dir: tempfile::TempDir,
    roots: [PathBuf; 2],
    rng: Rng,
    seed: u64,
    step: usize,
    /// Numbers what is written, so every version differs.
    n: u64,
    env: TestEnv,
    /// The archives written so far.
    archives: Vec<PathBuf>,
    /// The imports of each vault not undone yet.
    imports: [Vec<String>; 2],
    /// The snapshots of each vault: path → hash of the file and of its text.
    snapshots: [HashMap<String, (String, String)>; 2],
    /// What the imports and undos did, for the summary.
    counts: BTreeMap<String, usize>,
    log: Vec<String>,
}

impl Run {
    fn new(seed: u64) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let roots = NAMES.map(|name| dir.path().join(name));
        for (root, seed) in roots.iter().zip([seed * 2, seed * 2 + 1]) {
            fs::create_dir(root).unwrap();
            let vault = Vault::create(root).unwrap();
            generate(vault.notes_dir(), 8, seed).unwrap();
        }
        Self {
            dir,
            roots,
            rng: Rng::new(seed ^ 0xA5C1),
            seed,
            step: 0,
            n: 0,
            env: TestEnv::new(),
            archives: Vec::new(),
            imports: [Vec::new(), Vec::new()],
            snapshots: [HashMap::new(), HashMap::new()],
            counts: BTreeMap::new(),
            log: Vec::new(),
        }
    }

    fn next(&mut self) -> u64 {
        self.n += 1;
        self.n
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.rng.below(100) < percent
    }

    fn pick<T: Clone>(&mut self, items: &[T]) -> Option<T> {
        (!items.is_empty()).then(|| items[self.rng.below(items.len())].clone())
    }

    fn count(&mut self, what: String) {
        *self.counts.entry(what).or_default() += 1;
    }

    #[track_caller]
    fn fail(&self, why: &str) -> ! {
        let tail = self.log[self.log.len().saturating_sub(40)..].join("\n");
        panic!(
            "seed {} (SCHNIPSLE_SEED={}), step {}: {why}\nlast steps:\n{tail}",
            self.seed, self.seed, self.step
        );
    }

    /// The value of `result`; fails with `what` and the error otherwise.
    #[track_caller]
    fn must<T>(&self, result: Result<T, impl std::fmt::Display>, what: &str) -> T {
        result.unwrap_or_else(|e| self.fail(&format!("{what}: {e}")))
    }

    fn vault(&self, v: usize) -> Vault {
        Vault::open(&self.roots[v]).unwrap_or_else(|e| self.fail(&format!("open: {e}")))
    }

    /// The notes of vault `v`, by path below `notes/`.
    fn notes(&self, v: usize) -> Vec<String> {
        support::files(&self.roots[v].join("notes"))
            .into_keys()
            .filter(|p| note_path(&format!("notes/{p}")).is_some())
            .collect()
    }

    /// The files of vault `v`; fails if a temporary file is left or a
    /// snapshot changed or disappeared.
    fn check_files(&mut self, v: usize) -> BTreeMap<String, Vec<u8>> {
        let files = support::files(&self.roots[v]);
        if let Some(temp) = files.keys().find(|rel| rel.contains(".tmp-")) {
            self.fail(&format!("{}: temporary file left: {temp}", NAMES[v]));
        }
        for (rel, (hash, _)) in &self.snapshots[v] {
            match files.get(rel) {
                Some(bytes) if sha256_hex(bytes) == *hash => {}
                Some(_) => self.fail(&format!("{}: the snapshot {rel} changed", NAMES[v])),
                None => self.fail(&format!("{}: the snapshot {rel} disappeared", NAMES[v])),
            }
        }
        for (rel, bytes) in &files {
            if is_snapshot(rel) && !self.snapshots[v].contains_key(rel) {
                let Ok(text) = snapshot_text(bytes) else {
                    self.fail(&format!("{}: the snapshot {rel} cannot be read", NAMES[v]));
                };
                let hashes = (sha256_hex(bytes), sha256_hex(text.as_bytes()));
                self.snapshots[v].insert(rel.clone(), hashes);
            }
        }
        files
    }

    /// What vault `v` holds, checked as [`Run::check_files`] does.
    fn kept(&mut self, v: usize) -> Kept {
        Kept {
            files: self.check_files(v),
            folders: folders_of(&self.roots[v]),
        }
    }

    /// Hashes of every version in `kept` of vault `v`: notes, trash, history.
    fn versions(&self, v: usize, kept: &Kept) -> BTreeSet<String> {
        let mut all = BTreeSet::new();
        for (rel, bytes) in &kept.files {
            if note_path(rel).is_some() || is_trashed_note(rel) {
                all.insert(sha256_hex(bytes));
            } else if let Some((_, text)) = self.snapshots[v].get(rel) {
                all.insert(text.clone());
            }
        }
        all
    }

    // ---- the run --------------------------------------------------------------

    fn run(&mut self, steps: usize) {
        for step in 0..steps {
            self.step = step;
            let v = self.rng.below(2);
            match self.rng.below(100) {
                0..45 => self.change(v),
                45..60 => self.export(v),
                60..90 => self.import(v),
                _ => self.undo(v),
            }
        }
        for v in 0..2 {
            self.check_files(v);
        }
    }

    fn change(&mut self, v: usize) {
        if self.chance(60) {
            self.app(v);
        } else {
            self.outside(v);
        }
    }

    /// The app: edits (with a snapshot first, as after a typing pause),
    /// new notes, delete and restore, a version restored, an attachment, a
    /// smart folder.
    fn app(&mut self, v: usize) {
        let n = self.next();
        let vault = self.vault(v);
        let notes = self.notes(v);
        let pick = self.pick(&notes);
        let who = NAMES[v];
        match (self.rng.below(100), pick) {
            (0..15, _) | (_, None) => {
                let text = format!("# Note {n}\n\nbody {n}\n");
                let new = self.must(vault.create_titled("", &text), "new note");
                say!(self, "{who}: new note {}", new.path);
            }
            (15..55, Some(path)) => {
                if self.chance(50) {
                    self.must(vault.snapshot_note(&path, None), "snapshot");
                }
                let note = self.must(vault.read_note(&path), "read");
                let text = format!("{}\nline {n}\n", note.text);
                self.must(vault.write_note(&path, &text, &note.hash), "save");
                say!(self, "{who}: edit {path}");
            }
            (55..67, Some(path)) => {
                let trashed = self.must(vault.trash_note(&path), "delete");
                say!(self, "{who}: delete {path} as {}", trashed.key);
            }
            (67..77, _) => {
                let trash = self.must(vault.list_trash(), "trash");
                let keys: Vec<String> = trash.into_iter().map(|t| t.key).collect();
                if let Some(key) = self.pick(&keys) {
                    let path = self.must(vault.restore_note(&key), "restore");
                    say!(self, "{who}: restore {key} to {path}");
                }
            }
            (77..87, Some(path)) => {
                let versions = vault.versions(&path).unwrap_or_default();
                let names: Vec<String> = versions.into_iter().map(|version| version.name).collect();
                if let Some(name) = self.pick(&names) {
                    let hash = self.must(vault.read_note(&path), "read").hash;
                    self.must(
                        vault.restore_version(&path, &name, &hash),
                        "restore version",
                    );
                    say!(self, "{who}: restore {path} to {name}");
                }
            }
            (87..95, Some(path)) => {
                let file = format!("file {n}\n");
                let name = format!("file {n}.txt");
                let added = self.must(
                    vault.add_attachment(&path, &name, file.as_bytes()),
                    "attach",
                );
                let note = self.must(vault.read_note(&path), "read");
                let text = format!("{}\n{}\n", note.text, added.markdown);
                self.must(vault.write_note(&path, &text, &note.hash), "save");
                say!(self, "{who}: attach {} to {path}", added.path);
            }
            _ => {
                let name = ["Radio", "QRP", "Choir"][self.rng.below(3)];
                let query = format!("#tag{n}");
                let added =
                    vault.edit_smart_folders(|f| f.add(name, &query, None, FolderSort::default()));
                self.must(added, "smart folder");
                say!(self, "{who}: smart folder {name}");
            }
        }
    }

    /// Other programs and devices: change, delete, rename and copy note
    /// files, drop the front matter, add notes without it.
    fn outside(&mut self, v: usize) {
        let n = self.next();
        let dir = self.roots[v].join("notes");
        let notes = self.notes(v);
        let pick = self.pick(&notes);
        let who = NAMES[v];
        match (self.rng.below(100), pick) {
            (0..15, _) | (_, None) => {
                let path = format!("plain {n}.md");
                fs::write(dir.join(&path), format!("# Plain {n}\n\ntext {n}\n")).unwrap();
                say!(self, "{who} outside: new {path}, no front matter");
            }
            (15..55, Some(path)) => {
                let mut text = fs::read_to_string(dir.join(&path)).unwrap();
                let strip = self.chance(15);
                if strip
                    && let Some(rest) = text.strip_prefix("---\n")
                    && let Some(end) = rest.find("\n---\n")
                {
                    text.drain(.."---\n".len() + end + "\n---\n".len());
                }
                let _ = write!(text, "\nelsewhere {n}\n");
                fs::write(dir.join(&path), text).unwrap();
                say!(
                    self,
                    "{who} outside: edit {path}{}",
                    if strip { ", front matter gone" } else { "" }
                );
            }
            (55..65, Some(path)) => {
                fs::remove_file(dir.join(&path)).unwrap();
                say!(self, "{who} outside: delete {path}");
            }
            (65..80, Some(path)) => {
                let to = match path.rsplit_once('/') {
                    Some((folder, _)) => format!("{folder}/moved {n}.md"),
                    None => format!("moved {n}.md"),
                };
                fs::rename(dir.join(&path), dir.join(&to)).unwrap();
                say!(self, "{who} outside: rename {path} to {to}");
            }
            (_, Some(path)) => {
                let copy = format!("{} {n}.md", path.trim_end_matches(".md"));
                let text = fs::read_to_string(dir.join(&path)).unwrap();
                fs::write(dir.join(&copy), format!("{text}\nother device {n}\n")).unwrap();
                say!(self, "{who} outside: copy {path} as {copy}");
            }
        }
    }

    /// An archive of vault `v`: the whole vault, or some of its notes, with
    /// or without history and trash.
    fn export(&mut self, v: usize) {
        let n = self.next();
        let vault = self.vault(v);
        let input = if self.chance(40) {
            ArchiveInput {
                chosen: Chosen::Vault,
                name: None,
                notes: Vec::new(),
                history: self.chance(70),
                trash: self.chance(50),
            }
        } else {
            let notes: Vec<String> = self
                .notes(v)
                .into_iter()
                .filter(|_| self.rng.below(2) == 0)
                .collect();
            if notes.is_empty() {
                return;
            }
            ArchiveInput {
                chosen: Chosen::Notes,
                name: None,
                notes,
                history: self.chance(60),
                trash: false,
            }
        };
        let to = self.dir.path().join(format!("{} {n}.zip", NAMES[v]));
        let plan = plan_archive(&vault, &input)
            .unwrap_or_else(|e| self.fail(&format!("export plan: {e}")));
        write_archive(&vault, &input, &plan, &to, "archive_safety", &mut |_, _| ())
            .unwrap_or_else(|e| self.fail(&format!("export: {e}")));
        say!(
            self,
            "{}: export {} notes as {} (history {}, trash {})",
            NAMES[v],
            plan.notes(),
            to.file_name().unwrap().to_string_lossy(),
            input.history,
            input.trash
        );
        self.archives.push(to);
    }

    fn import(&mut self, v: usize) {
        let archives = self.archives.clone();
        let Some(zip) = self.pick(&archives) else {
            return;
        };
        let name = zip.file_name().unwrap().to_string_lossy().into_owned();
        let vault = self.vault(v);
        let before = support::files(&self.roots[v]);
        let plan = archive::plan(&vault, &zip)
            .unwrap_or_else(|e| self.fail(&format!("dry run of {name}: {e}")));
        if support::files(&self.roots[v]) != before {
            self.fail(&format!("the dry run of {name} wrote to the vault"));
        }
        let meanwhile = self.chance(30);
        if meanwhile {
            self.meanwhile(v, &plan);
        }
        let kept = self.kept(v);
        let later = 1000 * self.rng.below(3) as u64;
        self.env.now_ms.set(self.env.now_ms.get() + later);
        let outcome = apply(&self.vault(v), plan, &self.env)
            .unwrap_or_else(|e| self.fail(&format!("import of {name}: {e}")));
        say!(
            self,
            "{}: import {name}{}: {} written, run {:?}",
            NAMES[v],
            if meanwhile {
                " (changed meanwhile)"
            } else {
                ""
            },
            outcome.written.len(),
            outcome.run_id
        );
        let after = self.kept(v);
        self.check_kept(v, &kept, &after, "the import");
        self.check_import(v, &zip, &outcome, [&kept, &after], meanwhile);
        if let Some(run) = outcome.run_id {
            self.imports[v].push(run);
        }
        if !meanwhile {
            let again = archive::plan(&self.vault(v), &zip)
                .unwrap_or_else(|e| self.fail(&format!("dry run of {name} again: {e}")));
            if let Some(item) = again.items.iter().find(|i| i.action != PlannedAction::Skip) {
                let id = &item.source_id;
                let mut why = format!("{name} imported again would write {id}:");
                for (when, plan) in [("first", &outcome.plan), ("again", &again)] {
                    for i in plan.items.iter().filter(|i| i.source_id == *id) {
                        let _ = write!(
                            why,
                            "\n  {when}: {:?} {:?} {:?}",
                            i.action, i.reason, i.path
                        );
                    }
                }
                for (path, bytes) in after.notes() {
                    let text = String::from_utf8_lossy(bytes);
                    if id_of(&text).as_deref() == Some(id.as_str()) {
                        let _ = write!(why, "\n  here: {path}\n{text}");
                    }
                }
                for (path, text) in &ArchiveFiles::read(&zip).notes {
                    if id_of(text).as_deref() == Some(id.as_str()) {
                        let _ = write!(why, "\n  archive: {path}\n{text}");
                    }
                }
                self.fail(&why);
            }
        }
    }

    /// Changes between the dry run and the import, mostly to the notes the
    /// import writes over or beside.
    fn meanwhile(&mut self, v: usize, plan: &Plan) {
        let planned: Vec<(PlannedAction, String)> = plan
            .items
            .iter()
            .filter(|i| i.action != PlannedAction::Skip && !i.trashed)
            .filter_map(|i| i.path.clone().map(|path| (i.action, path)))
            .collect();
        for _ in 0..=self.rng.below(3) {
            match self.pick(&planned) {
                Some((action, path)) if self.chance(70) => self.change_planned(v, action, &path),
                _ => self.change(v),
            }
        }
    }

    /// A note the import updates is changed, deleted or moved; a note is put
    /// where the import adds one.
    fn change_planned(&mut self, v: usize, action: PlannedAction, path: &str) {
        let n = self.next();
        let dir = self.roots[v].join("notes");
        let who = NAMES[v];
        if action != PlannedAction::Update {
            if !dir.join(path).exists() {
                fs::create_dir_all(dir.join(path).parent().unwrap()).unwrap();
                fs::write(dir.join(path), format!("# Taken {n}\n\ntaken {n}\n")).unwrap();
                say!(
                    self,
                    "{who} meanwhile: new {path}, where a note is to be added"
                );
            }
            return;
        }
        let Ok(text) = fs::read_to_string(dir.join(path)) else {
            return;
        };
        match self.rng.below(3) {
            0 => {
                fs::write(dir.join(path), format!("{text}\nmeanwhile {n}\n")).unwrap();
                say!(self, "{who} meanwhile: edit {path}, which is to be updated");
            }
            1 => {
                fs::remove_file(dir.join(path)).unwrap();
                say!(
                    self,
                    "{who} meanwhile: delete {path}, which is to be updated"
                );
            }
            _ => {
                let to = match path.rsplit_once('/') {
                    Some((folder, _)) => format!("{folder}/moved {n}.md"),
                    None => format!("moved {n}.md"),
                };
                fs::rename(dir.join(path), dir.join(&to)).unwrap();
                say!(
                    self,
                    "{who} meanwhile: rename {path}, which is to be updated, to {to}"
                );
            }
        }
    }

    /// Nothing of `before` is lost in `after`, what `what` left.
    fn check_kept(&self, v: usize, before: &Kept, after: &Kept, what: &str) {
        let who = NAMES[v];
        let all = self.versions(v, after);
        for (path, bytes) in before.notes() {
            if !all.contains(&sha256_hex(bytes)) {
                self.fail(&format!(
                    "{who}: {what} lost the version of {path} before it:\n{}",
                    String::from_utf8_lossy(bytes)
                ));
            }
        }
        for (rel, bytes) in &before.files {
            let keep = rel.starts_with("attachments/") || rel.starts_with(".notesapp/trash/");
            if keep && after.files.get(rel) != Some(bytes) {
                self.fail(&format!("{who}: {what} changed or removed {rel}"));
            }
        }
        for (id, folder) in &before.folders {
            if after.folders.get(id) != Some(folder) {
                self.fail(&format!(
                    "{who}: {what} changed the smart folder {folder:?}"
                ));
            }
        }
    }

    /// The report lists every note of the archive; what it says was written
    /// is in the vault and in the log; what it skipped has a reason.
    fn check_import(
        &mut self,
        v: usize,
        zip: &Path,
        outcome: &Outcome,
        [before, after]: [&Kept; 2],
        meanwhile: bool,
    ) {
        use PlannedAction::{Add, Copy, Skip, Update};
        let theirs = ArchiveFiles::read(zip);
        let items = &outcome.plan.items;
        let listed = items.iter().filter(|i| !i.trashed).count();
        if listed != theirs.notes.len() {
            self.fail(&format!(
                "the report lists {listed} of the archive's {} notes",
                theirs.notes.len()
            ));
        }
        let log = outcome
            .run_id
            .as_deref()
            .map(|run| read_log(&self.roots[v], run));
        if log
            .as_ref()
            .is_some_and(|log| log.as_ref().and_then(ImportLog::finished).is_none())
        {
            self.fail(&format!("the log of {:?} is not finished", outcome.run_id));
        }
        let entries = log.flatten().map(|log| log.entries()).unwrap_or_default();
        let mut seen = Vec::new();
        for item in items {
            let what = format!("{} ({:?}, {:?})", item.source_id, item.action, item.path);
            let label = match (item.action, item.reason) {
                (Skip, None) => self.fail(&format!("{what} skipped without a reason")),
                (Skip, Some(reason)) => format!("skipped: {reason:?}"),
                (Add, _) if item.trashed => "into the trash".to_owned(),
                (Add, _) if item.source_id.starts_with("path:") => "added without id".to_owned(),
                (Add, _) => "added".to_owned(),
                (Update, _) => "updated".to_owned(),
                (Copy, _) => "kept as both".to_owned(),
            };
            seen.push(label);
            match item.reason {
                Some(SkipReason::Failed) => {
                    self.fail(&format!("{what} failed: {:?}", item.problems));
                }
                Some(SkipReason::ChangedMeanwhile) if !meanwhile => {
                    self.fail(&format!("{what} changed meanwhile, but nothing did"));
                }
                _ => {}
            }
            if item.action == Skip {
                continue;
            }
            if item.trashed {
                self.check_trashed(&what, &item.source_id, &theirs, before, after);
                continue;
            }
            let Some(path) = &item.path else {
                self.fail(&format!("{what} has no path"));
            };
            let Some(bytes) = after.note(path) else {
                self.fail(&format!("{what} is not in the vault"));
            };
            if !theirs.wrote(&item.source_id, &String::from_utf8_lossy(bytes)) {
                self.fail(&format!(
                    "{what} is not as in the archive:\n{}",
                    String::from_utf8_lossy(bytes)
                ));
            }
            let hash = sha256_hex(bytes);
            let logged = format!("notes/{path}");
            if !entries.iter().any(|e| e.hash == hash && e.path == logged) {
                self.fail(&format!("{what} is not in the import log"));
            }
        }
        for label in seen {
            self.count(label);
        }
    }

    /// A note of the archive's trash the import put into the vault's: it is
    /// there byte for byte, and the vault had no note with its `id` (rule 5).
    fn check_trashed(
        &self,
        what: &str,
        id: &str,
        theirs: &ArchiveFiles,
        before: &Kept,
        after: &Kept,
    ) {
        let id = Some(id.to_owned());
        let known = before.files.iter().find(|(rel, bytes)| {
            let text = || String::from_utf8_lossy(bytes);
            (note_path(rel).is_some() && id_of(&text()) == id)
                || (is_trashed_note(rel) && trash_id(rel, bytes) == id)
        });
        if let Some((rel, _)) = known {
            self.fail(&format!(
                "{what} went into the trash, but the vault had {rel} with its id"
            ));
        }
        let ours: Vec<&Vec<u8>> = after
            .files
            .iter()
            .filter(|(rel, _)| is_trashed_note(rel))
            .map(|(_, bytes)| bytes)
            .collect();
        let found = theirs
            .trash
            .iter()
            .any(|(rel, bytes)| trash_id(rel, bytes) == id && ours.contains(&bytes));
        if !found {
            self.fail(&format!("{what} is not in the vault's trash"));
        }
    }

    fn undo(&mut self, v: usize) {
        if self.imports[v].is_empty() {
            return;
        }
        let at = self.rng.below(self.imports[v].len());
        let run = self.imports[v].remove(at);
        let who = NAMES[v];
        let kept = self.kept(v);
        let vault = self.vault(v);
        let planned =
            plan_undo(&vault, &run).unwrap_or_else(|e| self.fail(&format!("plan undo {run}: {e}")));
        let done = undo(&vault, &run, &self.env)
            .unwrap_or_else(|e| self.fail(&format!("undo {run}: {e}")));
        let actions = |u: &Undo| -> Vec<UndoAction> { u.items.iter().map(|i| i.action).collect() };
        say!(self, "{who}: undo {run}: {:?}", actions(&done));
        let after = self.kept(v);
        self.check_kept(v, &kept, &after, "the undo");
        // A note the dry run found missing may be found in the trash after
        // all: one the same undo put there, with the same `id` (a copy).
        let trashed_now: HashSet<&str> = done
            .items
            .iter()
            .filter(|i| i.action == UndoAction::Trash)
            .filter_map(|i| i.trash_key.as_deref())
            .collect();
        let agrees = planned.items.len() == done.items.len()
            && planned.items.iter().zip(&done.items).all(|(p, d)| {
                p.action == d.action
                    || (p.action == UndoAction::Missing
                        && d.action == UndoAction::InTrash
                        && d.trash_key
                            .as_deref()
                            .is_some_and(|k| trashed_now.contains(k)))
            });
        if !agrees {
            self.fail(&format!(
                "the undo of {run} did {:?}, its dry run said {:?}",
                actions(&done),
                actions(&planned)
            ));
        }
        let ids: HashSet<String> = read_log(&self.roots[v], &run)
            .map(|log| log.entries())
            .unwrap_or_default()
            .into_iter()
            .map(|e| e.id.to_ascii_uppercase())
            .collect();
        for (path, bytes) in kept.notes() {
            let id = id_of(&String::from_utf8_lossy(bytes));
            if id.is_none_or(|id| !ids.contains(&id)) && after.note(path) != Some(bytes) {
                self.fail(&format!(
                    "the undo of {run} changed {path}, which it did not import"
                ));
            }
        }
        for item in &done.items {
            if item.action == UndoAction::Keep
                && let Some(path) = &item.path
                && kept.note(path) != after.note(path)
            {
                self.fail(&format!("the undo of {run} kept {path}, but changed it"));
            }
            self.count(format!("undo: {:?}", item.action));
        }
    }
}

fn seeds(default: std::ops::Range<u64>) -> Vec<u64> {
    match std::env::var("SCHNIPSLE_SEED") {
        Ok(seed) => vec![seed.parse().expect("SCHNIPSLE_SEED is a number")],
        Err(_) => default.collect(),
    }
}

/// Runs `steps` steps with each seed, each in a thread of its own, and adds
/// up what the imports and undos did.
fn runs_of(seeds: &[u64], steps: usize) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    std::thread::scope(|scope| {
        let runs: Vec<_> = seeds
            .iter()
            .map(|&seed| {
                scope.spawn(move || {
                    let mut run = Run::new(seed);
                    run.run(steps);
                    run.counts
                })
            })
            .collect();
        for run in runs {
            let done = run.join().unwrap_or_else(|e| std::panic::resume_unwind(e));
            for (what, n) in done {
                *counts.entry(what).or_default() += n;
            }
        }
    });
    counts
}

#[test]
fn random_runs() {
    let counts = runs_of(&seeds(1..5), 120);
    if std::env::var("SCHNIPSLE_SEED").is_err() {
        // The runs reach every way a note can go.
        for what in [
            "added",
            "added without id",
            "updated",
            "kept as both",
            "into the trash",
            "skipped: Same",
            "skipped: NewerHere",
            "skipped: InTrash",
            "skipped: ImportedBefore",
            "skipped: ChangedMeanwhile",
            "undo: Trash",
            "undo: Restore",
            "undo: Keep",
        ] {
            assert!(counts.contains_key(what), "never {what}: {counts:?}");
        }
    }
}

#[test]
#[ignore = "long; CI runs it with --release"]
fn long_random_runs() {
    let seeds = seeds(1000..1016);
    let counts = runs_of(&seeds, 500);
    println!("{} runs of 500 steps, nothing lost:", seeds.len());
    for (what, n) in counts {
        println!("{n:8}  {what}");
    }
}

// ---- killed part way ------------------------------------------------------------

const CHILD_VAULT: &str = "SCHNIPSLE_ARCHIVE_CHILD_VAULT";
const CHILD_ZIP: &str = "SCHNIPSLE_ARCHIVE_CHILD_ZIP";

/// Run by [`killed_while_importing`] in a child process: imports the archive.
#[test]
#[ignore = "started by killed_while_importing"]
fn child_importer() {
    let (Ok(root), Ok(zip)) = (std::env::var(CHILD_VAULT), std::env::var(CHILD_ZIP)) else {
        return;
    };
    let vault = Vault::open(&root).unwrap();
    let plan = archive::plan(&vault, Path::new(&zip)).unwrap();
    apply(&vault, plan, &TestEnv::new()).unwrap();
}

fn start_child(root: &Path, zip: &Path) -> Child {
    Command::new(std::env::current_exe().unwrap())
        .args([
            "child_importer",
            "--exact",
            "--ignored",
            "--nocapture",
            "--quiet",
        ])
        .env(CHILD_VAULT, root)
        .env(CHILD_ZIP, zip)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

/// A vault ("here") and an archive of another vault ("there") that shares
/// 60 notes with it. There, every third was changed after a snapshot (an
/// update here); here, every seventh was changed after a snapshot (newer
/// here, or kept as both where both changed). There are also 20 new notes,
/// 6 without front matter and 4 in the trash: more than two batches of the
/// import log.
fn two_vaults(dir: &Path) -> (PathBuf, PathBuf) {
    let there = dir.join("there");
    let here = dir.join("here");
    for root in [&there, &here] {
        fs::create_dir(root).unwrap();
        Vault::create(root).unwrap();
    }
    let source = Vault::open(&there).unwrap();
    generate(source.notes_dir(), 60, 11).unwrap();
    let target = Vault::open(&here).unwrap();
    copy_tree(source.notes_dir(), target.notes_dir());
    let target = Vault::open(&here).unwrap();
    let edit = |vault: &Vault, path: &str, what: &str| {
        vault.snapshot_note(path, None).unwrap();
        let note = vault.read_note(path).unwrap();
        vault
            .write_note(path, &format!("{}\n{what}\n", note.text), &note.hash)
            .unwrap();
    };
    let paths: Vec<String> = support::files(source.notes_dir()).into_keys().collect();
    for (k, path) in paths.iter().enumerate() {
        if k % 3 == 0 {
            edit(&source, path, "changed there");
        }
        if k % 7 == 0 {
            edit(&target, path, "changed here");
        }
    }
    for k in 0..20 {
        source
            .create_titled("new", &format!("# New {k}\n\nnew text {k}\n"))
            .unwrap();
    }
    for k in 0..6 {
        fs::write(
            source.notes_dir().join(format!("plain {k}.md")),
            format!("# Plain {k}\n\nplain text {k}\n"),
        )
        .unwrap();
    }
    for k in 0..4 {
        let new = source
            .create_titled("", &format!("# Gone {k}\n\ngone {k}\n"))
            .unwrap();
        source.trash_note(&new.path).unwrap();
    }
    let input = ArchiveInput {
        chosen: Chosen::Vault,
        name: None,
        notes: Vec::new(),
        history: true,
        trash: true,
    };
    let zip = dir.join("there.zip");
    let plan = plan_archive(&source, &input).unwrap();
    write_archive(
        &source,
        &input,
        &plan,
        &zip,
        "archive_safety",
        &mut |_, _| (),
    )
    .unwrap();
    (here, zip)
}

/// The notes that differ between `got` and `expected`, with both texts.
fn differing(got: &Kept, expected: &Kept) -> String {
    let (got, expected) = (got.notes(), expected.notes());
    let mut out = String::new();
    for path in got.keys().chain(expected.keys()).collect::<BTreeSet<_>>() {
        let text = |notes: &BTreeMap<&str, &Vec<u8>>| {
            notes.get(path).map_or_else(
                || "(none)".to_owned(),
                |b| String::from_utf8_lossy(b).into_owned(),
            )
        };
        if got.get(path) != expected.get(path) {
            let _ = write!(
                out,
                "\n{path}\n--- got\n{}--- expected\n{}",
                text(&got),
                text(&expected)
            );
        }
    }
    out
}

/// The bodies of a vault's notes, how often each: notes without `id` get one
/// (and the time) on import, the rest of them is the same.
fn bodies(kept: &Kept) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for bytes in kept.notes().values() {
        let text = String::from_utf8_lossy(bytes);
        *out.entry(front_matter::body(&text).to_owned()).or_default() += 1;
    }
    out
}

/// Checks the vault at `root` after an import was killed: nothing of
/// `before` lost, no note cut short, none written that the log does not
/// list. Returns whether the import had started writing notes.
fn check_killed(round: usize, root: &Path, before: &Kept, theirs: &ArchiveFiles) -> bool {
    let now = Kept::of(root);
    let all = now.versions();
    for (path, bytes) in before.notes() {
        assert!(
            all.contains(&sha256_hex(bytes)),
            "round {round}: the version of {path} before the import is lost"
        );
    }
    let logged: HashSet<String> = runs(&Vault::open(root).unwrap())
        .unwrap()
        .iter()
        .filter_map(|run| read_log(root, &run.id))
        .flat_map(|log| log.entries())
        .map(|e| e.hash)
        .collect();
    let mut written = false;
    for (path, bytes) in now.notes() {
        if before.note(path) == Some(bytes) {
            continue;
        }
        written = true;
        let text = String::from_utf8_lossy(bytes);
        assert!(
            logged.contains(&sha256_hex(bytes)),
            "round {round}: {path} was written, but the import log does not list it"
        );
        let source_id = id_of(&text).unwrap_or_default();
        let whole = theirs.wrote(&source_id, &text)
            || theirs
                .notes
                .iter()
                .any(|(p, _)| theirs.wrote(&format!("path:{p}"), &text));
        assert!(
            whole,
            "round {round}: {path} is not a note of the archive:\n{text}"
        );
    }
    for (rel, bytes) in &before.files {
        if rel.starts_with("attachments/") || rel.starts_with(".notesapp/trash/") {
            assert_eq!(now.files.get(rel), Some(bytes), "round {round}: {rel}");
        }
    }
    written
}

/// The app killed while it imports (SIGKILL, no clean-up of any kind), at a
/// random moment: see the module documentation.
#[test]
fn killed_while_importing() {
    let dir = tempfile::tempdir().unwrap();
    let (here, zip) = two_vaults(dir.path());
    let before = Kept::of(&here);
    let theirs = ArchiveFiles::read(&zip);

    // An import that runs through: what the others must come to, and how long it takes.
    let through = dir.path().join("through");
    copy_tree(&here, &through);
    let started = Instant::now();
    let mut child = start_child(&through, &zip);
    let status = child.wait().unwrap();
    let mut err = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut err)
        .unwrap();
    assert!(status.success(), "the import failed: {err}");
    let full = u64::try_from(started.elapsed().as_millis()).unwrap().max(1);
    let complete = bodies(&Kept::of(&through));

    let mut rng = Rng::new(17);
    let mut during = 0;
    for round in 0..8 {
        let root = dir.path().join(format!("round {round}"));
        copy_tree(&here, &root);
        let mut child = start_child(&root, &zip);
        std::thread::sleep(Duration::from_millis(rng.next() % full));
        child.kill().unwrap();
        child.wait().unwrap();
        if check_killed(round, &root, &before, &theirs) {
            during += 1;
        }
        let vault = Vault::open(&root).unwrap();
        if round % 2 == 0 {
            // Undone, the notes are as they were.
            for run in runs(&vault).unwrap() {
                undo(&vault, &run.id, &TestEnv::new()).unwrap();
            }
            let diff = differing(&Kept::of(&root), &before);
            assert!(diff.is_empty(), "round {round}: after the undo:{diff}");
        } else {
            // Imported again, they are as after an import that ran through.
            let env = TestEnv::new();
            env.now_ms.set(env.now_ms.get() + 86_400_000);
            apply(&vault, archive::plan(&vault, &zip).unwrap(), &env).unwrap();
            assert_eq!(
                bodies(&Kept::of(&root)),
                complete,
                "round {round}: imported again"
            );
        }
    }
    println!("8 kills, {during} while notes were written; the import takes {full} ms");
}

// ---- read-only vaults -----------------------------------------------------------

/// A vault the app may not write to is left as it is: one of a newer format
/// is refused before anything is written; in a folder without write
/// permission, every write fails and nothing changes.
#[test]
fn read_only_vaults_are_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (here, zip) = two_vaults(dir.path());

    let newer = dir.path().join("newer");
    copy_tree(&here, &newer);
    fs::write(
        newer.join(".notesapp/vault.yaml"),
        "format: 99\nid: 01JA7Q5Y0Z8H3K2M6N4P9R1S2T\n",
    )
    .unwrap();
    let vault = Vault::open(&newer).unwrap();
    assert!(vault.read_only().is_some());
    let before = support::files(&newer);
    let plan = archive::plan(&vault, &zip).unwrap();
    let result = apply(&vault, plan, &TestEnv::new());
    assert!(
        matches!(result, Err(ImportError::Vault(VaultError::ReadOnly(_)))),
        "{:?}",
        result.err()
    );
    assert_eq!(support::files(&newer), before);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let locked = dir.path().join("locked");
        copy_tree(&here, &locked);
        let before = support::files(&locked);
        let mut folders = vec![locked.clone()];
        let mut at = 0;
        while at < folders.len() {
            for entry in fs::read_dir(&folders[at]).unwrap().flatten() {
                if entry.file_type().unwrap().is_dir() {
                    folders.push(entry.path());
                }
            }
            at += 1;
        }
        let set = |mode: u32| {
            for folder in &folders {
                fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
            }
        };
        set(0o555);
        if fs::write(locked.join("probe"), "x").is_ok() {
            set(0o755);
            eprintln!("skipped: permissions are not enforced here (root?)");
            return;
        }
        let vault = Vault::open(&locked).unwrap();
        let plan = archive::plan(&vault, &zip).unwrap();
        let result = apply(&vault, plan, &TestEnv::new());
        set(0o755);
        assert!(result.is_err(), "the import wrote into a locked vault");
        assert_eq!(support::files(&locked), before);
    }
}
