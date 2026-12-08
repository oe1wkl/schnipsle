// SPDX-License-Identifier: Apache-2.0
//! The fixtures of format.md §13 (ADR-0061) in
//! `tests/fixtures/format/13-archive/`, checked against each other; the
//! import itself is tested in `archive.rs`. The zip holds the unpacked
//! archive, the archive and both vaults open as vaults, the histories hold
//! what the matching rules of §13.3 rule 2 need, and the expected import log
//! agrees with the vault after the import.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use schnipsle_core::vault::sha256_hex;
use schnipsle_core::{ImportLog, LogAction, SmartFolders, Vault, front_matter};

const NAME: &str = "Field Notes 2026-12-08";
const A: &str = "01KC0NTE00000000000000000A";
const C: &str = "01KC0NTE00000000000000000C";
const D: &str = "01KC0NTE00000000000000000D";

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/format/13-archive")
}

fn archive() -> PathBuf {
    fixtures().join("archive").join(NAME)
}

fn before() -> PathBuf {
    fixtures().join("vault-before")
}

fn after() -> PathBuf {
    fixtures().join("vault-after")
}

/// Every file below `dir`, by its `/`-separated path relative to it.
fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path.strip_prefix(root).unwrap().to_string_lossy();
                out.insert(rel.replace('\\', "/"), fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

fn note_paths(root: &Path) -> Vec<String> {
    let mut paths: Vec<_> = Vault::open(root)
        .unwrap()
        .list_notes()
        .unwrap()
        .into_iter()
        .map(|n| n.path)
        .collect();
    paths.sort();
    paths
}

fn read(root: &Path, rel: &str) -> String {
    fs::read_to_string(root.join(rel)).unwrap()
}

/// §13.1 rule 1: one folder named as the archive, holding the archive's
/// vault byte for byte.
#[test]
fn the_zip_holds_the_unpacked_archive() {
    let file = fs::File::open(fixtures().join(format!("{NAME}.zip"))).unwrap();
    let mut zip = zip::ZipArchive::new(file).unwrap();
    let mut entries = BTreeMap::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).unwrap();
        let name = entry.name().unwrap().into_owned();
        let rel = name
            .strip_prefix(&format!("{NAME}/"))
            .unwrap_or_else(|| panic!("{name} is outside the archive's folder"))
            .to_owned();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        entries.insert(rel, bytes);
    }
    assert_eq!(entries, files(&archive()));
}

/// §13.1 rule 2: unpacked, an archive is a vault; so are both vaults.
#[test]
fn the_archive_and_both_vaults_open_as_vaults() {
    assert_eq!(
        note_paths(&archive()),
        [
            "radio/antenna.md",
            "radio/beacon.md",
            "radio/contest.md",
            "radio/logbook.md",
            "radio/old-rig.md",
            "radio/qrp-kit.md",
            "radio/tuner.md",
            "scratch.md",
        ]
    );
    assert_eq!(
        note_paths(&before()),
        [
            "qrp/qrp-kit.md",
            "radio/beacon.md",
            "radio/contest.md",
            "radio/logbook.md",
            "radio/tuner.md",
        ]
    );
    assert_eq!(
        note_paths(&after()),
        [
            "qrp/qrp-kit.md",
            "radio/antenna.md",
            "radio/beacon-2.md",
            "radio/beacon.md",
            "radio/contest-2.md",
            "radio/contest.md",
            "radio/logbook.md",
            "radio/tuner.md",
            "scratch.md",
        ]
    );
}

/// What §13.3 rule 2 decides each note by holds in the fixtures.
#[test]
fn the_histories_hold_what_the_matching_needs() {
    let archive_vault = Vault::open(archive()).unwrap();
    let after_vault = Vault::open(after()).unwrap();
    let old_kit = read(&before(), "notes/qrp/qrp-kit.md");

    // Tuner (rule 2.2): the same but for `modified` and `pinned`.
    let unstamped = |text: &str| {
        let text = front_matter::set(text, "modified", "x");
        front_matter::with_pinned(&text, false)
    };
    let (ours, theirs) = (
        read(&before(), "notes/radio/tuner.md"),
        read(&archive(), "notes/radio/tuner.md"),
    );
    assert_ne!(ours, theirs);
    assert_eq!(unstamped(&ours), unstamped(&theirs));

    // QRP kit (rule 2.4): the vault's version is in the archive's history.
    assert_eq!(
        archive_vault
            .read_snapshot(C, "20261105T183000Z.md.zst")
            .unwrap(),
        old_kit
    );
    // After: the archive's text, and the version it replaced in the history.
    assert_eq!(
        read(&after(), "notes/qrp/qrp-kit.md"),
        read(&archive(), "notes/radio/qrp-kit.md")
    );
    assert_eq!(
        after_vault
            .read_snapshot(C, "20261208T091500Z.md.zst")
            .unwrap(),
        old_kit
    );

    // Logbook (rule 2.5): the archive's version is in the vault's history.
    assert_eq!(
        Vault::open(before())
            .unwrap()
            .read_snapshot(D, "20261110T200000Z.md.zst")
            .unwrap(),
        read(&archive(), "notes/radio/logbook.md")
    );
    assert_eq!(
        read(&after(), "notes/radio/logbook.md"),
        read(&before(), "notes/radio/logbook.md")
    );

    // Contest (rule 2.6): both kept, the archive's beside the vault's.
    assert_eq!(
        read(&after(), "notes/radio/contest-2.md"),
        read(&archive(), "notes/radio/contest.md")
    );
    assert_eq!(
        read(&after(), "notes/radio/contest.md"),
        read(&before(), "notes/radio/contest.md")
    );

    // Antenna (rule 6): its snapshot is copied.
    assert_eq!(
        after_vault
            .read_snapshot(A, "20261102T170000Z.md.zst")
            .unwrap(),
        archive_vault
            .read_snapshot(A, "20261102T170000Z.md.zst")
            .unwrap()
    );
}

