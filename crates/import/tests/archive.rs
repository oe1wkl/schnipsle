// SPDX-License-Identifier: Apache-2.0
//! Importing a Schnipsle archive (ADR-0061, format.md §13.3): the fixture
//! archive imported into `vault-before` gives `vault-after`, from the zip
//! and from the unpacked folder; a second import changes nothing; undo; and
//! the archives the import refuses.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use schnipsle_core::history::snapshot_text;
use schnipsle_core::{ImportLog, LogAction, Vault};
use schnipsle_import::{
    Env, ImportError, Outcome, Plan, PlannedAction, SkipReason, Source, UndoAction, apply, archive,
    plan_undo, undo,
};

const NAME: &str = "Field Notes 2026-12-08";
/// 2026-12-08T09:15:00Z, the time of the fixture's import.
const NOW: u64 = 1_796_721_300_000;
const RUN: &str = "01KC0RN0000000000000000001";
const NEW: &str = "01KC0NEW000000000000000001";
const C: &str = "01KC0NTE00000000000000000C";

/// The fixture's clock, and its ids in the order they are made.
struct FixtureEnv {
    ids: RefCell<Vec<&'static str>>,
}

impl FixtureEnv {
    fn new() -> Self {
        Self {
            ids: RefCell::new(vec![NEW, RUN]),
        }
    }
}

impl Env for FixtureEnv {
    fn now_ms(&self) -> u64 {
        NOW
    }

    fn new_id(&self) -> std::io::Result<String> {
        Ok(self.ids.borrow_mut().pop().expect("no more ids").to_owned())
    }
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/format/13-archive")
}

fn zip_file() -> PathBuf {
    fixtures().join(format!("{NAME}.zip"))
}

fn unpacked() -> PathBuf {
    fixtures().join("archive").join(NAME)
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

/// A copy of `vault-before` in a temporary folder.
fn vault_before() -> (tempfile::TempDir, Vault) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("vault");
    copy_tree(&fixtures().join("vault-before"), &root);
    let vault = Vault::open(&root).unwrap();
    (dir, vault)
}

/// Every file below `root` as text (all of the fixtures' files are);
/// snapshots decompressed, since another zstd writer may compress the same
/// text differently.
fn files(root: &Path) -> BTreeMap<String, String> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
                continue;
            }
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let bytes = fs::read(&path).unwrap();
            let text = if rel.ends_with(".md.zst") {
                snapshot_text(&bytes).unwrap()
            } else {
                String::from_utf8(bytes).unwrap()
            };
            out.insert(rel, text);
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

/// Fails with the files that differ, each with both texts.
fn assert_same(got: &BTreeMap<String, String>, expected: &BTreeMap<String, String>) {
    let mut report = String::new();
    for (path, text) in expected {
        match got.get(path) {
            None => writeln!(report, "missing: {path}").unwrap(),
            Some(g) if g != text => {
                writeln!(report, "differs: {path}\n--- got\n{g}--- expected\n{text}").unwrap();
            }
            Some(_) => {}
        }
    }
    for path in got.keys().filter(|p| !expected.contains_key(*p)) {
        writeln!(report, "extra: {path}").unwrap();
    }
    assert!(report.is_empty(), "{report}");
}

fn import(vault: &Vault, input: &Path) -> Outcome {
    let plan = archive::plan(vault, input).unwrap();
    apply(vault, plan, &FixtureEnv::new()).unwrap()
}

fn row(plan: &Plan, source_id: &str) -> (PlannedAction, Option<SkipReason>, Option<String>) {
    let item = plan
        .items
        .iter()
        .find(|i| i.source_id == source_id)
        .unwrap_or_else(|| panic!("no {source_id} in the report"));
    (item.action, item.reason, item.path.clone())
}

fn id(letter: char) -> String {
    format!("01KC0NTE00000000000000000{letter}")
}

