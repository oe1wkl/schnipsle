// SPDX-License-Identifier: Apache-2.0
//! Quick capture (ADR-0064): every way in (the clipboard, files given to the
//! app, the quick entry panel, Services, a link, the share extension) collects
//! a title, text, a URL, files and tags and hands them to [`Vault::capture`],
//! which writes an ordinary note in `notes/` with the vault's inbox tag.
//!
//! [`Vault::capture_file`] makes a document note from one file given to the
//! app on its own: titled after the file, `created` at the file's date, and a
//! Markdown or text file with its text instead of an attachment.
//!
//! [`Draft`] is what the quick entry panel holds, kept on the device until it
//! is saved as a note or discarded. [`NewLink`] reads a `schnipsle://new`
//! link, which only fills in the panel.
//!
//! The attachments are stored first, then the note, which is written
//! atomically and never over another file (format.md §10). If the note
//! cannot be written, the caller still has what was captured; attachments
//! already stored stay, and are stored once if the capture is tried again.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use crate::front_matter;
use crate::names::{NewNote, create_unique, slug};
use crate::stamp::{new_ulid, now_ms};
use crate::tags::{extract_tags, is_tag_name, tags_not_in, typed_tags, with_tag_line};
use crate::vault::{Result, SavedNote, TempFile, Vault, created_ms, title_of};

/// Files whose text becomes the note's text (ADR-0064 rule 3).
const TEXT_EXTENSIONS: &[&str] = &["md", "markdown", "txt"];

/// The longest first line that is a captured note's title as it is; a longer
/// one gets a short title made from it (ADR-0064 rule 1, amended 2026-12-13).
const LONGEST_TITLE: usize = 60;

/// The note path the attachments' links are made for: every captured note
/// is in `notes/` itself, so the links are the same whatever its name.
const LINK_BASE: &str = "capture.md";

/// What a way in collects (ADR-0064 rule 1). Everything is optional, but a
/// capture needs at least a title, text, a URL or a file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Capture {
    /// A title from outside the text (the panel's title field, a file's name,
    /// a link's `title`), written as `# Title` on the first line.
    pub title: Option<String>,
    /// The text, as typed or copied.
    pub text: Option<String>,
    /// A web address, written as `<…>` on a line of its own.
    pub url: Option<String>,
    /// Files stored as attachments and linked, each on a line of its own.
    pub files: Vec<CapturedFile>,
    /// Tags without `#`, each a tag by format.md §5.3, as from
    /// [`crate::tags::typed_tags`].
    pub tags: Vec<String>,
    /// Whether the vault's inbox tag goes first on the tag line.
    pub inbox: bool,
    /// `created` in ms since the epoch, if earlier than now; else now.
    pub created_ms: Option<u64>,
}

impl Capture {
    /// The document note of one file on its own (ADR-0064 rule 3): titled
    /// after the file, `created` at its date; a Markdown or text file in
    /// UTF-8 gives the note its text.
    pub(crate) fn of_file(file: CapturedFile) -> Self {
        let text = file
            .extension()
            .filter(|ext| TEXT_EXTENSIONS.contains(&ext.as_str()))
            .and_then(|_| std::str::from_utf8(&file.bytes).ok());
        let created_ms = file.created_ms;
        match text {
            // The file's name, unless the text starts with a short line.
            Some(text) => Self {
                title: (text.trim().is_empty() || short_title(text).is_some())
                    .then(|| file.stem().to_owned()),
                text: Some(text.to_owned()),
                created_ms,
                ..Self::default()
            },
            None => Self {
                title: Some(file.stem().to_owned()),
                files: vec![file],
                created_ms,
                ..Self::default()
            },
        }
    }
}

/// A file to capture: its name, its content and its date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedFile {
    /// The file's name, with its extension, e.g. `Rechnung Huber.pdf`.
    pub name: String,
    /// Its content.
    pub bytes: Vec<u8>,
    /// When it was made, in ms since the epoch, if known.
    pub created_ms: Option<u64>,
}

impl CapturedFile {
    /// The file at `path`, with its creation date (its modification date
    /// where the file system records none).
    ///
    /// # Errors
    /// I/O errors, and a path that is a folder or has no name.
    pub fn read(path: &Path) -> io::Result<Self> {
        if path.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::IsADirectory,
                path.display().to_string(),
            ));
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "a file without a name"))?;
        Ok(Self {
            name,
            bytes: fs::read(path)?,
            created_ms: Some(created_ms(path)),
        })
    }

    /// The name without its extension: the title of its note.
    #[must_use]
    pub fn stem(&self) -> &str {
        match self.name.rsplit_once('.') {
            Some((stem, _)) if !stem.is_empty() => stem,
            _ => &self.name,
        }
    }

    fn extension(&self) -> Option<String> {
        let (stem, ext) = self.name.rsplit_once('.')?;
        (!stem.is_empty()).then(|| ext.to_ascii_lowercase())
    }
}

/// A note just captured. Serialized with camelCase names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Captured {
    /// Path relative to `notes/`.
    pub path: String,
    /// The note's title (format.md §5.2).
    pub title: String,
    /// What was written.
    pub saved: SavedNote,
    /// Attachments of this note the vault had already, relative to the vault
    /// root: other notes may link to them (ADR-0064 rule 3).
    pub known_attachments: Vec<String>,
}

