// SPDX-License-Identifier: Apache-2.0
//! Undoing import runs (format.md §12.4) on the two exports in
//! `tests/fixtures/import/pipeline/reimport/`: the first adds notes A to F,
//! the second updates A and adds E.

#[allow(dead_code)] // only the environment and the empty vault are used here
mod support;

use std::fs;
use std::path::{Path, PathBuf};

use schnipsle_core::{Vault, VaultError, front_matter};
use schnipsle_import::{
    Batch, ImportError, Outcome, PlannedAction, SkipReason, UndoAction, apply, apply_with_progress,
    plan, plan_undo, runs, undo,
};
use support::{TestEnv, empty_vault};

fn batch(file: &str) -> Batch {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/import/pipeline/reimport");
    serde_json::from_str(&fs::read_to_string(dir.join(file)).unwrap()).unwrap()
}

fn import(vault: &Vault, file: &str, env: &TestEnv) -> Outcome {
    apply(vault, plan(vault, &batch(file), env).unwrap(), env).unwrap()
}

/// The first import, B edited and F deleted here, then the second import a
/// day later: as in the pipeline's re-import test.
struct Imported {
    dir: tempfile::TempDir,
    vault: Vault,
    env: TestEnv,
    first: Outcome,
    second: Outcome,
}

impl Imported {
    fn new() -> Self {
        let (dir, vault) = empty_vault();
        let env = TestEnv::new();
        let first = import(&vault, "first.json", &env);
        let b = vault.read_note(&path_of(&first, "Note B")).unwrap();
        vault
            .replace_note_as_is(&b.path, &format!("{}Edited here.\n", b.text), &b.hash)
            .unwrap();
        fs::remove_file(vault.note_file(&path_of(&first, "Note F")).unwrap()).unwrap();
        env.now_ms.set(env.now_ms.get() + 86_400_000);
        let second = import(&vault, "second.json", &env);
        Self {
            dir,
            vault,
            env,
            first,
            second,
        }
    }

    fn path_of(&self, title: &str) -> String {
        path_of(&self.first, title)
    }
}

fn path_of(outcome: &Outcome, title: &str) -> String {
    let item = outcome
        .plan
        .items
        .iter()
        .find(|i| i.title == title)
        .unwrap();
    item.path.clone().unwrap()
}

fn run_id(outcome: &Outcome) -> String {
    outcome.run_id.clone().unwrap()
}

fn actions(undo: &schnipsle_import::Undo) -> Vec<(String, UndoAction)> {
    undo.items
        .iter()
        .map(|i| (i.title.clone(), i.action))
        .collect()
}

#[test]
fn runs_newest_first() {
    let t = Imported::new();
    let listed = runs(&t.vault).unwrap();
    let ids: Vec<_> = listed.iter().map(|r| r.id.clone()).collect();
    assert_eq!(ids, [run_id(&t.second), run_id(&t.first)]);
    assert_eq!((listed[0].added, listed[0].updated), (1, 1));
    assert_eq!((listed[1].added, listed[1].updated), (5, 0));
    assert_eq!(listed[0].source, "simplenote");
    assert!(
        listed
            .iter()
            .all(|r| r.undone.is_none() && r.problem.is_none())
    );
}

