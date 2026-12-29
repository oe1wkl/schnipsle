// SPDX-License-Identifier: Apache-2.0
//! Book notes (ADR-0049): a note whose links to other notes, in their order,
//! are what an export "as a book" holds after it. Nothing marks a note as a
//! book; a book is the note and what its links say.

use std::collections::{HashMap, HashSet};
use std::io;

use comrak::nodes::NodeValue;
use comrak::{Arena, parse_document};
use serde::Serialize;

use crate::attachments::LinkTarget;
use crate::layout::NOTES_DIR;
use crate::tags::{normalize, parse_options};
use crate::vault::{Result, Vault, VaultError};

/// The notes of a book note, in the order of its links (ADR-0049 rule 2), and
/// the links that are not in it (rule 3). Serialized with camelCase names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Book {
    /// The notes, by their path relative to `notes/`, each once. A note not
    /// downloaded yet is among them: the export reports it.
    pub notes: Vec<String>,
    /// The links to notes that are left out.
    pub left_out: Vec<LeftOut>,
}

/// A link of a book note to a note the book cannot hold.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftOut {
    /// The link as written: its destination, or the title of a `[[Title]]`.
    pub target: String,
    /// Why.
    pub reason: LeftOutReason,
}

/// Why a link of a book note adds no note to the book.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LeftOutReason {
    /// The note is in the trash (ADR-0021 rule 11).
    InTrash,
    /// No note is there, or has that title.
    NotThere,
    /// More than one note has that title.
    SameTitle,
}

/// A link of a note to another note, as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoteLink {
    /// An inline link, by its destination.
    Destination(String),
    /// `[[Title]]` or `[[Title|label]]`, by its title.
    Title(String),
}

/// The links of `text` that may lead to notes, in their order: inline links
/// (not pictures) and `[[Title]]`. Links in code are none.
#[must_use]
pub fn links_of(text: &str) -> Vec<NoteLink> {
    let arena = Arena::new();
    let root = parse_document(&arena, text, &parse_options());
    root.descendants()
        .filter_map(|node| match &node.data().value {
            NodeValue::Link(link) => Some(NoteLink::Destination(link.url.clone())),
            NodeValue::WikiLink(link) => {
                let title = link.url.trim();
                (!title.is_empty()).then(|| NoteLink::Title(title.to_owned()))
            }
            _ => None,
        })
        .collect()
}

impl Vault {
    /// The book of the note at `path` (relative to `notes/`): the notes it links
    /// to, in the order of their first link, each once and without itself, and
    /// the links to notes it cannot hold (ADR-0049 rules 2 and 3). Links to the
    /// web and to attachments are neither.
    ///
    /// # Errors
    /// [`VaultError::InvalidPath`], [`VaultError::NotDownloaded`] or I/O errors
    /// reading the book note.
    pub fn book(&self, path: &str) -> Result<Book> {
        let note = self.read_note_text(path)?;
        self.book_in(&note.path, &note.text)
    }

    /// The book of the note at `path` with the content `text`.
    pub(crate) fn book_in(&self, path: &str, text: &str) -> Result<Book> {
        let links = links_of(text);
        let mut titles: Option<Titles> = None;
        let mut book = Book::default();
        let mut seen = HashSet::from([path.to_owned()]);
        let mut reported = HashSet::new();
        for link in links {
            let (target, found) = match link {
                NoteLink::Destination(url) => {
                    let found = self.note_at(path, &url);
                    (url, found)
                }
                NoteLink::Title(title) => {
                    let titles = match &mut titles {
                        Some(titles) => titles,
                        None => titles.insert(Titles::of(self)?),
                    };
                    let found = titles.find(&title);
                    (title, found)
                }
            };
            match found {
                Found::Note(path) => {
                    if seen.insert(path.clone()) {
                        book.notes.push(path);
                    }
                }
                Found::LeftOut(reason) => {
                    if reported.insert(target.clone()) {
                        book.left_out.push(LeftOut { target, reason });
                    }
                }
                Found::Other => {}
            }
        }
        Ok(book)
    }

    /// What the destination `url` of a link in the note at `from` is, for a book.
    fn note_at(&self, from: &str, url: &str) -> Found {
        match self.link_target(from, url) {
            Ok(LinkTarget::Note(path)) => Found::Note(path),
            Err(VaultError::NotDownloaded(path)) => note_path(&path)
                .filter(|p| is_note_name(p))
                .map_or(Found::Other, |p| Found::Note(p.to_owned())),
            Err(VaultError::Io(error)) if error.kind() == io::ErrorKind::NotFound => {
                if !is_note_link(url) {
                    return Found::Other; // a missing attachment
                }
                let in_trash = self
                    .linked_path(from, url)
                    .is_ok_and(|path| self.trashed_from(&path));
                Found::LeftOut(if in_trash {
                    LeftOutReason::InTrash
                } else {
                    LeftOutReason::NotThere
                })
            }
            // The web, an attachment, or no place in the vault.
            Ok(LinkTarget::Web(_) | LinkTarget::File(_)) | Err(_) => Found::Other,
        }
    }

    /// Whether a note in the trash was at `path` (relative to the vault root).
    fn trashed_from(&self, path: &str) -> bool {
        self.list_trash()
            .is_ok_and(|trash| trash.iter().any(|note| note.original_path == path))
    }
}

