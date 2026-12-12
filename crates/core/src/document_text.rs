// SPDX-License-Identifier: Apache-2.0
//! The text of documents, stored once beside the attachment (ADR-0063,
//! format.md §6).
//!
//! `attachments/<h0h1>/<sha256-hex>.<ext>.txt` holds the text a device read
//! from the attachment, for now a PDF's text layer: UTF-8 without a byte order
//! mark, NFC, lines ending in LF, pages separated by a form feed. It is
//! written only if there is none and never changed; an attachment without
//! text gets no file, so a later way (OCR) can still write one. Every device
//! indexes it ([`Vault::index_attachment_text`]), so search finds a
//! document's words on a device that has not downloaded the document.
//!
//! [`Vault::read_attachment_text`] reads a document with a reader the app
//! passes in (`PDFKit` on Apple platforms) and writes its text file.

use std::fs;
use std::io;
use std::path::Path;
use std::time::UNIX_EPOCH;

use unicode_normalization::UnicodeNormalization as _;

use crate::attachments::attachment_hash;
use crate::index::{Index, TextStamp};
use crate::listing::is_dataless;
use crate::vault::{
    Access, Result, Vault, VaultError, accessor_ran_twice, not_downloaded, placeholder_of,
};

/// Ends the name of a text file: `<attachment>.txt`.
pub const TEXT_SUFFIX: &str = ".txt";

/// Separates the pages of a document's text (rule 1).
pub const PAGE_BREAK: char = '\u{c}';

/// The text file of the attachment at `path` (relative to the vault root,
/// `attachments/<h0h1>/<sha256-hex>.<ext>`); `None` if no attachment is
/// stored at `path`.
#[must_use]
pub fn text_path(path: &str) -> Option<String> {
    attachment_hash(path).map(|_| format!("{path}{TEXT_SUFFIX}"))
}

/// The attachment whose text file is at `path`, if `path` is one.
#[must_use]
pub fn attachment_of_text(path: &str) -> Option<&str> {
    path.strip_suffix(TEXT_SUFFIX)
        .filter(|attachment| attachment_hash(attachment).is_some())
}

/// What a text file holds for a document with these pages (ADR-0063 rule 1):
/// each page with its line ends made LF, without byte order marks, NUL
/// characters or form feeds of its own, in NFC; the pages joined by
/// [`PAGE_BREAK`]. `None` if that is only whitespace and form feeds: such a
/// document gets no text file (rule 2).
#[must_use]
pub fn text_of_pages<S: AsRef<str>>(pages: &[S]) -> Option<String> {
    let text = pages
        .iter()
        .map(|page| page_text(page.as_ref()))
        .collect::<Vec<_>>()
        .join(&PAGE_BREAK.to_string());
    text.chars().any(|c| !c.is_whitespace()).then_some(text)
}

fn page_text(page: &str) -> String {
    page.replace("\r\n", "\n")
        .chars()
        .filter(|&c| c != '\u{feff}' && c != '\0')
        .map(|c| match c {
            '\r' | PAGE_BREAK => '\n',
            c => c,
        })
        .nfc()
        .collect()
}

/// What [`Vault::read_attachment_text`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextRead {
    /// It read the attachment and wrote its text file.
    Written,
    /// The attachment has a text file already, here or only in iCloud; it
    /// was not read.
    Present,
    /// It read the attachment, which has no text; no file was written.
    NoText,
    /// The attachment is only in iCloud; it was not read (ADR-0063 rule 4).
    NotDownloaded,
    /// No attachment is there.
    Missing,
    /// The reader could not read it, e.g. a damaged PDF or one that needs a
    /// password.
    Unreadable,
}

impl TextRead {
    /// Whether the attachment needs no further reading on this device: all
    /// but [`TextRead::NotDownloaded`], which is read once it is downloaded.
    #[must_use]
    pub fn is_done(self) -> bool {
        !matches!(self, Self::NotDownloaded)
    }
}

