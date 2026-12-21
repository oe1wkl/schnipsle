// SPDX-License-Identifier: Apache-2.0
//! The share extension's inbox (ADR-0064 rule 9).
//!
//! The extension runs apart from the app and cannot reach the vault. It leaves
//! each share as a folder in an inbox, which is the app's own and never part
//! of the vault:
//!
//! ```text
//! <inbox>/<time>-<id>/capture.json      title, text, url, tags, files
//! <inbox>/<time>-<id>/files/0/Scan.pdf  the files it names
//! ```
//!
//! The extension writes a folder under a name that starts with a dot and
//! renames it when it is complete, so [`waiting`] sees only complete entries.
//! [`Vault::file_shared`] makes an entry into notes with [`Vault::capture`]
//! and removes it only once they are written. An entry that cannot be filed
//! stays for the next time.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::capture::{Capture, Captured, CapturedFile};
use crate::tags::typed_tags;
use crate::vault::{Result, TempFile, Vault};

/// The file in an entry's folder that says what was shared.
const ENTRY_FILE: &str = "capture.json";

/// The version of [`Entry`] this app reads.
const VERSION: u32 = 1;

/// How old a folder under a temporary name must be to be a leftover of an
/// extension or app that was ended, not one still being written.
const LEFTOVER_AGE: Duration = Duration::from_hours(24);

/// What `capture.json` holds. Serialized with camelCase names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Entry {
    version: u32,
    title: String,
    text: String,
    url: String,
    /// As typed, with or without `#`; the vault's inbox tag is not among them.
    tags: String,
    /// Paths relative to the entry's folder.
    files: Vec<PathBuf>,
}

/// What became of one entry.
#[derive(Debug, Default)]
pub struct FiledShare {
    /// The notes made, in order.
    pub notes: Vec<Captured>,
    /// Why the entry, or the rest of it, stays in the inbox: what it is
    /// called, and the error.
    pub failed: Option<(String, crate::VaultError)>,
}

/// The complete entries in `inbox`, in the order they were shared.
///
/// # Errors
/// I/O errors other than a missing inbox.
pub fn waiting(inbox: &Path) -> io::Result<Vec<PathBuf>> {
    let mut entries: Vec<PathBuf> = folders(inbox)?
        .into_iter()
        .filter(|path| !is_hidden(path) && path.join(ENTRY_FILE).is_file())
        .collect();
    entries.sort();
    Ok(entries)
}

/// Removes what an extension or app that was ended left in `inbox` under a
/// temporary name.
///
/// # Errors
/// I/O errors other than a missing inbox.
pub fn tidy(inbox: &Path) -> io::Result<()> {
    let now = SystemTime::now();
    for path in folders(inbox)?.iter().filter(|path| is_hidden(path)) {
        let changed = fs::metadata(path)?.modified()?;
        if now
            .duration_since(changed)
            .is_ok_and(|age| age > LEFTOVER_AGE)
        {
            fs::remove_dir_all(path)?;
        }
    }
    Ok(())
}

impl Vault {
    /// Makes the entry in the folder `entry` into notes, with the vault's
    /// inbox tag, and removes it once they are written.
    ///
    /// Files shared on their own become a note each (rule 3). Files shared
    /// with a title, text or a web address go into one note with them.
    ///
    /// If this is interrupted, an entry is filed again from where it was: at
    /// worst one note is made twice, and nothing shared is lost.
    #[must_use]
    pub fn file_shared(&self, entry: &Path) -> FiledShare {
        let mut filed = FiledShare::default();
        let mut name = entry
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if let Err(e) = self.file_entry(entry, &mut name, &mut filed.notes) {
            filed.failed = Some((name, e));
        }
        filed
    }

    fn file_entry(
        &self,
        folder: &Path,
        name: &mut String,
        notes: &mut Vec<Captured>,
    ) -> Result<()> {
        self.check_writable()?;
        let mut entry = Entry::read(folder)?;
        // Known now, so that what follows can say which entry it means.
        *name = entry.name().unwrap_or_else(|| name.clone());
        entry.check_version()?;
        let (tags, others) = split_tags(&entry.tags);
        let one_note = entry.files.len() < 2 || entry.has_words();
        if one_note {
            let files = entry.read_files(folder)?;
            notes.push(self.capture(&entry.capture(files, tags, &others))?);
        } else {
            while let Some(path) = entry.files.first().cloned() {
                *name = file_name(&path);
                let file = read_file(folder, &path)?;
                notes.push(self.capture(&entry.capture(vec![file], tags.clone(), &others))?);
                // What is noted already is not made again after a failure.
                entry.files.remove(0);
                if !entry.files.is_empty() {
                    entry.write(folder)?;
                }
            }
        }
        remove(folder)?;
        Ok(())
    }
}