/// The dry run says what the fixtures' README says, and writes nothing.
#[test]
fn the_dry_run_reports_each_note_and_what_comes_along() {
    use PlannedAction::{Add, Copy, Skip, Update};
    let (dir, vault) = vault_before();
    let before = files(vault.root());
    let plan = archive::plan(&vault, &zip_file()).unwrap();
    assert_eq!(files(vault.root()), before, "a dry run writes nothing");

    assert_eq!(plan.source, Source::SchnipsleArchive);
    assert_eq!(plan.input, format!("{NAME}.zip"));
    assert!(plan.tags.is_empty());
    let some = |s: &str| Some(s.to_owned());
    assert_eq!(row(&plan, &id('A')), (Add, None, some("radio/antenna.md")));
    assert_eq!(row(&plan, &id('G')), (Add, None, some("radio/beacon-2.md")));
    assert_eq!(
        row(&plan, &id('E')),
        (Copy, None, some("radio/contest-2.md"))
    );
    assert_eq!(
        row(&plan, &id('D')),
        (Skip, Some(SkipReason::NewerHere), some("radio/logbook.md"))
    );
    assert_eq!(
        row(&plan, &id('F')),
        (Skip, Some(SkipReason::InTrash), None)
    );
    assert_eq!(row(&plan, C), (Update, None, some("qrp/qrp-kit.md")));
    assert_eq!(
        row(&plan, &id('B')),
        (Skip, Some(SkipReason::Same), some("radio/tuner.md"))
    );
    assert_eq!(
        row(&plan, "path:scratch.md"),
        (Add, None, some("scratch.md"))
    );
    let trashed = plan.items.iter().find(|i| i.source_id == id('J')).unwrap();
    assert!(trashed.trashed && trashed.action == Add);
    assert_eq!(plan.items.len(), 9);

    let summary = plan.archive.as_ref().unwrap();
    assert_eq!(summary.vault_name.as_deref(), Some("Field Notes"));
    assert_eq!(summary.chosen.as_deref(), Some("vault"));
    assert_eq!(summary.snapshots, 2);
    assert_eq!(summary.attachments, 1);
    assert_eq!(summary.smart_folders, ["QRP", "Contests 2"]);
    assert_eq!(summary.left_out, ["README.txt"]);
    assert_eq!(
        summary.mismatched,
        [format!("attachments/00/{}.txt", "0".repeat(64))]
    );
    assert_eq!(summary.trash_known, 0);
    let json = serde_json::to_value(&plan).unwrap();
    assert_eq!(json["archive"]["leftOut"][0], "README.txt");
    assert_eq!(json["items"][2]["action"], "copy");
    drop(dir);
}

/// §13.3: the zip imported into `vault-before` gives `vault-after`, file for
/// file, the import log included.
#[test]
fn the_zip_imported_gives_the_vault_after() {
    let (_dir, vault) = vault_before();
    let outcome = import(&vault, &zip_file());
    assert_eq!(outcome.run_id.as_deref(), Some(RUN));
    assert_same(
        &files(vault.root()),
        &files(&fixtures().join("vault-after")),
    );
    let summary = outcome.plan.archive.as_ref().unwrap();
    assert_eq!((summary.snapshots, summary.attachments), (2, 1));
    assert_eq!(summary.smart_folders, ["QRP", "Contests 2"]);
    let mut written: Vec<_> = outcome.written.iter().map(|w| w.path.as_str()).collect();
    written.sort_unstable();
    assert_eq!(
        written,
        [
            "qrp/qrp-kit.md",
            "radio/antenna.md",
            "radio/beacon-2.md",
            "radio/contest-2.md",
            "scratch.md"
        ]
    );
    assert_eq!(outcome.trashed, [id('J')]);
}

/// The unpacked archive gives the same vault; only the log's `input`, the
/// name of what was imported, differs.
#[test]
fn the_unpacked_archive_gives_the_same_vault() {
    let (_dir, vault) = vault_before();
    import(&vault, &unpacked());
    let mut got = files(vault.root());
    let mut expected = files(&fixtures().join("vault-after"));
    let log = format!(".notesapp/import-log/{RUN}.yaml");
    let got_log = got.remove(&log).unwrap();
    let expected_log = expected.remove(&log).unwrap();
    assert_same(&got, &expected);
    assert_eq!(
        got_log,
        expected_log.replace(&format!("input: {NAME}.zip"), &format!("input: {NAME}"))
    );
}