impl Vault {
    /// The text of the attachment at `path` (relative to the vault root) from
    /// its text file; `None` if it has none, or one that is not UTF-8
    /// (format.md §6, text rule 4).
    ///
    /// # Errors
    /// [`VaultError::InvalidPath`] if no attachment is stored at `path`;
    /// [`VaultError::NotDownloaded`] if the text file is only in iCloud; I/O
    /// errors reading it.
    pub fn attachment_text(&self, path: &str) -> Result<Option<String>> {
        let text = text_path(path).ok_or_else(|| VaultError::InvalidPath(path.to_owned()))?;
        let full = self.full_path(&text);
        if not_downloaded(&full) {
            return Err(VaultError::NotDownloaded(text));
        }
        if !full.is_file() {
            return Ok(None);
        }
        let bytes = match self.coordinated(Access::Read, &full, |file| Ok(fs::read(file)?)) {
            Ok(bytes) => bytes,
            Err(VaultError::Io(e)) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        Ok(String::from_utf8(bytes).ok().map(|text| {
            text.strip_prefix('\u{feff}')
                .map_or_else(|| text.clone(), str::to_owned)
        }))
    }

    /// Writes the text file of the attachment at `path` for a document with
    /// `pages` ([`text_of_pages`]), atomically and only if there is none
    /// (ADR-0063 rule 2); `true` if it was written. A document without text
    /// gets no file.
    ///
    /// # Errors
    /// [`VaultError::ReadOnly`]; [`VaultError::InvalidPath`] if no attachment
    /// is stored at `path`; I/O errors.
    pub fn write_attachment_text<S: AsRef<str>>(&self, path: &str, pages: &[S]) -> Result<bool> {
        self.check_writable()?;
        let text = text_path(path).ok_or_else(|| VaultError::InvalidPath(path.to_owned()))?;
        let Some(content) = text_of_pages(pages) else {
            return Ok(false);
        };
        let target = self.full_path(&text);
        if placeholder_of(&target).exists() {
            return Ok(false); // there, only in iCloud
        }
        if let Some(dir) = target.parent() {
            fs::create_dir_all(dir)?;
        }
        self.place_new_file(&target, content.as_bytes())
    }

    /// Reads the text of the attachment at `path` with `read` and writes its
    /// text file (ADR-0063 rule 4), unless it has one. `read` gets the
    /// attachment's path under file coordination and returns its pages. An
    /// attachment only in iCloud is not read: nothing downloads it for its
    /// text.
    ///
    /// # Errors
    /// [`VaultError::ReadOnly`]; [`VaultError::InvalidPath`] if no attachment
    /// is stored at `path`; I/O errors. An error of `read` is
    /// [`TextRead::Unreadable`].
    pub fn read_attachment_text(
        &self,
        path: &str,
        read: impl FnOnce(&Path) -> io::Result<Vec<String>>,
    ) -> Result<TextRead> {
        self.check_writable()?;
        let text = text_path(path).ok_or_else(|| VaultError::InvalidPath(path.to_owned()))?;
        let text_full = self.full_path(&text);
        if text_full.exists() || placeholder_of(&text_full).exists() {
            return Ok(TextRead::Present);
        }
        let full = self.full_path(path);
        if not_downloaded(&full) {
            return Ok(TextRead::NotDownloaded);
        }
        if !full.is_file() {
            return Ok(TextRead::Missing);
        }
        let mut read = Some(read);
        let pages = self.coordinated(Access::Read, &full, |file| {
            Ok(read.take().ok_or_else(accessor_ran_twice)?(file))
        })?;
        let pages = match pages {
            Ok(pages) => pages,
            Err(e) => {
                eprintln!("no text read from {path}: {e}");
                return Ok(TextRead::Unreadable);
            }
        };
        if text_of_pages(&pages).is_none() {
            Ok(TextRead::NoText)
        } else if self.write_attachment_text(path, &pages)? {
            Ok(TextRead::Written)
        } else {
            Ok(TextRead::Present) // written meanwhile, e.g. by another device
        }
    }

    /// Brings the index in step with the text file of the attachment at
    /// `path`: its text is stored if the file is new or changed, removed if
    /// the file is gone, and kept while the file is only in iCloud. Notes
    /// that link to the attachment find its text from then on (ADR-0063
    /// rule 5). Returns whether the index changed.
    ///
    /// # Errors
    /// [`VaultError::InvalidPath`] if no attachment is stored at `path`; I/O
    /// errors reading the text file, or index errors.
    pub fn index_attachment_text(&self, index: &mut Index, path: &str) -> Result<bool> {
        let text = text_path(path).ok_or_else(|| VaultError::InvalidPath(path.to_owned()))?;
        let full = self.full_path(&text);
        let meta = match fs::metadata(&full) {
            Ok(meta) if meta.is_file() => meta,
            Ok(_) => return Ok(index.remove_file_text(path)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if placeholder_of(&full).exists() {
                    return Ok(false); // only in iCloud: what is indexed stays
                }
                return Ok(index.remove_file_text(path)?);
            }
            Err(e) => return Err(e.into()),
        };
        if is_dataless(&meta) {
            return Ok(false);
        }
        let stamp = TextStamp {
            mtime_ms: meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX)),
            size: meta.len(),
        };
        if index.file_text_stamp(path)? == Some(stamp) {
            return Ok(false);
        }
        match self.attachment_text(path) {
            Ok(Some(content)) => index.put_file_text(path, stamp, &content)?,
            Ok(None) => {
                index.remove_file_text(path)?;
            }
            Err(VaultError::NotDownloaded(_)) => return Ok(false),
            Err(e) => return Err(e),
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::NOTES_DIR;

    const PDF: &str =
        "attachments/d7/d7722ea22d04ddfd70c3324d4f086d6fe33b76d42510335ce76df47bf8a18ee4.pdf";

    fn vault() -> (tempfile::TempDir, Vault) {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::create(dir.path()).unwrap();
        (dir, vault)
    }

    fn put_attachment(vault: &Vault) {
        let full = vault.full_path(PDF);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, b"%PDF-1.4").unwrap();
    }