/// §13.3 rule 7: attachments are named by their content; the one whose
/// content does not match its name is not copied.
#[test]
fn attachments_are_copied_only_when_their_content_matches_their_name() {
    let check = |root: &Path| -> Vec<(String, bool)> {
        files(root)
            .into_iter()
            .filter(|(rel, _)| {
                rel.starts_with("attachments/")
                    && !Path::new(rel)
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("yaml"))
            })
            .map(|(rel, bytes)| {
                let stem = rel.rsplit('/').next().unwrap().split('.').next().unwrap();
                let matches = stem == sha256_hex(&bytes);
                (rel, matches)
            })
            .collect()
    };
    let archived = check(&archive());
    assert_eq!(archived.len(), 2);
    assert_eq!(archived.iter().filter(|(_, ok)| !ok).count(), 1);
    let copied = check(&after());
    assert_eq!(copied.len(), 1);
    assert!(copied.iter().all(|(_, ok)| *ok));
}

/// §13.3 rule 8: a folder whose id the vault has is skipped, the others
/// added at the end, a taken name numbered; written as the app writes it.
#[test]
fn smart_folders_are_merged() {
    let text = read(&after(), ".notesapp/smart-folders.yaml");
    let folders = SmartFolders::parse(&text).unwrap();
    let mut names: Vec<_> = folders.list().into_iter().map(|f| f.name).collect();
    names.sort();
    assert_eq!(names, ["Contests", "Contests 2", "QRP", "Radio"]);
    // The file keeps the vault's folders first, then the added ones.
    let order: Vec<_> = text
        .lines()
        .filter_map(|line| line.trim().strip_prefix("name: "))
        .collect();
    assert_eq!(order, ["Radio", "Contests", "QRP", "Contests 2"]);
    assert_eq!(folders.to_yaml(), text);
}

/// §13.3 rules 2, 4, 5 and 9: the expected import log names every note the
/// import wrote, with the hash of the file as written.
#[test]
fn the_import_log_agrees_with_the_vault_after() {
    let dir = after().join(".notesapp/import-log");
    let mut logs: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(logs.len(), 1);
    let log = ImportLog::parse(&fs::read_to_string(logs.remove(0)).unwrap()).unwrap();
    assert_eq!(log.source(), "schnipsle-archive");
    assert!(log.tags().is_empty());
    let entries = log.entries();
    assert_eq!(entries.len(), 6);
    for entry in &entries {
        let in_trash = after().join(format!(".notesapp/trash/{}.md", entry.id));
        let file = if in_trash.exists() {
            in_trash
        } else {
            after().join(&entry.path)
        };
        let bytes = fs::read(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        assert_eq!(sha256_hex(&bytes), entry.hash, "{}", entry.path);
        if entry.source_id.starts_with("path:") {
            // Rule 4: a note without `id` got one, and nothing else changed.
            let text = String::from_utf8(bytes).unwrap();
            assert_eq!(
                front_matter::get(&text, "id").as_deref(),
                Some(entry.id.as_str())
            );
            assert_eq!(
                front_matter::body(&text),
                read(&archive(), &format!("notes/{}", &entry.source_id[5..]))
            );
        } else {
            assert_eq!(entry.source_id, entry.id);
        }
        if entry.action == LogAction::Updated {
            let replaced = entry.replaced.as_deref().unwrap();
            assert!(
                after()
                    .join(format!(".notesapp/history/{}/{replaced}.md.zst", entry.id))
                    .exists()
            );
        }
    }
}

/// §13.3 rule 11: a file outside `notes/`, `attachments/` and `.notesapp/`,
/// such as a whole-vault archive holds, is skipped, not imported.
#[test]
fn a_file_outside_the_vault_folders_is_not_imported() {
    let outside = |root: &Path| -> Vec<String> {
        files(root)
            .into_keys()
            .filter(|rel| {
                !["notes/", "attachments/", ".notesapp/"]
                    .iter()
                    .any(|dir| rel.starts_with(dir))
            })
            .collect()
    };
    assert_eq!(outside(&archive()), ["README.txt"]);
    assert!(outside(&before()).is_empty());
    assert!(outside(&after()).is_empty());
}

/// §13.3 rule 11: the unsafe zip has an entry that leaves its folder.
#[test]
fn the_unsafe_zip_has_an_entry_outside_its_folder() {
    let file = fs::File::open(fixtures().join("unsafe.zip")).unwrap();
    let zip = zip::ZipArchive::new(file).unwrap();
    assert!(
        zip.file_names()
            .any(|name| name.unwrap().split('/').any(|part| part == ".."))
    );
}
