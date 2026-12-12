// SPDX-License-Identifier: Apache-2.0
//! The Schnipsle archive's export (ADR-0061, format.md §13.1 and §13.2): what
//! goes in, byte for byte, and what an archive never does.

use std::fs;
use std::io::{Cursor, Read as _};
use std::path::{Path, PathBuf};

use schnipsle_core::archive::{Chosen, Manifest};
use schnipsle_core::layout::VaultIdentity;
use schnipsle_core::vault::{Vault, VaultError};
use schnipsle_export::{ArchiveInput, ProblemKind, plan_archive, write_archive};
use zip::ZipArchive;

const APP: &str = "Schnipsle 0.9.3";

/// A note not valid UTF-8, with Windows line ends: copied as it is.
const ODD_NOTE: &[u8] = b"---\r\nid: 01KC0NTE00000000000000000B\r\n---\r\n# Tuner\r\n\xFF\r\n";

/// A picture, compressed already.
const PICTURE: &[u8] = &[137, 80, 78, 71, 13, 10, 26, 10, 0, 0];

/// A vault with notes, attachments, history, trash and the vault's own files.
fn vault() -> (tempfile::TempDir, Vault) {
    let place = tempfile::tempdir().unwrap();
    let root = place.path().join("Field Notes");
    fs::create_dir(&root).unwrap();
    let vault = Vault::create(&root).unwrap();
    let write = |path: &str, bytes: &[u8]| {
        let file = root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    };
    write(
        "notes/radio/antenna.md",
        b"---\nid: 01KC0NTE00000000000000000A\n---\n# Antenna\n\n\
          ![Kit](../../attachments/ab/ab01.png) and [plan](../../attachments/cd/cd02.pdf).\n\
          See [the tuner](tuner.md), [[Logbook]], [[Antenna]], [[Nowhere]] and \
          [the photo](photo.jpg); [web](https://example.org) and [missing](../../attachments/ef/gone.png).\n",
    );
    write("notes/radio/tuner.md", ODD_NOTE);
    write("notes/radio/photo.jpg", PICTURE);
    write("notes/logbook.md", b"# Logbook\n\nQSOs.\n");
    write("attachments/ab/ab01.png", PICTURE);
    write("attachments/ab/ab01.png.yaml", b"name: kit.png\n");
    write("attachments/cd/cd02.pdf", b"%PDF-1.4\n");
    write("attachments/cd/cd02.pdf.txt", b"The plan"); // its text (ADR-0063)
    write(
        "attachments/99/9901.txt",
        b"only an old version links to me\n",
    );
    write("attachments/77/7701.txt", b"no note links to me\n");
    write(
        ".notesapp/history/01KC0NTE00000000000000000A/20261102T170000Z.md.zst",
        &zstd("# Antenna\n\n[old](../../attachments/99/9901.txt)\n"),
    );
    write(
        ".notesapp/history/01KC0NTE00000000000000000B/20261103T170000Z.md.zst",
        &zstd("# Tuner\n"),
    );
    write(
        ".notesapp/trash/01KC0NTE00000000000000000J.md",
        b"# Old rig\n",
    );
    write(
        ".notesapp/trash/01KC0NTE00000000000000000J.yaml",
        b"deleted: 2026-12-01T10:00:00Z\noriginal_path: notes/old-rig.md\n",
    );
    write(".notesapp/settings.yaml", b"history_keep_all_days: 7\n");
    write(".notesapp/smart-folders.yaml", b"folders: []\n");
    write(
        ".notesapp/import-log/01KC0RN0000000000000000009.yaml",
        b"format: 1\n",
    );
    write(".notesapp/archive.yaml", b"format: 1\n"); // unpacked from an archive once
    write(".notesapp/.DS_Store", b"hidden");
    write(".DS_Store", b"hidden");
    write("notes/.obsidian/config", b"hidden");
    write("README.txt", b"unknown, but the vault's\n");
    (place, vault)
}

/// `text` compressed as a snapshot (format.md §7): a zstd frame of raw blocks,
/// which `ruzstd` reads; the exporter copies it without looking inside.
fn zstd(text: &str) -> Vec<u8> {
    let mut out = vec![0x28, 0xB5, 0x2F, 0xFD];
    let len = u32::try_from(text.len()).unwrap();
    // Single segment, content size in 4 bytes.
    out.push(0b1010_0000);
    out.extend_from_slice(&len.to_le_bytes());
    // One raw block, the last: header = size << 3 | type 0 << 1 | last 1.
    let header = (len << 3) | 1;
    out.extend_from_slice(&header.to_le_bytes()[..3]);
    out.extend_from_slice(text.as_bytes());
    out
}

