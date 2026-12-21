// SPDX-License-Identifier: Apache-2.0
//! The Yojimbo adapter (ADR-0067) on the made-up library in
//! `tests/fixtures/import/yojimbo/` (see the README there): the store is
//! made from `schema.sql` and `library.sql` in a temporary folder, with the
//! files of `library/` beside it. The dry-run report, the notes, the
//! attachments with their text files and the import log are compared with
//! `expected/`. Run with `SCHNIPSLE_BLESS=1` to write `expected/` from the
//! current output after a deliberate change.

mod support;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use schnipsle_import::yojimbo::{self, Helpers, NoHelpers, Options};
use schnipsle_import::{ImportError, PlannedAction, apply, plan};
use support::{TestEnv, check, empty_vault, files, output};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/import/yojimbo")
}

/// Yojimbo's folder with the library made from the fixture, after `change`
/// ran on its database.
fn library(change: &str) -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    let store = home
        .path()
        .join("Yojimbo/Database.bbyojimbostorage/Contents/Database");
    fs::create_dir_all(store.join(".Database_SUPPORT/_EXTERNAL_DATA")).unwrap();
    let db = Connection::open(store.join("Database.sqlite")).unwrap();
    db.execute_batch(&fs::read_to_string(fixture().join("schema.sql")).unwrap())
        .unwrap();
    db.execute_batch(&fs::read_to_string(fixture().join("library.sql")).unwrap())
        .unwrap();
    db.execute_batch(change).unwrap();
    for (name, bytes) in files(&fixture().join("library/_EXTERNAL_DATA")) {
        fs::write(
            store.join(".Database_SUPPORT/_EXTERNAL_DATA").join(name),
            bytes,
        )
        .unwrap();
    }
    home
}

/// Stands in for macOS: a note's archive gives fixed HTML, and a web
/// archive a fixed PDF.
struct Fake;

impl Helpers for Fake {
    fn note_html(&self, _archive: &[u8]) -> io::Result<String> {
        Ok(
            "<p>Coax, <b>connectors</b> and <a href=\"https://example.org/solder\">solder</a>.\
            </p><ul><li>RG-58</li><li>PL-259</li></ul>"
                .to_owned(),
        )
    }

    fn web_archive_pdf(
        &self,
        archive: &[u8],
        addresses: &[String],
        title: &str,
    ) -> io::Result<Vec<u8>> {
        assert!(archive.starts_with(b"bplist00"));
        assert_eq!(addresses, ["https://example.org/rig.html"]);
        assert_eq!(title, "QRP rig");
        fs::read(fixture().join("web-archive.pdf"))
    }
}

/// The run's output as for the other adapters, plus each text file beside
/// an attachment under `texts/`.
fn with_texts(
    vault_dir: &Path,
    outcome: &schnipsle_import::Outcome,
) -> std::collections::BTreeMap<String, Vec<u8>> {
    let mut out = output(vault_dir, outcome);
    for (path, bytes) in files(&vault_dir.join("attachments")) {
        if Path::new(&path).extension().is_some_and(|e| e == "txt") {
            out.insert(format!("texts/{path}"), bytes);
        }
    }
    out
}

#[test]
fn sample_library() {
    let home = library("");
    let (vault_dir, vault) = empty_vault();
    let env = TestEnv::new();
    let batch = yojimbo::read(&home.path().join("Yojimbo"), &Options::default(), &Fake).unwrap();
    let outcome = apply(&vault, plan(&vault, &batch, &env).unwrap(), &env).unwrap();
    assert_eq!(outcome.written.len(), 9);
    check(&fixture(), &with_texts(vault_dir.path(), &outcome));
}

#[test]
fn the_library_itself_can_be_chosen() {
    let home = library("");
    let library = home.path().join("Yojimbo/Database.bbyojimbostorage");
    let batch = yojimbo::read(&library, &Options::default(), &Fake).unwrap();
    assert_eq!(batch.notes.len(), 9);
    let err = yojimbo::read(home.path(), &Options::default(), &Fake).unwrap_err();
    assert!(
        err.to_string().contains("holds no Yojimbo library"),
        "{err}"
    );
}

#[test]
fn another_model_is_refused() {
    // The metadata of a later model, as a binary property list.
    let home = library(
        "UPDATE Z_METADATA SET Z_PLIST = X'62706C6973743030D101025F101E4E5353746F72654D6F64\
         656C56657273696F6E4964656E74696669657273A1035E596F6A696D626F446174612D7638080B2C2E\
         000000000000010100000000000000040000000000000000000000000000003D';",
    );
    let err = yojimbo::read(&home.path().join("Yojimbo"), &Options::default(), &Fake).unwrap_err();
    let ImportError::Source(why) = err else {
        panic!("{err}")
    };
    assert!(why.contains("has the data model YojimboData-v8"), "{why}");
    assert!(why.contains("only libraries of Yojimbo 4.7"), "{why}");
    let home = library("ALTER TABLE ZITEM DROP COLUMN ZCOMMENTS;");
    let err = yojimbo::read(&home.path().join("Yojimbo"), &Options::default(), &Fake).unwrap_err();
    assert!(err.to_string().contains("has no ZITEM.ZCOMMENTS"), "{err}");
}