/// A second import of the same archive finds everything here: nothing is
/// written, not even a log.
#[test]
fn a_second_import_changes_nothing() {
    let (_dir, vault) = vault_before();
    import(&vault, &zip_file());
    let after = files(vault.root());
    let plan = archive::plan(&vault, &zip_file()).unwrap();
    for item in &plan.items {
        assert_eq!(item.action, PlannedAction::Skip, "{}", item.source_id);
    }
    assert_eq!(
        row(&plan, "path:scratch.md").1,
        Some(SkipReason::ImportedBefore)
    );
    assert_eq!(row(&plan, &id('E')).1, Some(SkipReason::Same));
    let summary = plan.archive.as_ref().unwrap();
    assert_eq!((summary.snapshots, summary.attachments), (0, 0));
    assert!(summary.smart_folders.is_empty());
    assert_eq!(summary.trash_known, 1);
    let outcome = apply(&vault, plan, &FixtureEnv::new()).unwrap();
    assert_eq!(outcome.run_id, None);
    assert_eq!(files(vault.root()), after);
}

/// Undo (§12.4, rule 10): added notes and copies go to the trash, the
/// updated note gets its version back; snapshots, attachments and the note
/// put into the trash stay.
#[test]
fn an_archive_import_can_be_undone() {
    let (_dir, vault) = vault_before();
    import(&vault, &zip_file());
    let before = files(&fixtures().join("vault-before"));
    let undo_plan = plan_undo(&vault, RUN).unwrap();
    assert_eq!(undo_plan.count(UndoAction::Trash), 4);
    assert_eq!(undo_plan.count(UndoAction::Restore), 1);
    assert_eq!(undo_plan.count(UndoAction::InTrash), 1);
    undo(&vault, RUN, &FixtureEnv::new()).unwrap();
    let now = files(vault.root());
    for (path, bytes) in &before {
        if path.starts_with("notes/") {
            assert_eq!(now.get(path), Some(bytes), "{path}");
        }
    }
    let notes: Vec<_> = now.keys().filter(|p| p.starts_with("notes/")).collect();
    assert_eq!(
        notes.len(),
        before.keys().filter(|p| p.starts_with("notes/")).count()
    );
    let kept = |p: &str| now.contains_key(p);
    assert!(kept(&format!(".notesapp/trash/{}.md", id('J'))));
    assert!(kept(
        ".notesapp/history/01KC0NTE00000000000000000A/20261102T170000Z.md.zst"
    ));
    let log = ImportLog::parse(&now[&format!(".notesapp/import-log/{RUN}.yaml")]).unwrap();
    assert!(log.undone().is_some());
}

/// A note changed between the dry run and the import is left as it is, and
/// the log does not list it.
#[test]
fn a_note_changed_after_the_dry_run_is_not_replaced() {
    let (_dir, vault) = vault_before();
    let plan = archive::plan(&vault, &zip_file()).unwrap();
    let kit = vault.root().join("notes/qrp/qrp-kit.md");
    let edited = fs::read_to_string(&kit).unwrap() + "Edited meanwhile.\n";
    fs::write(&kit, &edited).unwrap();
    let outcome = apply(&vault, plan, &FixtureEnv::new()).unwrap();
    assert_eq!(fs::read_to_string(&kit).unwrap(), edited);
    assert_eq!(row(&outcome.plan, C).1, Some(SkipReason::ChangedMeanwhile));
    let log = fs::read_to_string(
        vault
            .root()
            .join(format!(".notesapp/import-log/{RUN}.yaml")),
    )
    .unwrap();
    let log = ImportLog::parse(&log).unwrap();
    assert!(log.entries().iter().all(|e| e.id != C));
    assert!(log.entries().iter().all(|e| e.action == LogAction::Added));
}