fn whole(history: bool, trash: bool) -> ArchiveInput {
    ArchiveInput {
        chosen: Chosen::Vault,
        name: None,
        notes: Vec::new(),
        history,
        trash,
    }
}

fn notes(paths: &[&str], history: bool) -> ArchiveInput {
    ArchiveInput {
        chosen: Chosen::Tag,
        name: Some("radio".to_owned()),
        notes: paths.iter().map(|&p| p.to_owned()).collect(),
        history,
        trash: true, // only for the whole vault
    }
}

/// Plans and writes the archive of `input` next to the vault, as `name`.
fn archive(
    vault: &Vault,
    input: &ArchiveInput,
    name: &str,
) -> (PathBuf, schnipsle_export::ArchiveReport) {
    let to = vault.root().parent().unwrap().join(name);
    let plan = plan_archive(vault, input).unwrap();
    assert!(plan.not_downloaded().is_empty());
    let mut calls = Vec::new();
    let report = write_archive(vault, input, &plan, &to, APP, &mut |done, total| {
        calls.push((done, total));
    })
    .unwrap();
    let last = calls.last().copied().unwrap();
    assert_eq!(last.0, last.1, "the progress ends at all bytes");
    (to, report)
}

fn entries(zip: &Path) -> Vec<String> {
    let mut archive = ZipArchive::new(fs::File::open(zip).unwrap()).unwrap();
    (0..archive.len())
        .map(|i| archive.by_index(i).unwrap().name().unwrap().into_owned())
        .collect()
}

fn entry(zip: &Path, name: &str) -> Vec<u8> {
    let mut archive = ZipArchive::new(Cursor::new(fs::read(zip).unwrap())).unwrap();
    let mut file = archive.by_name(name).unwrap();
    let mut out = Vec::new();
    file.read_to_end(&mut out).unwrap();
    out
}

fn text(zip: &Path, name: &str) -> String {
    String::from_utf8(entry(zip, name)).unwrap()
}

/// The entry names below the archive's folder.
fn inside(zip: &Path, folder: &str) -> Vec<String> {
    entries(zip)
        .into_iter()
        .map(|e| e.strip_prefix(&format!("{folder}/")).unwrap().to_owned())
        .collect()
}

#[test]
fn a_whole_vault_archive_holds_every_file_but_hidden_ones() {
    let (_place, vault) = vault();
    let (zip, report) = archive(&vault, &whole(true, true), "Field Notes 2026-12-08.zip");
    assert_eq!(
        inside(&zip, "Field Notes 2026-12-08"),
        [
            ".notesapp/vault.yaml",
            ".notesapp/archive.yaml",
            ".notesapp/history/01KC0NTE00000000000000000A/20261102T170000Z.md.zst",
            ".notesapp/history/01KC0NTE00000000000000000B/20261103T170000Z.md.zst",
            ".notesapp/import-log/01KC0RN0000000000000000009.yaml",
            ".notesapp/settings.yaml",
            ".notesapp/smart-folders.yaml",
            ".notesapp/trash/01KC0NTE00000000000000000J.md",
            ".notesapp/trash/01KC0NTE00000000000000000J.yaml",
            "README.txt",
            "attachments/77/7701.txt",
            "attachments/99/9901.txt",
            "attachments/ab/ab01.png",
            "attachments/ab/ab01.png.yaml",
            "attachments/cd/cd02.pdf",
            "attachments/cd/cd02.pdf.txt",
            "notes/logbook.md",
            "notes/radio/antenna.md",
            "notes/radio/photo.jpg",
            "notes/radio/tuner.md",
        ]
    );
    assert_eq!(report.notes, 3);
    assert_eq!(report.files, 20);
    assert_eq!(report.bytes, fs::metadata(&zip).unwrap().len());
    assert!(report.problems.is_empty() && report.left_out.is_empty());

    // Byte for byte.
    let folder = "Field Notes 2026-12-08";
    for path in [
        "notes/radio/tuner.md",
        "attachments/ab/ab01.png",
        ".notesapp/history/01KC0NTE00000000000000000A/20261102T170000Z.md.zst",
        ".notesapp/settings.yaml",
    ] {
        assert_eq!(
            entry(&zip, &format!("{folder}/{path}")),
            fs::read(vault.root().join(path)).unwrap(),
            "{path}"
        );
    }

    // A new vault id, so the unpacked archive is never taken for the vault.
    let identity =
        VaultIdentity::parse(&text(&zip, &format!("{folder}/.notesapp/vault.yaml"))).unwrap();
    let source = vault.identity().unwrap();
    assert_ne!(identity.id, source.id);
    assert_eq!(identity.name.as_deref(), Some("Field Notes"));

    let manifest =
        Manifest::parse(&text(&zip, &format!("{folder}/.notesapp/archive.yaml"))).unwrap();
    assert_eq!(manifest.vault_id, source.id);
    assert_eq!(manifest.vault_name.as_deref(), Some("Field Notes"));
    assert_eq!(manifest.app.as_deref(), Some(APP));
    assert_eq!(manifest.chosen, Some(Chosen::Vault));
    assert_eq!(manifest.name, None);
    assert_eq!(
        (manifest.history, manifest.trash, manifest.notes),
        (Some(true), Some(true), Some(3))
    );
}