#[test]
fn undo_the_second_import_then_the_first() {
    let t = Imported::new();
    let vault = &t.vault;
    let a = t.path_of("Note A");

    // The dry run of the second: E goes, A gets its first version back.
    let second = run_id(&t.second);
    let planned = plan_undo(vault, &second).unwrap();
    let expected = [
        ("Note E".to_owned(), UndoAction::Trash),
        ("Note A".to_owned(), UndoAction::Restore),
    ];
    assert_eq!(actions(&planned), expected);
    assert!(vault.list_trash().unwrap().is_empty());

    let done = undo(vault, &second, &t.env).unwrap();
    assert_eq!(actions(&done), expected);
    assert!(done.run.undone.is_some());
    let trashed = vault.list_trash().unwrap();
    assert_eq!(trashed.len(), 1);
    assert_eq!(done.items[0].trash_key.as_deref(), Some(&*trashed[0].key));
    // A is again exactly as the first import wrote it, and the version the
    // undo replaced is in its history.
    let text = vault.read_note(&a).unwrap().text;
    assert!(text.contains("First version."));
    let id = front_matter::get(&text, "id").unwrap();
    let history = vault.snapshots(&id).unwrap();
    let last = vault.read_snapshot(&id, history.last().unwrap()).unwrap();
    assert!(last.contains("Second version from the source."));

    // An undone run cannot be undone again.
    for result in [
        plan_undo(vault, &second).map(|_| ()),
        undo(vault, &second, &t.env).map(|_| ()),
    ] {
        assert!(matches!(result, Err(ImportError::Source(why)) if why.contains("undone already")));
    }

    // The first: B was edited here and stays; F is gone already.
    let first = run_id(&t.first);
    let done = undo(vault, &first, &t.env).unwrap();
    assert_eq!(
        actions(&done),
        [
            ("note-f".to_owned(), UndoAction::Missing), // by its file name
            ("Note D".to_owned(), UndoAction::Trash),
            ("Note C".to_owned(), UndoAction::Trash),
            ("Note B".to_owned(), UndoAction::Keep),
            ("Note A".to_owned(), UndoAction::Trash),
        ]
    );
    assert!(
        done.items[3]
            .problem
            .as_deref()
            .unwrap()
            .contains("Changed here")
    );
    assert_eq!(vault.list_trash().unwrap().len(), 4);
    let (_, log) = vault
        .import_logs()
        .unwrap()
        .into_iter()
        .find(|(name, _)| name.starts_with(&first))
        .unwrap();
    let kept: Vec<_> = log.unwrap().entries().iter().map(|e| e.kept).collect();
    assert_eq!(kept, [false, true, false, false, false]);

    // Importing the first export again adds the notes back, but not B: its
    // kept entry still counts (§12.3 rule 1).
    let again = plan(vault, &batch("first.json"), &t.env).unwrap();
    let reasons: Vec<_> = again.items.iter().map(|i| (i.action, i.reason)).collect();
    assert_eq!(
        reasons,
        [
            (PlannedAction::Add, None),
            (PlannedAction::Skip, Some(SkipReason::ChangedHere)),
            (PlannedAction::Add, None),
            (PlannedAction::Add, None),
            (PlannedAction::Add, None),
        ]
    );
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

#[test]
fn an_import_killed_after_an_update_can_be_undone() {
    // The setup of `Imported`, but the vault is copied as the second import
    // leaves it right after updating A, before its log is written again: as
    // it would be if the app were killed there.
    let (dir, vault) = empty_vault();
    let env = TestEnv::new();
    let first = import(&vault, "first.json", &env);
    let b = vault.read_note(&path_of(&first, "Note B")).unwrap();
    vault
        .replace_note_as_is(&b.path, &format!("{}Edited here.\n", b.text), &b.hash)
        .unwrap();
    fs::remove_file(vault.note_file(&path_of(&first, "Note F")).unwrap()).unwrap();
    env.now_ms.set(env.now_ms.get() + 86_400_000);
    let a = path_of(&first, "Note A");
    let before = vault.read_note(&a).unwrap().text;
    let planned = plan(&vault, &batch("second.json"), &env).unwrap();
    assert_eq!(planned.items[0].action, PlannedAction::Update);
    let killed = tempfile::tempdir().unwrap();
    let second = apply_with_progress(&vault, planned, &env, &mut |done, _| {
        if done == 1 {
            copy_tree(dir.path(), killed.path());
        }
    })
    .unwrap();

    let killed = Vault::open(killed.path()).unwrap();
    assert!(
        killed
            .read_note(&a)
            .unwrap()
            .text
            .contains("Second version from the source.")
    );
    // The log written ahead of A names the version it replaced.
    let (_, log) = killed.import_logs().unwrap().pop().unwrap();
    let log = log.unwrap();
    assert!(log.finished().is_none());
    assert!(log.entries()[0].replaced.is_some());
    // So undo gives it back; E was not written yet.
    let done = undo(&killed, &run_id(&second), &env).unwrap();
    assert_eq!(
        done.items.iter().map(|i| i.action).collect::<Vec<_>>(),
        [UndoAction::Missing, UndoAction::Restore]
    );
    assert_eq!(killed.read_note(&a).unwrap().text, before);
}

/// format.md §12.4 rule 5, on `tests/fixtures/format/12-import-log/one-id-twice/`:
/// a run wrote two notes with one `id`; the first is gone, its copy in the
/// trash, put there before the undo or by it. The first is missing.
#[test]
fn entries_with_one_id_are_told_apart_by_their_paths() {
    const RUN: &str = "01KC1RN0000000000000000001";
    const Z: &str = "01KC0NTE00000000000000000Z";
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/format/12-import-log/one-id-twice");
    for undo_trashes_the_copy in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        copy_tree(&fixture, dir.path());
        let vault = Vault::open(dir.path()).unwrap();
        let logbook = vault.read_note("logbook.md").unwrap().text;
        let (copy, key) = if undo_trashes_the_copy {
            assert_eq!(vault.restore_note(Z).unwrap(), "sked-2.md");
            (UndoAction::Trash, None)
        } else {
            (UndoAction::InTrash, Some(Z))
        };
        let expected = [
            ("Sked".to_owned(), copy),
            ("sked".to_owned(), UndoAction::Missing), // by its file name
        ];
        let planned = plan_undo(&vault, RUN).unwrap();
        assert_eq!(actions(&planned), expected);
        assert_eq!(planned.items[0].trash_key.as_deref(), key);
        assert_eq!(planned.items[1].trash_key, None);

        let done = undo(&vault, RUN, &TestEnv::new()).unwrap();
        assert_eq!(actions(&done), expected);
        assert_eq!(done.items[1].trash_key, None);
        // Only the copy is in the trash, the other note is untouched, and
        // no entry is kept.
        let trash = vault.list_trash().unwrap();
        assert_eq!(trash.len(), 1);
        assert_eq!(trash[0].original_path, "notes/sked-2.md");
        assert_eq!(vault.read_note("logbook.md").unwrap().text, logbook);
        let (_, log) = vault.import_logs().unwrap().pop().unwrap();
        let log = log.unwrap();
        assert!(log.undone().is_some());
        assert!(log.entries().iter().all(|e| !e.kept));
    }
}