impl Entry {
    fn read(folder: &Path) -> io::Result<Self> {
        let bytes = fs::read(folder.join(ENTRY_FILE))?;
        serde_json::from_slice(&bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }

    fn check_version(&self) -> io::Result<()> {
        if self.version == VERSION {
            return Ok(());
        }
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "it was shared by another version of Schnipsle (format {})",
                self.version
            ),
        ))
    }

    fn write(&self, folder: &Path) -> io::Result<()> {
        let file = folder.join(ENTRY_FILE);
        let text = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        TempFile::write(&file, text.as_bytes())?.replace(&file)
    }

    /// Whether something came with the files that belongs in one note with them.
    fn has_words(&self) -> bool {
        [&self.title, &self.text, &self.url]
            .iter()
            .any(|field| !field.trim().is_empty())
    }

    /// What a message calls the entry.
    fn name(&self) -> Option<String> {
        [&self.title, &self.text, &self.url]
            .iter()
            .flat_map(|field| field.lines())
            .map(str::trim)
            .find(|line| !line.is_empty())
            .map(str::to_owned)
            .or_else(|| self.files.first().map(|path| file_name(path)))
    }

    fn read_files(&self, folder: &Path) -> io::Result<Vec<CapturedFile>> {
        self.files
            .iter()
            .map(|path| read_file(folder, path))
            .collect()
    }

    /// The note of `files` with the entry's title, text and web address. A
    /// file alone gives the note its title and date, and a text file its
    /// text, as a file given to the app does (rule 3). `others` are typed
    /// words that are no tags; they are kept in the text.
    fn capture(&self, files: Vec<CapturedFile>, tags: Vec<String>, others: &str) -> Capture {
        let given = |field: &str| (!field.trim().is_empty()).then(|| field.to_owned());
        let mut capture = match <[CapturedFile; 1]>::try_from(files) {
            Ok([file]) => Capture::of_file(file),
            Err(files) => Capture {
                files,
                ..Capture::default()
            },
        };
        capture.title = given(&self.title).or(capture.title);
        capture.text = join_texts([given(&self.text), capture.text, given(others)]);
        capture.url = given(&self.url);
        capture.tags = tags;
        capture.inbox = true;
        capture
    }
}

/// The texts given, with an empty line between them.
fn join_texts(texts: [Option<String>; 3]) -> Option<String> {
    let texts: Vec<String> = texts.into_iter().flatten().collect();
    (!texts.is_empty()).then(|| {
        texts
            .iter()
            .map(|text| text.trim_end())
            .collect::<Vec<_>>()
            .join("\n\n")
    })
}

/// The tags in `typed`, and the words that are none. The extension refuses
/// those, but an entry must not wait forever because of one.
fn split_tags(typed: &str) -> (Vec<String>, String) {
    let (tags, others): (Vec<&str>, Vec<&str>) = typed
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|word| !word.is_empty())
        .partition(|word| typed_tags(word).is_ok());
    (
        typed_tags(&tags.join(" ")).unwrap_or_default(),
        others.join(" "),
    )
}

/// The file an entry names, which must lie inside the entry's folder.
fn read_file(folder: &Path, path: &Path) -> io::Result<CapturedFile> {
    let inside = path.components().count() > 0
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
    if !inside {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{} is not a file of the entry", path.display()),
        ));
    }
    CapturedFile::read(&folder.join(path))
}

/// Removes an entry. It loses its name first, so that a removal cut short
/// leaves nothing that looks like an entry.
fn remove(folder: &Path) -> io::Result<()> {
    let gone = folder.with_file_name(format!(".done-{}", file_name(folder)));
    fs::rename(folder, &gone)?;
    // What cannot be removed now goes with the leftovers (`tidy`).
    let _ = fs::remove_dir_all(&gone);
    Ok(())
}

