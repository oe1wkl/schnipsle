// SPDX-License-Identifier: Apache-2.0
//! Documents shown in notes (format.md §5.5, ADR-0062).
//!
//! A PDF linked with the image syntax, `![Invoice](../attachments/ab/ab12….pdf)`,
//! is shown in its note: the app draws its pages. A plain link to a PDF,
//! `[Invoice](….pdf)`, stays a link. [`shown_documents`] finds the PDFs a
//! note shows, for the exports; the editor finds them in its own syntax tree
//! by the same rule ([`is_document_link`]).
//!
//! `PDFKit` reads a file by its path, not from bytes, so
//! [`Vault::with_linked_file`] gives it the path under file coordination.

use std::io;
use std::path::{Path, PathBuf};

use comrak::nodes::NodeValue;
use comrak::{Arena, parse_document};

use crate::attachments::{percent_decode, unbracket};
use crate::tags::parse_options;
use crate::vault::{Access, Result, Vault, VaultError, not_downloaded};

/// Whether an image with the destination `link`, as written, shows a PDF
/// (format.md §5.5): a relative path whose file name ends in `.pdf`, case
/// ignored, once a `?query` or `#fragment` is removed and the path is
/// percent-decoded. URLs and absolute paths never do.
#[must_use]
pub fn is_document_link(link: &str) -> bool {
    let link = unbracket(link);
    let path = link.split(['#', '?']).next().unwrap_or_default();
    let Some(path) = percent_decode(path) else {
        return false;
    };
    if path.starts_with('/') || path.contains(':') || path.contains('\\') {
        return false; // absolute, a URL or a Windows path
    }
    let name = path.rsplit('/').next().unwrap_or_default();
    name.len() > ".pdf".len()
        && name
            .get(name.len() - ".pdf".len()..)
            .is_some_and(|ext| ext.eq_ignore_ascii_case(".pdf"))
}

/// The destinations of the images in `markdown` that show a PDF, in order and
/// as comrak reads them (backslash escapes removed). Images in code, links to
/// PDFs and Obsidian's `![[file.pdf]]` are not among them.
#[must_use]
pub fn shown_documents(markdown: &str) -> Vec<String> {
    let arena = Arena::new();
    let root = parse_document(&arena, markdown, &parse_options());
    root.descendants()
        .filter_map(|node| match &node.data.borrow().value {
            NodeValue::Image(image) if is_document_link(&image.url) => Some(image.url.clone()),
            _ => None,
        })
        .collect()
}

impl Vault {
    /// The file a link in the note at `note_path` points to, resolved as
    /// [`Vault::read_linked_file`] resolves it, whether it is there, on this
    /// device or only in iCloud; for asking iCloud to download it.
    ///
    /// # Errors
    /// [`VaultError::InvalidPath`] as for [`Vault::read_linked_file`].
    pub fn linked_file(&self, note_path: &str, link: &str) -> Result<PathBuf> {
        Ok(self.full_path(&self.linked_path(note_path, link)?))
    }