/// What a link of a book note leads to.
enum Found {
    Note(String),
    LeftOut(LeftOutReason),
    /// The web, an attachment, or no place at all: not a note of the book.
    Other,
}

/// The notes by their normalized title, and the titles of the notes in the
/// trash, for `[[Title]]`.
struct Titles {
    notes: HashMap<String, Vec<String>>,
    trash: HashSet<String>,
}

impl Titles {
    fn of(vault: &Vault) -> Result<Self> {
        let mut notes: HashMap<String, Vec<String>> = HashMap::new();
        for entry in vault.list_notes()? {
            notes
                .entry(normalize(entry.title.trim()))
                .or_default()
                .push(entry.path);
        }
        let trash = match vault.list_trash() {
            Ok(trash) => trash
                .into_iter()
                .map(|note| normalize(note.title.trim()))
                .collect(),
            Err(_) => HashSet::new(),
        };
        Ok(Self { notes, trash })
    }

    fn find(&self, title: &str) -> Found {
        let key = normalize(title.trim());
        match self.notes.get(&key).map(Vec::as_slice) {
            Some([path]) => Found::Note(path.clone()),
            Some([_, _, ..]) => Found::LeftOut(LeftOutReason::SameTitle),
            _ if self.trash.contains(&key) => Found::LeftOut(LeftOutReason::InTrash),
            _ => Found::LeftOut(LeftOutReason::NotThere),
        }
    }
}

/// `path` (relative to the vault root) relative to `notes/`, if it is in there.
fn note_path(path: &str) -> Option<&str> {
    path.strip_prefix(NOTES_DIR)?.strip_prefix('/')
}

fn is_note_name(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("md"))
}

/// Whether the destination `url` names a note file.
pub(crate) fn is_note_link(url: &str) -> bool {
    let path = url.trim().trim_start_matches('<').trim_end_matches('>');
    is_note_name(path.split(['#', '?']).next().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn vault() -> (tempfile::TempDir, Vault) {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::create(dir.path()).unwrap();
        (dir, vault)
    }

    fn write(dir: &tempfile::TempDir, path: &str, text: &str) {
        let file = dir.path().join(NOTES_DIR).join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    #[test]
    fn the_links_of_a_note_are_found_in_their_order_but_not_in_code() {
        let text = "# Book\n\n- [B](b.md)\n- [[Title A|label]]\n\n![picture](p.png) `[x](x.md)`\n\n```\n[y](y.md)\n```\n[web](https://example.org)\n";
        assert_eq!(
            links_of(text),
            [
                NoteLink::Destination("b.md".into()),
                NoteLink::Title("Title A".into()),
                NoteLink::Destination("https://example.org".into()),
            ]
        );
    }

    #[test]
    fn a_book_holds_the_notes_it_links_to_in_the_order_of_their_first_link() {
        let (dir, vault) = vault();
        write(&dir, "songs/one.md", "# One\n");
        write(&dir, "songs/two.md", "# Two\n");
        write(&dir, "three.md", "# Three\n");
        write(
            &dir,
            "songs/book.md",
            "# Songbook\n\n- [Two](two.md)\n- [[One]]\n- [Two again](two.md#verse)\n- [Me](book.md)\n- [[three]] and [the web](https://example.org) and [a file](../../attachments/x.pdf)\n",
        );
        let book = vault.book("songs/book.md").unwrap();
        assert_eq!(book.notes, ["songs/two.md", "songs/one.md", "three.md"]);
        assert!(book.left_out.is_empty(), "{:?}", book.left_out);
    }

    #[test]
    fn links_to_notes_the_book_cannot_hold_are_named_once() {
        let (dir, vault) = vault();
        write(
            &dir,
            "gone.md",
            "---\nid: 01ARZ3NDEKTSV4RRFFQ69G5FAV\n---\n# Gone\n",
        );
        vault.trash_note("gone.md").unwrap();
        write(&dir, "a/same.md", "# Same\n");
        write(&dir, "b/same.md", "# Same\n");
        write(
            &dir,
            "book.md",
            "# Book\n\n[Gone](gone.md) [[Gone]] [Missing](missing.md) [Missing](missing.md) [[Nobody]] [[Same]]\n",
        );
        let book = vault.book("book.md").unwrap();
        assert!(book.notes.is_empty());
        let left_out: Vec<(&str, LeftOutReason)> = book
            .left_out
            .iter()
            .map(|l| (l.target.as_str(), l.reason))
            .collect();
        assert_eq!(
            left_out,
            [
                ("gone.md", LeftOutReason::InTrash),
                ("Gone", LeftOutReason::InTrash),
                ("missing.md", LeftOutReason::NotThere),
                ("Nobody", LeftOutReason::NotThere),
                ("Same", LeftOutReason::SameTitle),
            ]
        );
    }

    #[test]
    fn a_note_not_downloaded_is_in_the_book() {
        let (dir, vault) = vault();
        // An iCloud placeholder of `away.md`.
        write(&dir, ".away.md.icloud", "");
        write(&dir, "book.md", "# Book\n\n[Away](away.md)\n");
        let book = vault.book("book.md").unwrap();
        assert_eq!(book.notes, ["away.md"]);
    }
}