fn folders(inbox: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(inbox) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut folders = Vec::new();
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            folders.push(entry.path());
        }
    }
    Ok(folders)
}

fn is_hidden(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with('.'))
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::front_matter;

    struct Inbox {
        dir: tempfile::TempDir,
        vault: Vault,
    }

    impl Inbox {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            for folder in ["vault", "inbox"] {
                fs::create_dir(dir.path().join(folder)).unwrap();
            }
            let vault = Vault::create(dir.path().join("vault")).unwrap();
            Self { dir, vault }
        }

        fn path(&self) -> PathBuf {
            self.dir.path().join("inbox")
        }

        /// An entry as the extension writes it.
        fn share(&self, name: &str, json: &str, files: &[(&str, &[u8])]) -> PathBuf {
            let folder = self.path().join(name);
            fs::create_dir_all(&folder).unwrap();
            for (path, bytes) in files {
                let path = folder.join(path);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, bytes).unwrap();
            }
            fs::write(folder.join(ENTRY_FILE), json).unwrap();
            folder
        }

        fn left(&self) -> usize {
            fs::read_dir(self.path()).unwrap().count()
        }
    }

    fn body(captured: &Captured) -> &str {
        front_matter::body(&captured.saved.text)
    }

    #[test]
    fn a_shared_page_becomes_a_note_and_leaves_the_inbox() {
        let inbox = Inbox::new();
        let entry = inbox.share(
            "0001-a",
            r##"{"version":1,"title":"Dipol am Balkon","text":"SWR 1,2","url":"https://oe1wkl.at/dipol","tags":"#funk, antenne","files":[]}"##,
            &[],
        );
        let filed = inbox.vault.file_shared(&entry);
        assert!(filed.failed.is_none());
        assert_eq!(
            body(&filed.notes[0]),
            "# Dipol am Balkon\n\nhttps://oe1wkl.at/dipol\n\nSWR 1,2\n\n#inbox #funk #antenne\n"
        );
        assert_eq!(inbox.left(), 0);
    }

    #[test]
    fn files_shared_alone_become_a_note_each() {
        let inbox = Inbox::new();
        let entry = inbox.share(
            "0001-a",
            r#"{"version":1,"tags":"scan","files":["files/0/Huber.pdf","files/1/Notiz.txt"]}"#,
            &[
                ("files/0/Huber.pdf", b"%PDF-1.4"),
                ("files/1/Notiz.txt", b"Milch\nBrot\n"),
            ],
        );
        let filed = inbox.vault.file_shared(&entry);
        assert!(filed.failed.is_none());
        let titles: Vec<_> = filed.notes.iter().map(|n| n.title.as_str()).collect();
        assert_eq!(titles, ["Huber", "Milch"]);
        assert!(body(&filed.notes[0]).contains("![Huber"));
        assert_eq!(body(&filed.notes[1]), "Milch\nBrot\n\n#inbox #scan\n");
        assert_eq!(inbox.left(), 0);
    }

    #[test]
    fn files_shared_with_a_title_go_into_one_note() {
        let inbox = Inbox::new();
        let pictures: &[(&str, &[u8])] =
            &[("files/0/IMG.png", b"one"), ("files/1/IMG.png", b"two")];
        let entry = inbox.share(
            "0001-a",
            r#"{"version":1,"title":"Almsee","files":["files/0/IMG.png","files/1/IMG.png"]}"#,
            pictures,
        );
        let filed = inbox.vault.file_shared(&entry);
        assert!(filed.failed.is_none());
        assert_eq!(filed.notes.len(), 1);
        assert_eq!(filed.notes[0].title, "Almsee");
        assert_eq!(body(&filed.notes[0]).matches("![").count(), 2);
    }

    #[test]
    fn a_title_and_text_join_a_file_shared_with_them() {
        let inbox = Inbox::new();
        let entry = inbox.share(
            "0001-a",
            r#"{"version":1,"title":"Einkauf","text":"Für Samstag","files":["files/0/Liste.txt"]}"#,
            &[("files/0/Liste.txt", b"Milch\n")],
        );
        let filed = inbox.vault.file_shared(&entry);
        assert_eq!(
            body(&filed.notes[0]),
            "# Einkauf\n\nFür Samstag\n\nMilch\n\n#inbox\n"
        );
    }

    #[test]
    fn words_that_are_no_tags_stay_in_the_text() {
        let inbox = Inbox::new();
        let entry = inbox.share(
            "0001-a",
            r#"{"version":1,"text":"Hallo","tags":"funk #a!b"}"#,
            &[],
        );
        let filed = inbox.vault.file_shared(&entry);
        assert!(filed.failed.is_none());
        let text = body(&filed.notes[0]);
        assert!(text.contains("a!b"), "{text}");
        assert!(text.ends_with("#inbox #funk\n"), "{text}");
    }

    #[test]
    fn an_entry_that_fails_stays_without_the_notes_made_already() {
        let inbox = Inbox::new();
        let entry = inbox.share(
            "0001-a",
            r#"{"version":1,"files":["files/0/a.pdf","files/1/b.pdf","files/2/c.pdf"]}"#,
            &[("files/0/a.pdf", b"a"), ("files/2/c.pdf", b"c")],
        );
        let filed = inbox.vault.file_shared(&entry);
        assert_eq!(filed.notes.len(), 1);
        assert_eq!(filed.failed.unwrap().0, "b.pdf");
        assert_eq!(
            waiting(&inbox.path()).unwrap(),
            std::slice::from_ref(&entry)
        );

        fs::create_dir_all(entry.join("files/1")).unwrap();
        fs::write(entry.join("files/1/b.pdf"), b"b").unwrap();
        let again = inbox.vault.file_shared(&entry);
        let titles: Vec<_> = again.notes.iter().map(|n| n.title.as_str()).collect();
        assert_eq!(titles, ["b", "c"]);
        assert_eq!(inbox.left(), 0);
    }

    #[test]
    fn an_entry_of_another_version_or_damaged_stays() {
        let inbox = Inbox::new();
        for (json, name) in [
            (r#"{"version":2,"text":"Hallo"}"#, "Hallo"),
            ("{", "0001-a"),
            (r#"{"version":2}"#, "0001-a"),
            (r#"{"text":"x"}"#, "x"),
        ] {
            let entry = inbox.share("0001-a", json, &[]);
            let filed = inbox.vault.file_shared(&entry);
            assert!(filed.notes.is_empty());
            assert_eq!(filed.failed.unwrap().0, name);
            assert!(entry.join(ENTRY_FILE).is_file());
        }
    }

    #[test]
    fn an_entry_cannot_name_a_file_outside_it() {
        let inbox = Inbox::new();
        fs::write(inbox.dir.path().join("secret.txt"), "secret").unwrap();
        let outside = inbox.dir.path().join("secret.txt");
        for path in ["../../secret.txt", outside.to_str().unwrap(), ""] {
            let json = serde_json::json!({"version": 1, "files": [path]}).to_string();
            let entry = inbox.share("0001-a", &json, &[]);
            let filed = inbox.vault.file_shared(&entry);
            assert!(filed.notes.is_empty(), "{path}");
            assert!(filed.failed.is_some(), "{path}");
        }
    }

    #[test]
    fn only_complete_entries_wait_in_the_order_shared() {
        let inbox = Inbox::new();
        assert!(waiting(&inbox.path().join("none")).unwrap().is_empty());
        let second = inbox.share("0002-a", "{}", &[]);
        let first = inbox.share("0001-z", "{}", &[]);
        inbox.share(".tmp-b", "{}", &[]);
        fs::create_dir(inbox.path().join("0003-c")).unwrap();
        assert_eq!(waiting(&inbox.path()).unwrap(), [first, second]);
    }

    #[test]
    fn only_old_leftovers_are_tidied() {
        let inbox = Inbox::new();
        let old = inbox.share(".tmp-old", "{}", &[]);
        let new = inbox.share(".tmp-new", "{}", &[]);
        let entry = inbox.share("0001-a", "{}", &[]);
        let long_ago = SystemTime::now() - 2 * LEFTOVER_AGE;
        for folder in [&old, &entry] {
            fs::File::open(folder)
                .unwrap()
                .set_modified(long_ago)
                .unwrap();
        }
        tidy(&inbox.path()).unwrap();
        assert!(!old.exists());
        assert!(new.exists());
        assert!(entry.exists());
    }
}