#[test]
fn the_switches_leave_out_the_history_and_the_trash() {
    let (_place, vault) = vault();
    let (zip, report) = archive(&vault, &whole(false, false), "Backup.zip");
    let names = inside(&zip, "Backup");
    assert!(
        names
            .iter()
            .all(|n| !n.starts_with(".notesapp/history") && !n.starts_with(".notesapp/trash")),
        "{names:?}"
    );
    assert!(names.contains(&".notesapp/settings.yaml".to_owned()));
    assert_eq!(report.files, 16);
    let manifest = Manifest::parse(&text(&zip, "Backup/.notesapp/archive.yaml")).unwrap();
    assert_eq!(
        (manifest.history, manifest.trash),
        (Some(false), Some(false))
    );
}

#[test]
fn chosen_notes_bring_the_attachments_they_link_to() {
    let (_place, vault) = vault();
    let input = notes(&["radio/antenna.md", "radio/tuner.md"], false);
    let (zip, report) = archive(&vault, &input, "radio 2026-12-08.zip");
    assert_eq!(
        inside(&zip, "radio 2026-12-08"),
        [
            ".notesapp/vault.yaml",
            ".notesapp/archive.yaml",
            "attachments/ab/ab01.png",
            "attachments/ab/ab01.png.yaml",
            "attachments/cd/cd02.pdf",
            "attachments/cd/cd02.pdf.txt",
            "notes/radio/antenna.md",
            "notes/radio/tuner.md",
        ]
    );
    assert_eq!(
        entry(&zip, "radio 2026-12-08/notes/radio/tuner.md"),
        ODD_NOTE
    );
    assert_eq!(report.notes, 2);
    // Links to what the archive does not hold stay as written, and are named.
    let problems: Vec<(&str, ProblemKind, &str)> = report
        .problems
        .iter()
        .map(|p| (p.title.as_str(), p.kind, p.target.as_str()))
        .collect();
    assert_eq!(
        problems,
        [
            ("Antenna", ProblemKind::NoteNotExported, "Logbook"),
            ("Antenna", ProblemKind::NoteNotExported, "Nowhere"),
            ("Antenna", ProblemKind::AttachmentNotIncluded, "photo.jpg"),
        ]
    );
    let manifest = Manifest::parse(&text(&zip, "radio 2026-12-08/.notesapp/archive.yaml")).unwrap();
    assert_eq!(manifest.chosen, Some(Chosen::Tag));
    assert_eq!(manifest.name.as_deref(), Some("radio"));
    assert_eq!(
        (manifest.history, manifest.trash, manifest.notes),
        (Some(false), Some(false), Some(2))
    );
}

#[test]
fn with_history_the_snapshots_and_what_they_link_to_come_along() {
    let (_place, vault) = vault();
    let input = notes(&["radio/antenna.md"], true);
    let (zip, _) = archive(&vault, &input, "Antenna.zip");
    let names = inside(&zip, "Antenna");
    assert!(names.contains(
        &".notesapp/history/01KC0NTE00000000000000000A/20261102T170000Z.md.zst".to_owned()
    ));
    assert!(
        names.contains(&"attachments/99/9901.txt".to_owned()),
        "linked from a snapshot only"
    );
    assert!(
        !names
            .iter()
            .any(|n| n.contains("01KC0NTE00000000000000000B")),
        "another note's history"
    );
    assert!(!names.contains(&"attachments/77/7701.txt".to_owned()));
}