/// The zip is read again for the import: one changed since the dry run is
/// refused before anything is written.
#[test]
fn a_zip_changed_after_the_dry_run_is_refused() {
    let (dir, vault) = vault_before();
    let zip = dir.path().join(format!("{NAME}.zip"));
    fs::copy(zip_file(), &zip).unwrap();
    let plan = archive::plan(&vault, &zip).unwrap();
    fs::OpenOptions::new()
        .append(true)
        .open(&zip)
        .unwrap()
        .write_all(b"more")
        .unwrap();
    let before = files(vault.root());
    let Err(ImportError::Source(why)) = apply(&vault, plan, &FixtureEnv::new()) else {
        panic!("a changed zip is imported");
    };
    assert!(why.contains("changed since the dry run"), "{why}");
    assert_eq!(files(vault.root()), before);
}

/// Writes a zip with `entries` (name, content) and returns its path.
fn zip_with(dir: &Path, name: &str, entries: &[(&str, &[u8])]) -> PathBuf {
    let path = dir.join(name);
    let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    for (entry, bytes) in entries {
        zip.start_file(*entry, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
    path
}

const MANIFEST: &[u8] =
    b"format: 1\ncreated: 2026-12-08T10:15:00+01:00\nvault:\n  id: 01JA7Q5Y0Z8H3K2M6N4P9R1S2T\n";

fn refused(vault: &Vault, input: &Path) -> String {
    match archive::plan(vault, input) {
        Err(ImportError::Source(why)) => why,
        Err(e) => panic!("{e}"),
        Ok(_) => panic!("{} is imported", input.display()),
    }
}

/// Rule 11: an entry that leaves the archive's folder stops the import;
/// one outside `notes/`, `attachments/` and `.notesapp/` is left out.
#[test]
fn entries_outside_the_folder_stop_the_import() {
    let (dir, vault) = vault_before();
    let why = refused(&vault, &fixtures().join("unsafe.zip"));
    assert!(why.contains("notes/../../escape.md"), "{why}");

    let beside = zip_with(
        dir.path(),
        "beside.zip",
        &[
            ("A/.notesapp/archive.yaml", MANIFEST),
            ("A/notes/a.md", b"# A\n"),
            ("B/notes/b.md", b"# B\n"),
        ],
    );
    let why = refused(&vault, &beside);
    assert!(why.contains("“B/notes/b.md” lies outside"), "{why}");

    let outside = zip_with(
        dir.path(),
        "outside.zip",
        &[
            ("A/.notesapp/archive.yaml", MANIFEST),
            ("A/notes/a.md", b"# A\n"),
            ("A/notes/plan.pdf", b"%PDF"),
            ("A/Docs/x.txt", b"x"),
            ("A/Docs/y.txt", b"y"),
            ("A/README.txt", b"r"),
        ],
    );
    let plan = archive::plan(&vault, &outside).unwrap();
    assert_eq!(
        plan.archive.as_ref().unwrap().left_out,
        ["Docs/", "README.txt", "notes/plan.pdf"]
    );
    assert_eq!(plan.count(PlannedAction::Add), 1);
}

/// Rule 11: the `__MACOSX/` folder that Finder's Compress adds beside the
/// archive's folder is left out and named; the archive is imported.
#[test]
fn finder_s_macosx_folder_is_left_out() {
    let (dir, vault) = vault_before();
    let zip = zip_with(
        dir.path(),
        "again.zip",
        &[
            ("A/.notesapp/archive.yaml", MANIFEST),
            ("A/notes/a.md", b"# A\n"),
            ("__MACOSX/A/notes/._a.md", b"\x00\x05\x16\x07"),
            ("__MACOSX/A/._notes", b"\x00\x05\x16\x07"),
        ],
    );
    let plan = archive::plan(&vault, &zip).unwrap();
    assert_eq!(plan.archive.as_ref().unwrap().left_out, ["__MACOSX/"]);
    assert_eq!(plan.count(PlannedAction::Add), 1);
    // Anything else beside the folder still stops the import.
    let other = zip_with(
        dir.path(),
        "other.zip",
        &[
            ("A/.notesapp/archive.yaml", MANIFEST),
            ("__MACOSXX/a.md", b"# A\n"),
        ],
    );
    assert!(refused(&vault, &other).contains("“__MACOSXX/a.md” lies outside"));
}

/// Rule 11: a symbolic link stops the import, in a zip and in a folder.
#[test]
#[cfg(unix)]
fn symbolic_links_stop_the_import() {
    let (dir, vault) = vault_before();
    let path = dir.path().join("link.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("A/.notesapp/archive.yaml", options).unwrap();
    zip.write_all(MANIFEST).unwrap();
    zip.add_symlink("A/notes/passwd.md", "/etc/passwd", options)
        .unwrap();
    zip.finish().unwrap();
    let why = refused(&vault, &path);
    assert!(
        why.contains("“A/notes/passwd.md” is a symbolic link"),
        "{why}"
    );

    let folder = dir.path().join("Unpacked");
    copy_tree(&unpacked(), &folder);
    std::os::unix::fs::symlink("/etc/passwd", folder.join("notes/passwd.md")).unwrap();
    let why = refused(&vault, &folder);
    assert!(
        why.contains("“notes/passwd.md” is a symbolic link"),
        "{why}"
    );
}

/// §13.2: without a manifest, or with a broken one, it is not an archive;
/// one of a newer format is refused.
#[test]
fn only_archives_of_a_known_format_are_imported() {
    let (dir, vault) = vault_before();
    let none = zip_with(dir.path(), "none.zip", &[("A/notes/a.md", b"# A\n")]);
    assert!(refused(&vault, &none).contains("is not a Schnipsle archive"));
    let broken = zip_with(
        dir.path(),
        "broken.zip",
        &[("A/.notesapp/archive.yaml", b"format: 1\n")],
    );
    assert!(refused(&vault, &broken).contains("is not a Schnipsle archive"));
    let manifest = String::from_utf8_lossy(MANIFEST).replace("format: 1", "format: 2");
    let newer = zip_with(
        dir.path(),
        "newer.zip",
        &[("A/.notesapp/archive.yaml", manifest.as_bytes())],
    );
    assert!(refused(&vault, &newer).contains("update Schnipsle"));
    let folder = dir.path().join("Folder");
    fs::create_dir_all(folder.join("notes")).unwrap();
    assert!(refused(&vault, &folder).contains("is not a Schnipsle archive"));
    let not_zip = dir.path().join("notes.zip");
    fs::write(&not_zip, b"not a zip").unwrap();
    assert!(refused(&vault, &not_zip).contains("cannot be read"));
}

/// Rule 3: of two files with one `id` in the archive, the first is matched
/// and the other kept beside it as a copy; the same text twice is written
/// once.
#[test]
fn several_files_with_one_id_are_kept_as_copies() {
    let (dir, vault) = vault_before();
    let note = |created: &str, text: &str| {
        format!("---\nid: 01KC0NTE00000000000000000X\ncreated: {created}\n---\n{text}\n")
    };
    let first = note("2026-11-01T10:00:00Z", "# Older");
    let second = note("2026-11-02T10:00:00Z", "# Newer");
    let zip = zip_with(
        dir.path(),
        "twice.zip",
        &[
            ("A/.notesapp/archive.yaml", MANIFEST),
            ("A/notes/a.md", second.as_bytes()),
            ("A/notes/b.md", first.as_bytes()),
            ("A/notes/c.md", first.as_bytes()),
        ],
    );
    let plan = archive::plan(&vault, &zip).unwrap();
    let actions: Vec<_> = plan.items.iter().map(|i| (i.action, i.reason)).collect();
    assert_eq!(
        actions,
        [
            (PlannedAction::Copy, None),
            (PlannedAction::Add, None),
            (PlannedAction::Skip, Some(SkipReason::Same)),
        ]
    );
    let outcome = apply(&vault, plan, &FixtureEnv::new()).unwrap();
    assert_eq!(outcome.written.len(), 2);
    assert_eq!(
        fs::read_to_string(vault.root().join("notes/b.md")).unwrap(),
        first
    );
    assert_eq!(
        fs::read_to_string(vault.root().join("notes/a.md")).unwrap(),
        second
    );
}

/// An unpacked archive in `dir`: a vault with the manifest, filled by `fill`.
fn archive_folder(dir: &Path, fill: impl FnOnce(&Vault)) -> PathBuf {
    let root = dir.join("Archive");
    fs::create_dir(&root).unwrap();
    let source = Vault::create(&root).unwrap();
    fill(&source);
    fs::write(root.join(".notesapp/archive.yaml"), MANIFEST).unwrap();
    root
}

fn with_id(id: &str, created: &str, body: &str) -> String {
    format!("---\nid: {id}\ncreated: {created}\n---\n{body}\n")
}

/// Rule 3 with an update: the first file with an `id` updates the vault's
/// note, so another file with that `id` and the vault's old text is kept as
/// both, not skipped as the same; a second import then writes nothing.
#[test]
fn a_second_file_with_an_id_is_kept_beside_the_note_it_updates() {
    let (dir, vault) = vault_before();
    let x = "01KC0NTE00000000000000000X";
    let old = with_id(x, "2026-11-01T10:00:00Z", "# Old");
    let new = with_id(x, "2026-11-01T10:00:00Z", "# New");
    let copy = with_id(x, "2026-11-02T10:00:00Z", "# Old");
    vault.create_note_as_is("x.md", &old).unwrap();
    let input = archive_folder(dir.path(), |source| {
        source.create_note_as_is("x.md", &new).unwrap();
        source.create_note_as_is("x copy.md", &copy).unwrap();
        source.snapshot(x, &old).unwrap();
    });
    let plan = archive::plan(&vault, &input).unwrap();
    let actions: Vec<_> = plan.items.iter().map(|i| i.action).collect();
    assert_eq!(actions, [PlannedAction::Copy, PlannedAction::Update]);
    apply(&vault, plan, &FixtureEnv::new()).unwrap();
    assert_eq!(
        fs::read_to_string(vault.root().join("notes/x.md")).unwrap(),
        new
    );
    assert_eq!(
        fs::read_to_string(vault.root().join("notes/x-2.md")).unwrap(),
        copy
    );
    let again = archive::plan(&vault, &input).unwrap();
    assert!(again.items.iter().all(|i| i.action == PlannedAction::Skip));
}

/// Rule 5: a note of the archive's trash whose `id` a note of the vault has
/// stays out of the vault's trash, also when the archive has no such note.
#[test]
fn a_trashed_note_the_vault_still_has_stays_out_of_its_trash() {
    let (dir, vault) = vault_before();
    let y = "01KC0NTE00000000000000000Y";
    vault
        .create_note_as_is("y.md", &with_id(y, "2026-11-01T10:00:00Z", "# Kept here"))
        .unwrap();
    let input = archive_folder(dir.path(), |source| {
        let text = with_id(y, "2026-11-01T10:00:00Z", "# Deleted there");
        source.create_note_as_is("y.md", &text).unwrap();
        source.trash_note("y.md").unwrap();
    });
    let plan = archive::plan(&vault, &input).unwrap();
    assert!(plan.items.iter().all(|i| !i.trashed));
    assert_eq!(plan.archive.as_ref().unwrap().trash_known, 1);
}

/// A note deleted between the dry run and the import is not updated, and the
/// report says it changed meanwhile.
#[test]
fn a_note_deleted_after_the_dry_run_changed_meanwhile() {
    let (_dir, vault) = vault_before();
    let plan = archive::plan(&vault, &zip_file()).unwrap();
    fs::remove_file(vault.root().join("notes/qrp/qrp-kit.md")).unwrap();
    let outcome = apply(&vault, plan, &FixtureEnv::new()).unwrap();
    assert_eq!(row(&outcome.plan, C).1, Some(SkipReason::ChangedMeanwhile));
    assert!(!vault.root().join("notes/qrp/qrp-kit.md").exists());
}

/// Undo tells notes with one `id` apart by the paths the import wrote them
/// to: the one deleted here is missing, though another with its `id` (its
/// copy, rule 3) is in the trash, put there by the user or by the undo.
#[test]
fn undo_tells_notes_with_one_id_apart() {
    let z = "01KC0NTE00000000000000000Z";
    for user_trashes_the_other in [false, true] {
        let (dir, vault) = vault_before();
        let input = archive_folder(dir.path(), |source| {
            let first = with_id(z, "2026-11-01T10:00:00Z", "# First");
            let later = with_id(z, "2026-11-02T10:00:00Z", "# Later");
            source.create_note_as_is("z.md", &first).unwrap();
            source.create_note_as_is("z later.md", &later).unwrap();
        });
        let outcome = apply(
            &vault,
            archive::plan(&vault, &input).unwrap(),
            &FixtureEnv::new(),
        )
        .unwrap();
        let run = outcome.run_id.unwrap();
        let (_, log) = vault
            .import_logs()
            .unwrap()
            .into_iter()
            .find(|(name, _)| name.starts_with(&run))
            .unwrap();
        let paths: Vec<_> = log.unwrap().entries().into_iter().map(|e| e.path).collect();
        assert_eq!(paths.len(), 2);
        // Undo handles the second first, then the first, which is gone.
        fs::remove_file(vault.root().join(&paths[0])).unwrap();
        let second = if user_trashes_the_other {
            let note = paths[1].strip_prefix("notes/").unwrap();
            vault.trash_note(note).unwrap();
            UndoAction::InTrash
        } else {
            UndoAction::Trash
        };
        let actions = |u: &schnipsle_import::Undo| -> Vec<UndoAction> {
            u.items.iter().map(|i| i.action).collect()
        };
        let expected = [second, UndoAction::Missing];
        assert_eq!(actions(&plan_undo(&vault, &run).unwrap()), expected);
        assert_eq!(
            actions(&undo(&vault, &run, &FixtureEnv::new()).unwrap()),
            expected
        );
    }
}

/// ADR-0063 rule 6: the text file of an attachment comes along like its
/// record, and is copied only if the vault has none.
#[test]
fn the_text_of_an_attachment_comes_along() {
    let (dir, vault) = vault_before();
    let mut added = None;
    let input = archive_folder(dir.path(), |source| {
        let attachment = source
            .add_attachment("rechnung.md", "Rechnung.pdf", b"%PDF-1.4 invoice")
            .unwrap();
        source
            .write_attachment_text(&attachment.path, &["Rechnung 4711"])
            .unwrap();
        source
            .create_note(
                "rechnung.md",
                &format!("# Rechnung\n{}\n", attachment.markdown),
            )
            .unwrap();
        added = Some(attachment.path);
    });
    let pdf = added.unwrap();
    let plan = archive::plan(&vault, &input).unwrap();
    assert!(plan.archive.as_ref().unwrap().mismatched.is_empty());
    apply(&vault, plan, &FixtureEnv::new()).unwrap();
    assert_eq!(
        vault.attachment_text(&pdf).unwrap().as_deref(),
        Some("Rechnung 4711")
    );

    // A vault with its own text keeps it.
    let (other_dir, other) = vault_before();
    let _ = other_dir;
    fs::create_dir_all(other.full_path(&pdf).parent().unwrap()).unwrap();
    fs::write(other.full_path(&pdf), b"%PDF-1.4 invoice").unwrap();
    other
        .write_attachment_text(&pdf, &["Eigener Text"])
        .unwrap();
    import(&other, &input);
    assert_eq!(
        other.attachment_text(&pdf).unwrap().as_deref(),
        Some("Eigener Text")
    );
}