    /// Runs `f` with the path of the file a link in the note at `note_path`
    /// points to, under file coordination, for readers that open a file
    /// themselves, such as `PDFKit` (ADR-0062). The link is resolved as
    /// [`Vault::read_linked_file`] resolves it.
    ///
    /// # Errors
    /// [`VaultError::InvalidPath`] as for [`Vault::read_linked_file`];
    /// [`VaultError::NotDownloaded`] for a file iCloud has not downloaded, a
    /// dataless file included, before anything reads it; an I/O error of kind
    /// `NotFound` if no file is there; whatever `f` returns.
    pub fn with_linked_file<T>(
        &self,
        note_path: &str,
        link: &str,
        f: impl FnMut(&Path) -> Result<T>,
    ) -> Result<T> {
        let path = self.linked_path(note_path, link)?;
        let full = self.full_path(&path);
        if not_downloaded(&full) {
            return Err(VaultError::NotDownloaded(path));
        }
        if !full.is_file() {
            return Err(VaultError::Io(io::Error::new(
                io::ErrorKind::NotFound,
                format!("{path} is not there"),
            )));
        }
        self.coordinated(Access::Read, &full, f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    use crate::layout::NOTES_DIR;

    #[test]
    fn a_pdf_is_told_by_its_file_name() {
        for shown in [
            "../attachments/ab/ab12.pdf",
            "Rechnung.PDF",
            "<Rechnung 2024.pdf>",
            "Rechnung%202024.pdf",
            "scan.pdf#page=2",
            "scan.pdf?x=1",
            "./a/b.Pdf",
        ] {
            assert!(is_document_link(shown), "{shown}");
        }
        for not_shown in [
            "https://example.com/a.pdf",
            "file:///a.pdf",
            "/abs/a.pdf",
            "a.pdf.png",
            ".pdf",
            "folder.pdf/",
            "a.pdfx",
            "a%2",
            "",
        ] {
            assert!(!is_document_link(not_shown), "{not_shown}");
        }
    }

    #[test]
    fn the_format_fixture_lists_the_shown_documents() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/format/5.5-pdf");
        let note = fs::read_to_string(dir.join("note.md")).unwrap();
        let expected = fs::read_to_string(dir.join("shown.txt")).unwrap();
        let expected: Vec<&str> = expected.lines().filter(|l| !l.is_empty()).collect();
        assert_eq!(shown_documents(&note), expected);
    }

    #[test]
    fn a_linked_file_is_given_by_its_path() {
        let root = tempfile::tempdir().unwrap();
        let vault = Vault::create(root.path()).unwrap();
        let notes = root.path().join(NOTES_DIR);
        fs::create_dir_all(notes.join("Papiere")).unwrap();
        fs::write(notes.join("Papiere/scan.pdf"), b"%PDF-1.4").unwrap();
        fs::write(notes.join("Papiere/n.md"), "![](scan.pdf)\n").unwrap();

        let read = vault
            .with_linked_file("Papiere/n.md", "scan.pdf", |path| Ok(fs::read(path)?))
            .unwrap();
        assert_eq!(read, b"%PDF-1.4");
        assert_eq!(
            vault.linked_file("Papiere/n.md", "scan.pdf").unwrap(),
            notes.join("Papiere/scan.pdf")
        );
        assert_eq!(
            vault.linked_file("Papiere/n.md", "cloud.pdf").unwrap(),
            notes.join("Papiere/cloud.pdf")
        );
        assert!(matches!(
            vault.linked_file("Papiere/n.md", "https://example.com/x.pdf"),
            Err(VaultError::InvalidPath(_))
        ));

        let missing = vault.with_linked_file("Papiere/n.md", "gone.pdf", |_| Ok(()));
        assert!(
            matches!(&missing, Err(VaultError::Io(e)) if e.kind() == io::ErrorKind::NotFound),
            "{missing:?}"
        );
        let outside = vault.with_linked_file("Papiere/n.md", "../../../x.pdf", |_| Ok(()));
        assert!(matches!(outside, Err(VaultError::InvalidPath(_))));

        fs::write(notes.join("Papiere/.cloud.pdf.icloud"), b"").unwrap();
        let cloud = vault.with_linked_file("Papiere/n.md", "cloud.pdf", |_| Ok(()));
        assert!(
            matches!(&cloud, Err(VaultError::NotDownloaded(p)) if p == "notes/Papiere/cloud.pdf"),
            "{cloud:?}"
        );
    }

    /// Files below `dir`, as paths relative to `root` with `/`.
    fn files_below(root: &Path, dir: &Path, found: &mut Vec<String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files_below(root, &path, found);
            } else {
                let relative = path.strip_prefix(root).unwrap();
                found.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }

    /// The text files of format.md §6 (ADR-0063) until the app reads and
    /// writes them: the fixture follows the rules, and `searches.yaml` agrees
    /// with its notes and text files.
    #[test]
    fn the_text_fixture_follows_the_format() {
        use std::collections::BTreeSet;
        use unicode_normalization::is_nfc;
        use yaml_rust2::YamlLoader;

        use crate::attachments::attachment_hash;
        use crate::index::analyze;
        use crate::vault::sha256_hex;

        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/format/6-document-text");
        let mut files = Vec::new();
        files_below(&root, &root, &mut files);
        files.sort();

        let mut texts = std::collections::HashMap::new();
        for file in files.iter().filter(|f| f.starts_with("attachments/")) {
            if let Some(hash) = attachment_hash(file) {
                assert_eq!(
                    sha256_hex(&fs::read(root.join(file)).unwrap()),
                    hash,
                    "{file}"
                );
                continue;
            }
            let Some(attachment) = file.strip_suffix(".txt") else {
                assert!(
                    file.strip_suffix(".yaml")
                        .is_some_and(|a| attachment_hash(a).is_some()),
                    "{file} is neither attachment nor sidecar"
                );
                continue;
            };
            assert!(
                attachment_hash(attachment).is_some(),
                "{file} has no attachment"
            );
            assert!(
                files.iter().any(|f| f == attachment),
                "{file} has no attachment"
            );
            let bytes = fs::read(root.join(file)).unwrap();
            assert!(
                !bytes.starts_with(b"\xEF\xBB\xBF"),
                "{file}: byte order mark"
            );
            let text = String::from_utf8(bytes).expect("UTF-8");
            assert!(is_nfc(&text), "{file}: not NFC");
            assert!(!text.contains('\r'), "{file}: line endings other than LF");
            assert!(
                text.chars().any(|c| !c.is_whitespace()),
                "{file}: a text file without text"
            );
            texts.insert(attachment.to_owned(), text.to_lowercase());
        }
        // The invoice has its text, two pages; the drawing has no text and no file.
        let invoice =
            "attachments/d7/d7722ea22d04ddfd70c3324d4f086d6fe33b76d42510335ce76df47bf8a18ee4.pdf";
        assert_eq!(texts.keys().collect::<Vec<_>>(), [invoice]);
        assert_eq!(texts[invoice].matches('\u{c}').count(), 1);

        let notes: Vec<(String, String, Vec<String>)> = files
            .iter()
            .filter(|f| f.starts_with("notes/"))
            .map(|path| {
                let facts = analyze(path, &fs::read_to_string(root.join(path)).unwrap());
                let own = format!("{}\n{}", facts.title, facts.body).to_lowercase();
                let linked = facts.files.into_iter().map(|f| f.path).collect();
                (path.clone(), own, linked)
            })
            .collect();
        let searches = fs::read_to_string(root.join("searches.yaml")).unwrap();
        let searches = YamlLoader::load_from_str(&searches).unwrap();
        let searches = searches[0].as_vec().unwrap();
        assert!(!searches.is_empty());
        for search in searches {
            let query = search["query"].as_str().unwrap();
            let expected: BTreeSet<String> = search["notes"]
                .as_vec()
                .unwrap()
                .iter()
                .map(|n| format!("notes/{}", n.as_str().unwrap()))
                .collect();
            let found: BTreeSet<String> = notes
                .iter()
                .filter(|(_, own, linked)| {
                    own.contains(query)
                        || linked
                            .iter()
                            .any(|f| texts.get(f).is_some_and(|t| t.contains(query)))
                })
                .map(|(path, _, _)| path.clone())
                .collect();
            assert_eq!(found, expected, "{query}");
        }
    }
}