impl Vault {
    /// Writes one note from `capture` (ADR-0064 rules 1, 2 and 4).
    ///
    /// # Errors
    /// [`VaultError::ReadOnly`](crate::VaultError::ReadOnly); an
    /// [`io::ErrorKind::InvalidInput`] error if there is nothing to capture
    /// or a tag is not a tag, before anything is written; the errors of
    /// [`Vault::add_attachment`] and of writing the note.
    pub fn capture(&self, capture: &Capture) -> Result<Captured> {
        self.check_writable()?;
        if let Some(tag) = capture.tags.iter().find(|t| !is_tag_name(t)) {
            return Err(invalid(not_a_tag(tag)));
        }
        let title = capture
            .title
            .as_deref()
            .map(one_line)
            .filter(|t| !t.is_empty());
        let text = capture
            .text
            .as_deref()
            .map(clean_text)
            .filter(|t| !t.trim().is_empty());
        // A paragraph is no title: a long first line gets a short one.
        let title = title.or_else(|| text.as_deref().and_then(short_title));
        let url = capture
            .url
            .as_deref()
            .map(str::trim)
            .filter(|u| !u.is_empty());
        if title.is_none() && text.is_none() && url.is_none() && capture.files.is_empty() {
            return Err(invalid("nothing to capture".to_owned()));
        }
        let inbox = if capture.inbox {
            self.settings()?.inbox_tag().map(str::to_owned)
        } else {
            None
        };

        let mut known = Vec::new();
        let mut files = Vec::new();
        for file in &capture.files {
            let added = self.add_attachment(LINK_BASE, &file.name, &file.bytes)?;
            if added.known {
                known.push(added.path);
            }
            files.push(added.markdown);
        }

        // Title, URL, text, files; without a title the text comes first, so
        // that its first line is the title (ADR-0064 rule 1).
        let mut parts = Vec::new();
        let text = text.map(|t| t.trim_end_matches('\n').to_owned());
        let url = url.map(url_line);
        if let Some(title) = &title {
            parts.push(format!("# {}", heading(title)));
            parts.extend(url);
            parts.extend(text);
        } else {
            parts.extend(text);
            parts.extend(url);
        }
        parts.extend(files);
        let mut body = parts.join("\n\n");
        body.push('\n');
        if front_matter::block(&body).is_some() && front_matter::get(&body, "id").is_some() {
            // A copy of a note must not carry its id (format.md §4).
            body = front_matter::set(&body, "id", &new_ulid()?);
        }
        let tags = tags_not_in(&body, inbox.into_iter().chain(capture.tags.iter().cloned()));
        let body = with_tag_line(&body, &tags);

        let now = now_ms();
        let created = capture.created_ms.filter(|ms| *ms < now).unwrap_or(now);
        let stem = slug(&title_of(&body, "note"));
        let NewNote { path, saved } = create_unique("", &stem, |path| {
            self.create_note_dated(path, &body, created)
        })?;
        Ok(Captured {
            title: title_of(&saved.text, note_stem(&path)),
            path,
            saved,
            known_attachments: known,
        })
    }

    /// Writes a document note from one file given to the app on its own
    /// (ADR-0064 rule 3): titled after the file, `created` at its date; a
    /// Markdown or text file in UTF-8 becomes a note with its text.
    ///
    /// # Errors
    /// As for [`Vault::capture`].
    pub fn capture_file(
        &self,
        file: &CapturedFile,
        tags: &[String],
        inbox: bool,
    ) -> Result<Captured> {
        self.capture(&Capture {
            tags: tags.to_vec(),
            inbox,
            ..Capture::of_file(file.clone())
        })
    }
}

/// What the quick entry panel holds (ADR-0064 rule 6): kept on this device
/// while the panel is closed and after the app quits, until it is saved as a
/// note or discarded. Stored as JSON with camelCase names.
///
/// Files dropped on the panel are copied into a folder of the panel's own
/// ([`Draft::stage`]), so the draft has them even if the originals move or
/// go; the copies are removed once the draft no longer holds them
/// ([`Draft::tidy`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Draft {
    /// The title field.
    pub title: String,
    /// The text field.
    pub text: String,
    /// The tags field as typed, such as `#inbox #funk`; it starts with the
    /// vault's inbox tag, which can be removed for one note.
    pub tags: String,
    /// The files dropped on the panel: the paths of their copies.
    pub files: Vec<PathBuf>,
    /// The web address a link brought ([`NewLink`]); empty if none.
    pub url: String,
}