    #[test]
    fn pages_become_the_text_of_rule_one() {
        let pages = [
            "\u{feff}Rechnung\r\nNr. 4711\rfu\u{308}r\0",
            "",
            "Seite\u{c}drei\n",
        ];
        assert_eq!(
            text_of_pages(&pages).as_deref(),
            Some("Rechnung\nNr. 4711\nfür\u{c}\u{c}Seite\ndrei\n")
        );
        assert_eq!(text_of_pages(&[" \n", "\u{c}\t", ""]), None);
        assert_eq!(text_of_pages::<&str>(&[]), None);
    }

    #[test]
    fn text_files_belong_to_attachments() {
        assert_eq!(text_path(PDF).unwrap(), format!("{PDF}.txt"));
        assert_eq!(attachment_of_text(&format!("{PDF}.txt")), Some(PDF));
        assert_eq!(text_path("attachments/d7/rechnung.pdf"), None);
        assert_eq!(attachment_of_text(&format!("{PDF}.yaml")), None);
        assert_eq!(attachment_of_text(&format!("{NOTES_DIR}/a.md.txt")), None);
    }

    #[test]
    fn a_text_file_is_written_once_and_never_empty() {
        let (_dir, vault) = vault();
        put_attachment(&vault);
        assert!(!vault.write_attachment_text(PDF, &["  ", "\u{c}"]).unwrap());
        assert_eq!(vault.attachment_text(PDF).unwrap(), None);
        assert!(vault.write_attachment_text(PDF, &["eins", "zwei"]).unwrap());
        assert!(!vault.write_attachment_text(PDF, &["anders"]).unwrap());
        assert_eq!(
            vault.attachment_text(PDF).unwrap().as_deref(),
            Some("eins\u{c}zwei")
        );
        assert!(matches!(
            vault.write_attachment_text("attachments/x.pdf", &["a"]),
            Err(VaultError::InvalidPath(_))
        ));
    }

    #[test]
    fn a_text_file_that_is_not_utf8_is_ignored() {
        let (_dir, vault) = vault();
        put_attachment(&vault);
        fs::write(vault.full_path(&format!("{PDF}.txt")), b"\xff\xfe").unwrap();
        assert_eq!(vault.attachment_text(PDF).unwrap(), None);
    }

    #[test]
    fn reading_a_document_writes_its_text() {
        let (_dir, vault) = vault();
        let never = |_: &Path| -> io::Result<Vec<String>> { unreachable!("not read") };
        assert_eq!(
            vault.read_attachment_text(PDF, never).unwrap(),
            TextRead::Missing
        );
        put_attachment(&vault);
        let unreadable = |_: &Path| Err(io::Error::other("needs a password"));
        assert_eq!(
            vault.read_attachment_text(PDF, unreadable).unwrap(),
            TextRead::Unreadable
        );
        let blank = |_: &Path| Ok(vec![String::new()]);
        assert_eq!(
            vault.read_attachment_text(PDF, blank).unwrap(),
            TextRead::NoText
        );
        let read = |file: &Path| {
            assert_eq!(fs::read(file).unwrap(), b"%PDF-1.4");
            Ok(vec!["Rechnung".to_owned()])
        };
        assert_eq!(
            vault.read_attachment_text(PDF, read).unwrap(),
            TextRead::Written
        );
        assert_eq!(
            vault.read_attachment_text(PDF, never).unwrap(),
            TextRead::Present
        );
        assert!(TextRead::Present.is_done() && !TextRead::NotDownloaded.is_done());
    }