#[test]
fn a_version_no_longer_in_the_history_keeps_the_note() {
    let t = Imported::new();
    let text = t.vault.read_note(&t.path_of("Note A")).unwrap().text;
    let id = front_matter::get(&text, "id").unwrap();
    for name in t.vault.snapshots(&id).unwrap() {
        let file = t.dir.path().join(".notesapp/history").join(&id).join(name);
        fs::remove_file(file).unwrap();
    }
    let done = undo(&t.vault, &run_id(&t.second), &t.env).unwrap();
    assert_eq!(done.items[1].action, UndoAction::Keep);
    assert!(
        done.items[1]
            .problem
            .as_deref()
            .unwrap()
            .contains("not in the history")
    );
    assert_eq!(done.items[0].action, UndoAction::Trash);
    assert!(text.contains("Second version"));
    assert_eq!(t.vault.read_note(&t.path_of("Note A")).unwrap().text, text);
}

#[test]
fn a_note_in_the_trash_stays_there() {
    let t = Imported::new();
    let trashed = t.vault.trash_note(&t.path_of("Note C")).unwrap();
    let first = run_id(&t.first);
    let planned = plan_undo(&t.vault, &first).unwrap();
    let c = &planned.items[2];
    assert_eq!(
        (c.title.as_str(), c.action),
        ("Note C", UndoAction::InTrash)
    );
    assert_eq!(
        (c.path.as_deref(), c.trash_key.as_deref()),
        (None, Some(&*trashed.key))
    );
    // F was removed for good, not into the trash.
    assert_eq!(planned.items[0].action, UndoAction::Missing);

    let done = undo(&t.vault, &first, &t.env).unwrap();
    assert_eq!(done.items[2].action, UndoAction::InTrash);
    // Only D goes: B was edited here, A updated by the second import.
    assert_eq!(done.count(UndoAction::Trash), 1);
    assert_eq!(t.vault.list_trash().unwrap().len(), 2);
}

#[test]
fn a_read_only_vault_is_left_alone() {
    let t = Imported::new();
    let root = t.dir.path();
    let vault_file = root.join(".notesapp/vault.yaml");
    let yaml = fs::read_to_string(&vault_file)
        .unwrap()
        .replace("format: 1", "format: 9");
    fs::write(&vault_file, yaml).unwrap();
    let read_only = Vault::open(root).unwrap();
    assert!(read_only.read_only().is_some());
    let second = run_id(&t.second);
    // The dry run still shows what would happen.
    assert_eq!(plan_undo(&read_only, &second).unwrap().items.len(), 2);
    assert!(matches!(
        undo(&read_only, &second, &t.env),
        Err(ImportError::Vault(VaultError::ReadOnly(_)))
    ));
    assert!(read_only.list_trash().unwrap().is_empty());
    assert!(runs(&read_only).unwrap()[0].undone.is_none());
}

#[test]
fn unknown_runs_are_refused() {
    let t = Imported::new();
    assert!(matches!(
        plan_undo(&t.vault, "01M6000000000000000000000Z"),
        Err(ImportError::Source(_))
    ));
}