#[test]
fn a_link_to_a_note_of_the_archive_is_no_problem() {
    let (_place, vault) = vault();
    let input = notes(&["radio/antenna.md", "radio/tuner.md", "logbook.md"], false);
    let (_, report) = archive(&vault, &input, "All.zip");
    let targets: Vec<&str> = report.problems.iter().map(|p| p.target.as_str()).collect();
    assert_eq!(targets, ["Nowhere", "photo.jpg"]);
}

#[test]
fn files_only_in_icloud_are_named_and_stop_the_export() {
    let (_place, vault) = vault();
    let root = vault.root().to_owned();
    fs::rename(
        root.join("notes/logbook.md"),
        root.join("notes/.logbook.md.icloud"),
    )
    .unwrap();
    fs::rename(
        root.join("attachments/cd/cd02.pdf"),
        root.join("attachments/cd/.cd02.pdf.icloud"),
    )
    .unwrap();
    fs::rename(
        root.join(".notesapp/history/01KC0NTE00000000000000000A/20261102T170000Z.md.zst"),
        root.join(".notesapp/history/01KC0NTE00000000000000000A/.20261102T170000Z.md.zst.icloud"),
    )
    .unwrap();

    let plan = plan_archive(&vault, &whole(true, false)).unwrap();
    assert_eq!(
        plan.not_downloaded(),
        [
            ".notesapp/history/01KC0NTE00000000000000000A/20261102T170000Z.md.zst",
            "attachments/cd/cd02.pdf",
            "notes/logbook.md",
        ]
    );
    let to = root.parent().unwrap().join("Backup.zip");
    let refused = write_archive(&vault, &whole(true, false), &plan, &to, APP, &mut |_, _| {});
    assert!(matches!(refused, Err(VaultError::NotDownloaded(_))));
    assert!(!to.exists());

    let plan = plan_archive(&vault, &notes(&["radio/antenna.md", "logbook.md"], true)).unwrap();
    assert_eq!(
        plan.not_downloaded(),
        [
            ".notesapp/history/01KC0NTE00000000000000000A/20261102T170000Z.md.zst",
            "attachments/cd/cd02.pdf",
            "notes/logbook.md",
        ]
    );
    assert_eq!(plan.notes(), 1, "the note not downloaded is not read yet");
}

#[test]
fn a_file_gone_meanwhile_stops_the_export_and_leaves_nothing_behind() {
    let (place, vault) = vault();
    let input = whole(false, false);
    let plan = plan_archive(&vault, &input).unwrap();
    fs::remove_file(vault.root().join("attachments/77/7701.txt")).unwrap();
    let to = place.path().join("Backup.zip");
    fs::write(&to, b"an earlier backup").unwrap();
    assert!(write_archive(&vault, &input, &plan, &to, APP, &mut |_, _| {}).is_err());
    assert_eq!(fs::read(&to).unwrap(), b"an earlier backup");
    let names: Vec<_> = fs::read_dir(place.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 2, "no temporary file stays: {names:?}");
}

#[test]
fn an_archive_replaces_the_file_chosen_and_never_goes_into_the_vault() {
    let (place, vault) = vault();
    let input = notes(&["logbook.md"], false);
    let to = place.path().join("Logbook.zip");
    fs::write(&to, b"old").unwrap();
    let (zip, _) = archive(&vault, &input, "Logbook.zip");
    assert_eq!(zip, to);
    assert_eq!(inside(&zip, "Logbook").len(), 3);

    let plan = plan_archive(&vault, &input).unwrap();
    for inside_vault in [
        vault.root().join("Logbook.zip"),
        vault.root().join("notes/Logbook.zip"),
    ] {
        let refused = write_archive(&vault, &input, &plan, &inside_vault, APP, &mut |_, _| {});
        assert!(
            refused
                .unwrap_err()
                .to_string()
                .contains("inside the vault")
        );
        assert!(!inside_vault.exists());
    }
}

#[cfg(unix)]
#[test]
fn symbolic_links_are_left_out_and_named() {
    let (_place, vault) = vault();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("secret.txt"), "secret").unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("secret.txt"),
        vault.root().join("notes/secret.md"),
    )
    .unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("secret.txt"),
        vault.root().join("attachments/ab/link.png"),
    )
    .unwrap();
    let (zip, report) = archive(&vault, &whole(false, false), "Backup.zip");
    assert_eq!(
        report.left_out,
        ["attachments/ab/link.png", "notes/secret.md"]
    );
    assert!(
        !entries(&zip)
            .iter()
            .any(|e| e.contains("secret") || e.contains("link.png"))
    );
}