impl Draft {
    /// The draft kept in `file`; `None` if there is none.
    ///
    /// # Errors
    /// I/O errors other than a missing file; [`io::ErrorKind::InvalidData`]
    /// if the file is not a draft.
    pub fn load(file: &Path) -> io::Result<Option<Self>> {
        match fs::read(file) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Keeps the draft in `file`, written atomically, creating its folder.
    ///
    /// # Errors
    /// I/O errors; the file stays as it was.
    pub fn save(&self, file: &Path) -> io::Result<()> {
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut text = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        text.push('\n');
        TempFile::write(file, text.as_bytes())?.replace(file)
    }

    /// Removes the draft kept in `file`, if there is one.
    ///
    /// # Errors
    /// I/O errors other than a missing file.
    pub fn remove(file: &Path) -> io::Result<()> {
        match fs::remove_file(file) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// Keeps a copy of a file for a draft in `dir`, the panel's own folder,
    /// as `dir/<new id>/<name>`, and returns the copy's path.
    ///
    /// # Errors
    /// I/O errors; [`io::ErrorKind::InvalidInput`] for a name that is no
    /// file name.
    pub fn stage(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
        let name = Path::new(name)
            .file_name()
            .filter(|n| n.to_string_lossy() == name)
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("{name:?} is no file name"),
                )
            })?;
        let folder = dir.join(new_ulid()?);
        fs::create_dir_all(&folder)?;
        let path = folder.join(name);
        fs::write(&path, bytes)?;
        Ok(path)
    }

    /// Like [`Draft::stage`], for the file at `source`.
    ///
    /// # Errors
    /// I/O errors, and a path that is a folder or has no name.
    pub fn stage_file(dir: &Path, source: &Path) -> io::Result<PathBuf> {
        if source.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::IsADirectory,
                source.display().to_string(),
            ));
        }
        let name = source
            .file_name()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "a file without a name"))?;
        let folder = dir.join(new_ulid()?);
        fs::create_dir_all(&folder)?;
        let path = folder.join(name);
        if let Err(e) = fs::copy(source, &path) {
            let _ = fs::remove_dir_all(&folder);
            return Err(e);
        }
        Ok(path)
    }

    /// Removes a copy made by [`Draft::stage`]. A path that is not such a
    /// copy in `dir` is left alone.
    ///
    /// # Errors
    /// I/O errors other than a copy already gone.
    pub fn unstage(dir: &Path, path: &Path) -> io::Result<()> {
        match path.parent() {
            Some(folder) if is_staged(dir, path) => remove_folder(folder),
            _ => Ok(()),
        }
    }

    /// Reads a copy made by [`Draft::stage`], such as a picture the panel
    /// shows small.
    ///
    /// # Errors
    /// I/O errors; [`io::ErrorKind::InvalidInput`] for a path that is not
    /// such a copy in `dir`.
    pub fn read_staged(dir: &Path, path: &Path) -> io::Result<Vec<u8>> {
        if !is_staged(dir, path) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{} is not a file on the panel", path.display()),
            ));
        }
        fs::read(path)
    }

    /// Removes the copies in `dir` that the draft does not hold, such as
    /// all of them once it is saved or discarded.
    ///
    /// # Errors
    /// I/O errors.
    pub fn tidy(&self, dir: &Path) -> io::Result<()> {
        let entries = match fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        for entry in entries {
            let folder = entry?.path();
            if !self.files.iter().any(|f| f.parent() == Some(&folder)) {
                remove_folder(&folder)?;
            }
        }
        Ok(())
    }

    /// Whether there is something to save: a title, text or a file. Tags
    /// alone are not a note.
    #[must_use]
    pub fn has_content(&self) -> bool {
        !self.title.trim().is_empty()
            || !self.text.trim().is_empty()
            || !self.url.trim().is_empty()
            || !self.files.is_empty()
    }

    /// What [`Vault::capture`] writes from the draft: its fields, its tags as
    /// typed (the inbox tag only if the field still has it), and its files
    /// read from disk.
    ///
    /// # Errors
    /// [`io::ErrorKind::InvalidInput`] if a tag is not a tag; the errors of
    /// [`CapturedFile::read`], with the file's path in the message.
    pub fn capture(&self) -> io::Result<Capture> {
        let tags = typed_tags(&self.tags)
            .map_err(|tag| io::Error::new(io::ErrorKind::InvalidInput, not_a_tag(&tag)))?;
        let files = self
            .files
            .iter()
            .map(|path| {
                CapturedFile::read(path)
                    .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))
            })
            .collect::<io::Result<Vec<_>>>()?;
        let field = |value: &str| (!value.trim().is_empty()).then(|| value.to_owned());
        Ok(Capture {
            title: field(&self.title),
            text: field(&self.text),
            url: field(&self.url),
            files,
            tags,
            inbox: false,
            created_ms: None,
        })
    }
}

/// The scheme of the links the app takes (ADR-0064 rule 8).
pub const LINK_SCHEME: &str = "schnipsle";

/// What a `schnipsle://new` link brings (ADR-0064 rule 8): a title, text, a
/// web address and tags, for the quick entry panel to show. Any web page can
/// open such a link, so it only fills in the panel, which writes nothing
/// before the user's Save, and it never names a file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewLink {
    /// The `title` parameter, on one line.
    pub title: String,
    /// The `text` parameter, with its line endings made LF.
    pub text: String,
    /// The `url` parameter.
    pub url: String,
    /// The `tags` parameter for the panel's tags field: its words, separated
    /// by spaces or commas, each with its `#` (`radio, #funk` gives
    /// `#radio #funk`). The panel checks them on Save, as typed tags.
    pub tags: String,
}