    #[test]
    fn a_document_only_in_icloud_is_not_read() {
        let (_dir, vault) = vault();
        let full = vault.full_path(PDF);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(placeholder_of(&full), b"").unwrap();
        let never = |_: &Path| -> io::Result<Vec<String>> { unreachable!("not read") };
        assert_eq!(
            vault.read_attachment_text(PDF, never).unwrap(),
            TextRead::NotDownloaded
        );
    }

    fn search(index: &Index, query: &str) -> Vec<String> {
        let mut paths: Vec<String> = index
            .search(query, 0)
            .unwrap()
            .into_iter()
            .map(|hit| hit.path)
            .collect();
        paths.sort();
        paths
    }

    #[test]
    fn notes_find_the_text_of_what_they_link_to_in_notes_and_the_trash() {
        let (_dir, vault) = vault();
        let mut index = Index::in_memory().unwrap();
        put_attachment(&vault);
        vault
            .write_attachment_text(PDF, &["Rechnung 4711"])
            .unwrap();
        vault.create_note("a/b.md", "# Belege\n").unwrap();
        vault.sync_index(&mut index).unwrap();
        assert!(search(&index, "4711").is_empty());

        // A link added later: the note finds the text at once.
        let saved = vault.read_note("a/b.md").unwrap();
        vault
            .write_note(
                "a/b.md",
                &format!("# Belege\n![Rechnung](../../{PDF})\n"),
                &saved.hash,
            )
            .unwrap();
        vault.index_file(&mut index, "notes/a/b.md").unwrap();
        assert_eq!(search(&index, "4711"), ["a/b.md"]);

        // In the trash, its link still reaches the attachment.
        let trashed = vault.trash_note("a/b.md").unwrap();
        let mut fresh = Index::in_memory().unwrap();
        let report = vault.sync_index(&mut fresh).unwrap();
        assert_eq!(report.texts, 1);
        assert_eq!(
            search(&fresh, "4711 in:trash"),
            [format!(".notesapp/trash/{}.md", trashed.key)]
        );
        // With no note linking to it, the text leaves the index.
        fs::remove_file(vault.full_path(&format!(".notesapp/trash/{}.md", trashed.key))).unwrap();
        let report = vault.sync_index(&mut fresh).unwrap();
        assert_eq!((report.removed, report.texts), (1, 1));
        assert!(fresh.file_text_paths().unwrap().is_empty());
    }

    /// The fixture vault of ADR-0063, synced into an index, finds what its
    /// `searches.yaml` says.
    #[test]
    fn the_fixture_is_searched_through_the_index() {
        use yaml_rust2::YamlLoader;

        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/format/6-document-text");
        let dir = tempfile::tempdir().unwrap();
        copy_tree(&fixture, dir.path());
        let vault = Vault::open(dir.path()).unwrap();
        let mut index = Index::in_memory().unwrap();
        let report = vault.sync_index(&mut index).unwrap();
        assert_eq!((report.indexed, report.texts), (3, 1));

        let searches = fs::read_to_string(fixture.join("searches.yaml")).unwrap();
        let searches = YamlLoader::load_from_str(&searches).unwrap();
        for search_case in searches[0].as_vec().unwrap() {
            let query = search_case["query"].as_str().unwrap();
            let mut expected: Vec<String> = search_case["notes"]
                .as_vec()
                .unwrap()
                .iter()
                .map(|n| n.as_str().unwrap().to_owned())
                .collect();
            expected.sort();
            assert_eq!(search(&index, query), expected, "{query}");
        }
    }

    fn copy_tree(from: &Path, to: &Path) {
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                fs::create_dir_all(&target).unwrap();
                copy_tree(&entry.path(), &target);
            } else {
                fs::copy(entry.path(), target).unwrap();
            }
        }
    }

    #[test]
    fn the_index_follows_the_text_file() {
        let (_dir, vault) = vault();
        let mut index = Index::in_memory().unwrap();
        put_attachment(&vault);
        assert!(!vault.index_attachment_text(&mut index, PDF).unwrap());
        vault
            .write_attachment_text(PDF, &["Rechnung 4711"])
            .unwrap();
        assert!(vault.index_attachment_text(&mut index, PDF).unwrap());
        assert!(index.file_text_stamp(PDF).unwrap().is_some());
        assert!(!vault.index_attachment_text(&mut index, PDF).unwrap());
        fs::remove_file(vault.full_path(&format!("{PDF}.txt"))).unwrap();
        assert!(vault.index_attachment_text(&mut index, PDF).unwrap());
        assert_eq!(index.file_text_stamp(PDF).unwrap(), None);
    }
}