#[test]
fn a_chosen_note_that_is_not_there_stops_the_plan() {
    let (_place, vault) = vault();
    assert!(plan_archive(&vault, &notes(&["gone.md"], false)).is_err());
    assert!(matches!(
        plan_archive(&vault, &notes(&["../x.md"], false)),
        Err(VaultError::InvalidPath(_))
    ));
}

/// The fixture archive, unpacked, is a vault; its whole-vault archive holds the
/// same files, but for a new `vault.yaml` and manifest.
#[test]
fn the_archive_of_the_fixture_archive_holds_its_files() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/format/13-archive/archive/Field Notes 2026-12-08");
    let place = tempfile::tempdir().unwrap();
    let copy = place.path().join("Field Notes");
    copy_tree(&fixture, &copy);
    let vault = Vault::open(&copy).unwrap();
    let (zip, report) = archive(&vault, &whole(true, true), "Field Notes 2026-12-09.zip");
    let mut expected = Vec::new();
    list(&fixture, "", &mut expected);
    let mut found = inside(&zip, "Field Notes 2026-12-09");
    found.retain(|n| n != ".notesapp/vault.yaml" && n != ".notesapp/archive.yaml");
    expected.retain(|n| n != ".notesapp/vault.yaml" && n != ".notesapp/archive.yaml");
    expected.sort();
    assert_eq!(found, expected);
    for path in &found {
        assert_eq!(
            entry(&zip, &format!("Field Notes 2026-12-09/{path}")),
            fs::read(fixture.join(path)).unwrap(),
            "{path}"
        );
    }
    assert_eq!(report.notes, 8);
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

fn list(dir: &Path, prefix: &str, out: &mut Vec<String>) {
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let path = format!("{prefix}{}", entry.file_name().to_string_lossy());
        if entry.file_type().unwrap().is_dir() {
            list(&entry.path(), &format!("{path}/"), out);
        } else {
            out.push(path);
        }
    }
}

#[test]
fn names_keep_their_letters() {
    let (_place, vault) = vault();
    fs::write(vault.root().join("notes/Grüße an Jürgen.md"), "# Grüße\n").unwrap();
    let input = notes(&["Grüße an Jürgen.md"], false);
    let (zip, _) = archive(&vault, &input, "Grüße 2026-12-08.zip");
    assert_eq!(
        inside(&zip, "Grüße 2026-12-08"),
        [
            ".notesapp/vault.yaml",
            ".notesapp/archive.yaml",
            "notes/Grüße an Jürgen.md"
        ]
    );
    // The language encoding flag (bit 11) says the names are UTF-8.
    let bytes = fs::read(&zip).unwrap();
    let flags = |at: usize| u16::from_le_bytes([bytes[at + 6], bytes[at + 7]]);
    let headers: Vec<usize> = bytes
        .windows(4)
        .enumerate()
        .filter(|(_, w)| *w == [0x50, 0x4B, 0x03, 0x04])
        .map(|(i, _)| i)
        .collect();
    assert_eq!(headers.len(), 3);
    assert!(headers.iter().all(|&at| flags(at) & 0x0800 != 0));
}

/// N-01: unpacked, an archive is a vault with the notes of the vault it came from.
#[test]
fn an_unpacked_archive_opens_as_a_vault() {
    let (place, vault) = vault();
    let (zip, _) = archive(&vault, &whole(true, true), "Field Notes 2026-12-08.zip");
    let unpacked = place.path().join("unpacked");
    ZipArchive::new(fs::File::open(&zip).unwrap())
        .unwrap()
        .extract(&unpacked)
        .unwrap();
    let copy = Vault::open(unpacked.join("Field Notes 2026-12-08")).unwrap();
    assert!(copy.read_only().is_none());
    let mut paths: Vec<String> = copy
        .list_notes()
        .unwrap()
        .into_iter()
        .map(|n| n.path)
        .collect();
    paths.sort();
    assert_eq!(paths, ["logbook.md", "radio/antenna.md", "radio/tuner.md"]);
    assert_eq!(copy.list_trash().unwrap().len(), 1);
    assert_eq!(
        copy.snapshots("01KC0NTE00000000000000000A").unwrap().len(),
        1
    );
    assert_ne!(copy.identity().unwrap().id, vault.identity().unwrap().id);
}