impl NewLink {
    /// Reads `schnipsle://new?title=…&text=…&url=…&tags=…`, each parameter
    /// optional, its value percent-encoded with `+` for a space. Other
    /// parameters are ignored, and of one given twice the first counts.
    /// `None` for any other link.
    #[must_use]
    pub fn parse(link: &str) -> Option<Self> {
        let (scheme, rest) = link.split_once(':')?;
        if !scheme.eq_ignore_ascii_case(LINK_SCHEME) {
            return None;
        }
        let rest = rest.split_once('#').map_or(rest, |(before, _)| before);
        let (target, query) = rest.split_once('?').unwrap_or((rest, ""));
        let target = target.strip_prefix("//").unwrap_or(target);
        if !target.trim_end_matches('/').eq_ignore_ascii_case("new") {
            return None;
        }
        let mut link = Self::default();
        let mut seen = Vec::new();
        for pair in query.split('&') {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            let name = decode(name);
            let field = match name.as_str() {
                "title" => &mut link.title,
                "text" => &mut link.text,
                "url" => &mut link.url,
                "tags" => &mut link.tags,
                _ => continue,
            };
            if !seen.contains(&name) {
                *field = decode(value);
                seen.push(name);
            }
        }
        link.title = one_line(&link.title);
        link.text = link.text.replace("\r\n", "\n").replace('\r', "\n");
        link.url = String::from(link.url.trim());
        link.tags = link
            .tags
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|word| !word.is_empty() && *word != "#")
            .map(|word| {
                if word.starts_with('#') {
                    word.to_owned()
                } else {
                    format!("#{word}")
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        Some(link)
    }
}

/// A percent-encoded value of a link's query, `+` a space; bytes that are no
/// UTF-8 become U+FFFD.
fn decode(value: &str) -> String {
    percent_encoding::percent_decode_str(&value.replace('+', " "))
        .decode_utf8_lossy()
        .into_owned()
}

/// Whether `path` is `dir/<id>/<name>`, as [`Draft::stage`] makes them; no
/// `..` leads out of `dir`.
fn is_staged(dir: &Path, path: &Path) -> bool {
    path.strip_prefix(dir).is_ok_and(|rest| {
        let parts: Vec<_> = rest.components().collect();
        parts.len() == 2 && parts.iter().all(|c| matches!(c, Component::Normal(_)))
    })
}

/// Removes `folder` with what is in it, or a file at its place; nothing if
/// it is gone.
fn remove_folder(folder: &Path) -> io::Result<()> {
    let removed = if folder.is_dir() {
        fs::remove_dir_all(folder)
    } else {
        fs::remove_file(folder)
    };
    match removed {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn invalid(message: String) -> crate::VaultError {
    io::Error::new(io::ErrorKind::InvalidInput, message).into()
}

fn not_a_tag(tag: &str) -> String {
    format!("#{tag} is not a tag: use letters, digits, _, - and / between levels")
}

/// `title` on one line, without spaces around it.
fn one_line(title: &str) -> String {
    title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .nfc()
        .collect()
}

/// A short title for text whose first line is too long to be one
/// ([`LONGEST_TITLE`]): its first sentence if that is short enough, else its
/// first words and "…". `None` if the first line is short, or a heading.
fn short_title(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    if line.starts_with('#') || line.chars().count() <= LONGEST_TITLE {
        return None;
    }
    let line = one_line(line);
    if let Some(sentence) = first_sentence(&line) {
        return Some(sentence.to_owned());
    }
    let mut title = String::new();
    for word in line.split_whitespace() {
        let longer = title.chars().count() + usize::from(!title.is_empty()) + word.chars().count();
        if longer >= LONGEST_TITLE {
            break;
        }
        if !title.is_empty() {
            title.push(' ');
        }
        title.push_str(word);
    }
    if title.is_empty() {
        // One long word, such as an address.
        title = line.chars().take(LONGEST_TITLE - 1).collect();
    }
    let title = title.trim_end_matches([',', ';', ':', '-', '–', '—']);
    Some(format!("{}…", title.trim_end()))
}

/// The first sentence of `line`, if it ends before [`LONGEST_TITLE`] with
/// `.`, `!` or `?` and a space, and has at least two words (so `z. B.` or
/// `Dr.` is none). Without its full stop.
fn first_sentence(line: &str) -> Option<&str> {
    let end = line
        .char_indices()
        .zip(line.chars().skip(1))
        .find(|((_, c), next)| matches!(c, '.' | '!' | '?') && next.is_whitespace())
        .map(|((i, c), _)| i + c.len_utf8())?;
    let sentence = line[..end].strip_suffix('.').unwrap_or(&line[..end]);
    (sentence.chars().count() <= LONGEST_TITLE && sentence.split_whitespace().count() >= 2)
        .then_some(sentence)
}

/// `text` without a byte order mark, with LF line endings, in NFC.
fn clean_text(text: &str) -> String {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .nfc()
        .collect()
}

/// `title` for a heading: a `#` that would start a tag is escaped, so a
/// title such as `Rechnung #A1` does not tag the note (format.md §5.3).
fn heading(title: &str) -> String {
    if extract_tags(&format!("# {title}")).is_empty() {
        title.to_owned()
    } else {
        title.replace('#', "\\#")
    }
}

/// A web address as a link: bare for `http` and `https` (format.md §5.1
/// links them), so that it reads well as a title; in `<…>` for other schemes
/// or one that ends in punctuation, which a bare link would leave out; as it
/// came if it is no address (no scheme, or spaces or angle brackets).
fn url_line(url: &str) -> String {
    let scheme = url.split_once(':').is_some_and(|(scheme, rest)| {
        !rest.is_empty()
            && scheme
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    });
    if !scheme || url.contains(|c: char| c.is_whitespace() || c == '<' || c == '>') {
        return url.to_owned();
    }
    let web = url.starts_with("https://") || url.starts_with("http://");
    let clean_end = !url.ends_with(|c: char| c.is_ascii_punctuation() && c != '/');
    if web && clean_end {
        url.to_owned()
    } else {
        format!("<{url}>")
    }
}

/// `a/Note.md` → `Note`.
fn note_stem(path: &str) -> &str {
    let name = path.rsplit_once('/').map_or(path, |(_, name)| name);
    name.strip_suffix(".md").unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Change;
    use crate::stamp::rfc3339_utc;

    fn vault() -> (tempfile::TempDir, Vault) {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::create(dir.path()).unwrap();
        (dir, vault)
    }

    fn body(captured: &Captured) -> &str {
        front_matter::body(&captured.saved.text)
    }

    fn file(name: &str, bytes: &[u8]) -> CapturedFile {
        CapturedFile {
            name: name.to_owned(),
            bytes: bytes.to_vec(),
            created_ms: None,
        }
    }

    #[test]
    fn a_note_from_text_and_a_url_gets_the_inbox_tag() {
        let (_dir, vault) = vault();
        let captured = vault
            .capture(&Capture {
                text: Some("Antenna test\r\nSWR 1.2 #radio\r\n".to_owned()),
                url: Some("https://example.org/dipol".to_owned()),
                inbox: true,
                ..Capture::default()
            })
            .unwrap();
        // Without a title, the text comes first and gives the title.
        assert_eq!(
            body(&captured),
            "Antenna test\nSWR 1.2 #radio\n\nhttps://example.org/dipol\n\n#inbox\n"
        );
        assert_eq!(captured.path, "antenna-test.md");
        assert_eq!(captured.title, "Antenna test");
        // A web address alone is the title.
        let link = vault
            .capture(&Capture {
                url: Some(" https://example.org/dipol ".to_owned()),
                ..Capture::default()
            })
            .unwrap();
        assert_eq!(body(&link), "https://example.org/dipol\n");
        assert_eq!(link.title, "https://example.org/dipol");
        for key in ["id", "created", "modified"] {
            assert!(
                front_matter::get(&captured.saved.text, key).is_some(),
                "{key}"
            );
        }
        assert_eq!(
            vault.read_note(&captured.path).unwrap().text,
            captured.saved.text
        );
    }

    #[test]
    fn title_text_files_and_tags_in_their_order() {
        let (_dir, vault) = vault();
        let captured = vault
            .capture(&Capture {
                title: Some("  Funk\n  am Berg ".to_owned()),
                text: Some("Notizen #Funk\n".to_owned()),
                files: vec![
                    file("Plan.pdf", b"%PDF-1.4 plan"),
                    file("Log.csv", b"a,b\n"),
                ],
                tags: vec!["funk".to_owned(), "Radio/QRP".to_owned()],
                inbox: true,
                ..Capture::default()
            })
            .unwrap();
        let pdf = "../attachments/".to_owned();
        let text = body(&captured);
        assert!(
            text.starts_with("# Funk am Berg\n\nNotizen #Funk\n\n![Plan.pdf]("),
            "{text}"
        );
        assert!(text.contains(&pdf));
        assert!(
            text.contains(".pdf)\n\n[Log.csv](../attachments/"),
            "{text}"
        );
        // The text has #Funk already: the tag line leaves out funk.
        assert!(text.ends_with(".csv)\n\n#inbox #Radio/QRP\n"), "{text}");
        assert_eq!(captured.path, "funk-am-berg.md");
        assert_eq!(captured.title, "Funk am Berg");
        assert!(captured.known_attachments.is_empty());
    }

    #[test]
    fn a_long_first_line_gets_a_short_title() {
        let (_dir, vault) = vault();
        let capture = |text: &str| {
            vault
                .capture(&Capture {
                    text: Some(text.to_owned()),
                    url: Some("https://example.org/funk".to_owned()),
                    ..Capture::default()
                })
                .unwrap()
        };
        // Its first sentence, as a heading above the whole text and the URL.
        let sentence = capture(
            "Die Antenne hängt am Balkon. Sie ist zweimal zehn Meter lang und braucht einen Tuner.",
        );
        assert_eq!(
            body(&sentence),
            "# Die Antenne hängt am Balkon\n\nhttps://example.org/funk\n\n\
             Die Antenne hängt am Balkon. Sie ist zweimal zehn Meter lang und braucht einen Tuner.\n"
        );
        assert_eq!(sentence.title, "Die Antenne hängt am Balkon");
        assert_eq!(sentence.path, "die-antenne-hängt-am-balkon.md");
        // Else its first words, up to the limit.
        let words = capture(
            "z. B. eine lange Zeile ohne frühes Satzende, die viel zu lang für einen Titel ist und weitergeht",
        );
        assert_eq!(
            words.title,
            "z. B. eine lange Zeile ohne frühes Satzende, die viel zu…"
        );
        assert!(words.title.chars().count() <= LONGEST_TITLE);
        // One long word is cut.
        let word = capture(&"x".repeat(80));
        assert_eq!(word.title, format!("{}…", "x".repeat(LONGEST_TITLE - 1)));
        // A short first line, or a heading, is the title as it is.
        let short = capture(
            "Kurze Zeile\nund dann ein sehr langer zweiter Absatz, der kein Titel sein soll, nie.",
        );
        assert_eq!(short.title, "Kurze Zeile");
        let heading = capture(&format!("# {}", "Lange Überschrift ".repeat(5)));
        assert!(
            body(&heading).starts_with("# Lange Überschrift Lange"),
            "{}",
            body(&heading)
        );
        // A title from outside is kept.
        let given = vault
            .capture(&Capture {
                title: Some("Balkon".to_owned()),
                text: Some(
                    "Die Antenne hängt am Balkon. Sie ist zweimal zehn Meter lang, mit Tuner."
                        .to_owned(),
                ),
                ..Capture::default()
            })
            .unwrap();
        assert_eq!(given.title, "Balkon");
    }

    #[test]
    fn the_vaults_inbox_tag_another_or_none() {
        let (_dir, vault) = vault();
        let capture = |inbox| Capture {
            text: Some("Hallo".to_owned()),
            tags: vec!["x".to_owned()],
            inbox,
            ..Capture::default()
        };
        assert!(body(&vault.capture(&capture(false)).unwrap()).ends_with("Hallo\n\n#x\n"));
        vault
            .edit_settings(&[Change::CaptureTag(Some("Eingang".to_owned()))])
            .unwrap();
        assert!(body(&vault.capture(&capture(true)).unwrap()).ends_with("\n\n#Eingang #x\n"));
        vault
            .edit_settings(&[Change::CaptureTag(Some(String::new()))])
            .unwrap();
        assert!(body(&vault.capture(&capture(true)).unwrap()).ends_with("Hallo\n\n#x\n"));
    }

    #[test]
    fn nothing_or_a_bad_tag_writes_nothing() {
        let (dir, vault) = vault();
        assert!(vault.capture(&Capture::default()).is_err());
        let blank = Capture {
            title: Some(" ".to_owned()),
            text: Some("\n\n".to_owned()),
            ..Capture::default()
        };
        assert!(vault.capture(&blank).is_err());
        let bad = Capture {
            text: Some("Hallo".to_owned()),
            files: vec![file("a.pdf", b"%PDF")],
            tags: vec!["two words".to_owned()],
            ..Capture::default()
        };
        assert!(vault.capture(&bad).is_err());
        let notes = fs::read_dir(dir.path().join("notes")).unwrap().count();
        assert_eq!(notes, 0);
        assert!(!dir.path().join("attachments").exists());
    }

    #[test]
    fn a_name_that_is_taken_gets_a_number() {
        let (_dir, vault) = vault();
        let capture = Capture {
            title: Some("Einkauf".to_owned()),
            ..Capture::default()
        };
        assert_eq!(vault.capture(&capture).unwrap().path, "einkauf.md");
        assert_eq!(vault.capture(&capture).unwrap().path, "einkauf-2.md");
    }

    #[test]
    fn a_title_does_not_tag_the_note() {
        let (_dir, vault) = vault();
        let captured = vault
            .capture(&Capture {
                title: Some("Rechnung #A1".to_owned()),
                ..Capture::default()
            })
            .unwrap();
        assert_eq!(body(&captured), "# Rechnung \\#A1\n");
        assert!(extract_tags(body(&captured)).is_empty());
        // A # that starts no tag stays as it is.
        let captured = vault
            .capture(&Capture {
                title: Some("Kanal # 5".to_owned()),
                ..Capture::default()
            })
            .unwrap();
        assert_eq!(body(&captured), "# Kanal # 5\n");
    }

    #[test]
    fn a_web_address_or_text_that_only_looks_like_one() {
        assert_eq!(url_line("https://a.org/x?y=1#z"), "https://a.org/x?y=1#z");
        assert_eq!(url_line("https://a.org/"), "https://a.org/");
        // A fragment in a bare link is no tag.
        assert!(extract_tags(&url_line("https://a.org/x#Antennen")).is_empty());
        assert_eq!(
            url_line("https://de.wikipedia.org/wiki/X_(Y)"),
            "<https://de.wikipedia.org/wiki/X_(Y)>"
        );
        assert_eq!(url_line("mailto:dl@oe1.at"), "<mailto:dl@oe1.at>");
        assert_eq!(url_line("www.example.org"), "www.example.org");
        assert_eq!(url_line("https://a.org/x y"), "https://a.org/x y");
        assert_eq!(url_line("1:2"), "1:2");
    }

    #[test]
    fn a_document_note_from_a_pdf() {
        let (_dir, vault) = vault();
        let pdf = CapturedFile {
            name: "Rechnung Huber.pdf".to_owned(),
            bytes: b"%PDF-1.4 Huber".to_vec(),
            created_ms: Some(1_546_300_800_000), // 2019-01-01
        };
        let captured = vault.capture_file(&pdf, &[], true).unwrap();
        let text = body(&captured);
        assert!(text.starts_with("# Rechnung Huber\n\n![Rechnung Huber.pdf](../attachments/"));
        assert!(text.ends_with(".pdf)\n\n#inbox\n"), "{text}");
        assert_eq!(captured.path, "rechnung-huber.md");
        assert_eq!(
            front_matter::get(&captured.saved.text, "created").as_deref(),
            Some(rfc3339_utc(1_546_300_800_000).as_str())
        );
        assert_ne!(
            front_matter::get(&captured.saved.text, "modified"),
            front_matter::get(&captured.saved.text, "created")
        );
        assert!(captured.known_attachments.is_empty());

        // The same file again: a note of its own, its attachment known.
        let again = vault.capture_file(&pdf, &[], true).unwrap();
        assert_eq!(again.path, "rechnung-huber-2.md");
        assert_eq!(again.known_attachments.len(), 1);
        assert!(again.known_attachments[0].starts_with("attachments/"));

        // A date in the future is no date: created is now.
        let later = CapturedFile {
            name: "Später.pdf".to_owned(),
            created_ms: Some(now_ms() + 86_400_000),
            ..pdf
        };
        let captured = vault.capture_file(&later, &[], true).unwrap();
        let created = front_matter::get(&captured.saved.text, "created").unwrap();
        assert!(created <= rfc3339_utc(now_ms()), "{created}");
    }

    #[test]
    fn a_markdown_file_gives_its_text() {
        let (_dir, vault) = vault();
        let md = file(
            "Notiz.md",
            b"\xef\xbb\xbf---\r\nid: 01JABCDEFGHJKMNPQRSTVWXYZ0\r\naliases: x\r\n---\r\n# Antennen\r\n\r\nDipol\r\n",
        );
        let captured = vault.capture_file(&md, &["funk".to_owned()], true).unwrap();
        let text = &captured.saved.text;
        // Its own keys stay, but not the id of the note it may be a copy of.
        assert_ne!(
            front_matter::get(text, "id").as_deref(),
            Some("01JABCDEFGHJKMNPQRSTVWXYZ0")
        );
        assert_eq!(front_matter::get(text, "aliases").as_deref(), Some("x"));
        assert_eq!(body(&captured), "# Antennen\n\nDipol\n\n#inbox #funk\n");
        assert_eq!(captured.path, "antennen.md");

        // An empty text file gets its name as the title.
        let empty = vault
            .capture_file(&file("Leer.txt", b" \n"), &[], false)
            .unwrap();
        assert_eq!(body(&empty), "# Leer\n");
        // Text that starts with a paragraph gets its name as the title too.
        let paragraph =
            "Ein langer erster Absatz ohne Zeilenumbruch, der als Titel viel zu lang wäre.\n";
        let long = vault
            .capture_file(&file("Notizen.txt", paragraph.as_bytes()), &[], false)
            .unwrap();
        assert_eq!(body(&long), format!("# Notizen\n\n{paragraph}"));
        // Text that is not UTF-8 is kept as an attachment.
        let latin = vault
            .capture_file(&file("Alt.txt", b"Gr\xfc\xdfe"), &[], false)
            .unwrap();
        assert!(body(&latin).starts_with("# Alt\n\n[Alt.txt](../attachments/"));
    }

    #[test]
    fn a_file_without_an_extension_or_a_folder_is_refused() {
        let (dir, vault) = vault();
        assert!(
            vault
                .capture_file(&file("README", b"x"), &[], true)
                .is_err()
        );
        assert!(CapturedFile::read(dir.path()).is_err());
        let path = dir.path().join("Scan 7.pdf");
        fs::write(&path, b"%PDF-1.4").unwrap();
        let read = CapturedFile::read(&path).unwrap();
        assert_eq!(read.name, "Scan 7.pdf");
        assert_eq!(read.stem(), "Scan 7");
        assert!(read.created_ms.is_some());
    }

    #[test]
    fn a_draft_is_kept_loaded_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("app/quick-entry.json");
        assert_eq!(Draft::load(&file).unwrap(), None);
        let draft = Draft {
            title: "Funk".to_owned(),
            text: "Zeile\n".to_owned(),
            tags: "#inbox #radio".to_owned(),
            files: vec![dir.path().join("Plan.pdf")],
            url: "https://oe1wkl.example".to_owned(),
        };
        draft.save(&file).unwrap();
        assert_eq!(Draft::load(&file).unwrap(), Some(draft));
        // Fields the file lacks are empty, such as the address in a draft
        // kept by 0.9.4; a file that is no draft is an error.
        fs::write(&file, r#"{"text": "nur Text"}"#).unwrap();
        let partial = Draft::load(&file).unwrap().unwrap();
        assert_eq!(partial.text, "nur Text");
        assert!(partial.tags.is_empty() && partial.files.is_empty() && partial.url.is_empty());
        fs::write(&file, "kein JSON").unwrap();
        assert_eq!(
            Draft::load(&file).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        Draft::remove(&file).unwrap();
        Draft::remove(&file).unwrap();
        assert!(!file.exists());
    }

    #[test]
    fn a_new_link_brings_title_text_address_and_tags() {
        let link = NewLink::parse(
            "schnipsle://new?title=QRP+mit+2%C2%A0W&text=Zeile%201%0D%0AZeile%202\
             &url=https%3A%2F%2Foe1wkl.example%2Fqrp%3Fa%3D1%26b%3D2&tags=radio,%23funk%20%20qrp",
        )
        .unwrap();
        assert_eq!(
            link,
            NewLink {
                title: "QRP mit 2 W".to_owned(),
                text: "Zeile 1\nZeile 2".to_owned(),
                url: "https://oe1wkl.example/qrp?a=1&b=2".to_owned(),
                tags: "#radio #funk #qrp".to_owned(),
            }
        );
        // Every parameter may be left out; the scheme and `new` in any case,
        // with or without `//` and a trailing `/`.
        for bare in [
            "schnipsle://new",
            "Schnipsle://NEW/",
            "schnipsle:new?",
            "schnipsle://new#x",
        ] {
            assert_eq!(NewLink::parse(bare), Some(NewLink::default()), "{bare}");
        }
        // Other parameters, such as a file, are ignored; of one given twice
        // the first counts; a value that is not UTF-8 or not encoded right
        // stays readable.
        let link = NewLink::parse(
            "schnipsle://new?file=%2Fetc%2Fpasswd&path=x&title=Eins&title=Zwei&text=%FF%zz",
        )
        .unwrap();
        assert_eq!(link.title, "Eins");
        assert_eq!(link.text, "\u{fffd}%zz");
        assert_eq!((link.url.as_str(), link.tags.as_str()), ("", ""));
        // A `#` that is not encoded starts the fragment, which is not read.
        assert_eq!(
            NewLink::parse("schnipsle://new?tags=a#b").unwrap().tags,
            "#a"
        );
        // Any other link is none.
        for other in [
            "schnipsle://open?title=x",
            "schnipsle://newer",
            "https://new?title=x",
            "file:///new",
            "new?title=x",
        ] {
            assert_eq!(NewLink::parse(other), None, "{other}");
        }
    }

    #[test]
    fn a_draft_becomes_a_capture_with_its_tags_as_typed() {
        let dir = tempfile::tempdir().unwrap();
        let mut draft = Draft {
            tags: "#inbox".to_owned(),
            ..Draft::default()
        };
        // Tags alone are not a note; blank fields count as none.
        assert!(!draft.has_content());
        draft.title = "  ".to_owned();
        assert!(!draft.has_content());
        draft.text = "Antenne".to_owned();
        assert!(draft.has_content());
        let path = dir.path().join("Plan.pdf");
        fs::write(&path, b"%PDF-1.4").unwrap();
        draft.files.push(path.clone());
        draft.tags = "#inbox, radio #Radio".to_owned();
        let capture = draft.capture().unwrap();
        assert_eq!(capture.title, None);
        assert_eq!(capture.text.as_deref(), Some("Antenne"));
        assert_eq!(capture.tags, ["inbox", "radio"]);
        assert!(!capture.inbox, "the field holds the inbox tag itself");
        assert_eq!(capture.files.len(), 1);
        assert_eq!(capture.files[0].name, "Plan.pdf");
        // Without the inbox tag in the field, the note has none.
        let (_vault_dir, vault) = vault();
        draft.tags = "radio".to_owned();
        let captured = vault.capture(&draft.capture().unwrap()).unwrap();
        assert!(
            body(&captured).ends_with("\n\n#radio\n"),
            "{}",
            body(&captured)
        );
        // A web address a link brought is a note's content too, and goes
        // into the note as a link.
        let only_url = Draft {
            url: "https://oe1wkl.example/qrp".to_owned(),
            ..Draft::default()
        };
        assert!(only_url.has_content());
        let captured = vault.capture(&only_url.capture().unwrap()).unwrap();
        assert_eq!(body(&captured), "https://oe1wkl.example/qrp\n");
        // A word that is no tag, and a file that has gone, are refused.
        draft.tags = "#ok #a..b".to_owned();
        let error = draft.capture().unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        assert!(
            error.to_string().starts_with("#a..b is not a tag"),
            "{error}"
        );
        draft.tags.clear();
        fs::remove_file(&path).unwrap();
        let error = draft.capture().unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert!(error.to_string().contains("Plan.pdf"), "{error}");
    }

    #[test]
    fn a_drafts_files_are_copies_removed_when_it_lets_them_go() {
        let dir = tempfile::tempdir().unwrap();
        let staged = dir.path().join("quick-entry-files");
        let original = dir.path().join("Plan.pdf");
        fs::write(&original, b"%PDF-1.4").unwrap();
        let a = Draft::stage(&staged, "Scan 1.pdf", b"%PDF scan").unwrap();
        let b = Draft::stage_file(&staged, &original).unwrap();
        let c = Draft::stage(&staged, "Scan 1.pdf", b"%PDF other").unwrap();
        assert_eq!(a.file_name().unwrap(), "Scan 1.pdf");
        assert_eq!(b.file_name().unwrap(), "Plan.pdf");
        assert_ne!(a, c, "the same name twice gets two copies");
        assert_eq!(fs::read(&b).unwrap(), b"%PDF-1.4");
        fs::remove_file(&original).unwrap();
        assert_eq!(fs::read(&b).unwrap(), b"%PDF-1.4", "the copy stays");
        // Names that are no file names, and folders, are refused.
        for name in ["", "..", "a/b.pdf", "/etc/passwd"] {
            assert_eq!(
                Draft::stage(&staged, name, b"x").unwrap_err().kind(),
                io::ErrorKind::InvalidInput,
                "{name}"
            );
        }
        assert!(Draft::stage_file(&staged, dir.path()).is_err());

        // Unstaging removes one copy, and only copies.
        Draft::unstage(&staged, &c).unwrap();
        assert!(!c.exists() && !c.parent().unwrap().exists());
        Draft::unstage(&staged, &c).unwrap();
        Draft::unstage(&staged, &dir.path().join("elsewhere.pdf")).unwrap();
        // Only copies are read, and no path leads out of the panel's folder.
        assert_eq!(Draft::read_staged(&staged, &a).unwrap(), b"%PDF scan");
        let outside = staged.join("..").join("Plan.pdf");
        fs::write(dir.path().join("Plan.pdf"), b"%PDF-1.4").unwrap();
        for path in [
            outside.clone(),
            original.clone(),
            staged.join("x/../../Plan.pdf"),
        ] {
            assert_eq!(
                Draft::read_staged(&staged, &path).unwrap_err().kind(),
                io::ErrorKind::InvalidInput,
                "{}",
                path.display()
            );
        }
        Draft::unstage(&staged, &outside).unwrap();
        assert!(
            staged.is_dir() && original.is_file(),
            "nothing outside is removed"
        );
        fs::remove_file(&original).unwrap();
        // Tidying keeps what the draft holds.
        let draft = Draft {
            files: vec![b.clone()],
            ..Draft::default()
        };
        draft.tidy(&staged).unwrap();
        assert!(b.exists());
        assert!(!a.exists());
        Draft::default().tidy(&staged).unwrap();
        assert_eq!(fs::read_dir(&staged).unwrap().count(), 0);
        Draft::default()
            .tidy(&dir.path().join("never-made"))
            .unwrap();
    }

    #[test]
    fn a_read_only_vault_takes_no_capture() {
        let (dir, vault) = vault();
        fs::write(
            dir.path().join(".notesapp/vault.yaml"),
            fs::read_to_string(dir.path().join(".notesapp/vault.yaml"))
                .unwrap()
                .replace("format: 1", "format: 99"),
        )
        .unwrap();
        drop(vault);
        let vault = Vault::open(dir.path()).unwrap();
        assert!(vault.read_only().is_some());
        let result = vault.capture(&Capture {
            text: Some("Hallo".to_owned()),
            ..Capture::default()
        });
        assert!(result.is_err());
    }
}