#[test]
fn kinds_can_be_left_out_and_numbers_without_a_prefix() {
    let home = library("");
    let mut options = Options::default();
    options.kinds.bookmarks = false;
    options.kinds.web_archives = false;
    options.number_prefix = String::new();
    let batch = yojimbo::read(&home.path().join("Yojimbo"), &options, &Fake).unwrap();
    let titles: Vec<&str> = batch.notes.iter().map(|n| n.title.as_str()).collect();
    assert!(!titles.contains(&"Club website"), "{titles:?}");
    assert!(!titles.contains(&"QRP rig"), "{titles:?}");
    let messages: Vec<&str> = batch.notices.iter().map(|n| n.message.as_str()).collect();
    assert!(
        messages.contains(&"Yojimbo's bookmarks (1) are not imported, as chosen."),
        "{messages:?}"
    );
    assert!(
        messages.contains(&"Yojimbo's web archives (2) are not imported, as chosen."),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|m| m.starts_with("The Yojimbo tag “2019” gives no tag")),
        "{messages:?}"
    );
    let invoice = batch
        .notes
        .iter()
        .find(|n| n.title == "Invoice 2019-117")
        .unwrap();
    assert!(invoice.tag_levels.is_empty(), "{:?}", invoice.tag_levels);
}

#[test]
fn without_helpers_notes_are_plain_and_web_archives_alone() {
    let home = library("");
    let batch = yojimbo::read(
        &home.path().join("Yojimbo"),
        &Options::default(),
        &NoHelpers,
    )
    .unwrap();
    let note = batch
        .notes
        .iter()
        .find(|n| n.title == "Shopping list")
        .unwrap();
    assert!(
        note.body
            .contains("Shopping list: coax, connectors, solder."),
        "{}",
        note.body
    );
    let rig = batch.notes.iter().find(|n| n.title == "QRP rig").unwrap();
    assert_eq!(rig.attachments.len(), 1);
    assert_eq!(rig.attachments[0].file_name, "QRP rig.webarchive");
    let messages: Vec<&str> = batch
        .notices
        .iter()
        .filter(|n| n.title.as_deref() == Some("QRP rig"))
        .map(|n| n.message.as_str())
        .collect();
    assert_eq!(messages.len(), 1);
    assert!(messages[0].starts_with("No PDF could be made of its web archive"));
}

#[test]
fn a_second_import_of_the_same_library_changes_nothing() {
    let home = library("");
    let (_vault_dir, vault) = empty_vault();
    let env = TestEnv::new();
    let read = || yojimbo::read(&home.path().join("Yojimbo"), &Options::default(), &Fake).unwrap();
    apply(&vault, plan(&vault, &read(), &env).unwrap(), &env).unwrap();
    let again = plan(&vault, &read(), &env).unwrap();
    assert!(
        again.items.iter().all(|i| i.action == PlannedAction::Skip),
        "{:#?}",
        again.items
    );
}

#[test]
fn a_file_changed_after_the_dry_run_is_not_written() {
    let home = library("");
    let (vault_dir, vault) = empty_vault();
    let env = TestEnv::new();
    let batch = yojimbo::read(&home.path().join("Yojimbo"), &Options::default(), &Fake).unwrap();
    let planned = plan(&vault, &batch, &env).unwrap();
    let external = home.path().join(
        "Yojimbo/Database.bbyojimbostorage/Contents/Database/.Database_SUPPORT/_EXTERNAL_DATA/\
         7E0C4A52-1D2B-4C3E-9F10-2B5A1C6D7E81",
    );
    fs::write(&external, b"%PDF-1.4 changed").unwrap();
    let outcome = apply(&vault, planned, &env).unwrap();
    let tuner = outcome
        .plan
        .items
        .iter()
        .find(|i| i.title == "Antenna tuner manual")
        .unwrap();
    assert_eq!(tuner.action, PlannedAction::Skip);
    assert!(
        tuner
            .problems
            .iter()
            .any(|p| p.contains("changed after the dry run")),
        "{:?}",
        tuner.problems
    );
    assert!(
        !fs::read_dir(vault_dir.path().join("notes/Yojimbo"))
            .unwrap()
            .any(|e| e.unwrap().file_name() == "Antenna tuner manual.md")
    );
}
