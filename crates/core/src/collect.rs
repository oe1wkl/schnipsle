// SPDX-License-Identifier: Apache-2.0
//! Collecting notes into a book note (ADR-0070 rules 1 to 5): a new note with
//! a link to each of them, or the links a book there is lacks, after its last
//! entry. The collected notes are not changed. Reading a book is
//! [`crate::book`], putting its entries in order [`crate::arrange`].

use std::collections::HashSet;
use std::io;

use comrak::nodes::{AstNode, NodeValue};
use comrak::{Arena, parse_document};
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization as _;

use crate::book::{is_note_link, links_of};
use crate::links::link_to_note;
use crate::names::NewNote;
use crate::tags::{extract_tags, is_tag_name, parse_options, with_tag_line};
use crate::vault::{NoteContent, Result, Vault, VaultError, skip_front_matter};
use crate::word_count::final_tag_line;

/// The tag a collected book gets, without `#`. It only gathers the books;
/// any note can be one (ADR-0049 rule 1).
pub const BOOK_TAG: &str = "book";

/// A note to collect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteToCollect {
    /// Path relative to `notes/`.
    pub path: String,
    /// Its title (format.md §5.2), as the list shows it.
    pub title: String,
}

impl Vault {
    /// Writes a new note named `title` with a link to each of `notes`, in
    /// their order, and the tag [`BOOK_TAG`].
    ///
    /// # Errors
    /// An I/O error of kind `InvalidInput` for an empty title; otherwise as
    /// [`Vault::create_titled`].
    pub fn make_book(&self, title: &str, notes: &[NoteToCollect]) -> Result<NewNote> {
        let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
        if title.is_empty() {
            return Err(invalid(io::ErrorKind::InvalidInput, "a book needs a title"));
        }
        let mut seen = HashSet::new();
        let mut body = format!("# {title}\n\n");
        for note in notes.iter().filter(|n| seen.insert(same_file(&n.path))) {
            body.push_str("- ");
            body.push_str(&link("", note));
            body.push('\n');
        }
        self.create_titled("", &with_tag_line(&body, &[BOOK_TAG.to_owned()]))
    }

    /// How many of `notes` the book at `path` does not link to yet.
    ///
    /// # Errors
    /// As [`Vault::book`].
    pub fn missing_in_book(&self, path: &str, notes: &[NoteToCollect]) -> Result<usize> {
        Ok(self.missing_in(&self.read_note_text(path)?, notes)?.len())
    }

    /// Adds links to those of `notes` the book at `path` does not link to yet,
    /// after its last entry, in their order; the earlier text goes into the
    /// history first. Nothing else in the book changes. Returns how many were
    /// added.
    ///
    /// # Errors
    /// [`VaultError::Conflict`] if the book changed meanwhile, an I/O error of
    /// kind `InvalidData` if the links would not be links where they have to
    /// go, e.g. below a code block without its end, and errors reading or
    /// writing it. Nothing is written then.
    pub fn add_to_book(&self, path: &str, notes: &[NoteToCollect]) -> Result<usize> {
        let book = self.read_note_text(path)?;
        let missing = self.missing_in(&book, notes)?;
        if missing.is_empty() {
            return Ok(0);
        }
        let links: Vec<String> = missing.iter().map(|n| link(&book.path, n)).collect();
        let text = with_entries(&book.text, &links).ok_or_else(|| {
            invalid(
                io::ErrorKind::InvalidData,
                "the links cannot be added at the end of this note; is a code block left open?",
            )
        })?;
        self.snapshot_note(&book.path, Some(&book.text))?;
        self.write_note(&book.path, &text, &book.hash)?;
        Ok(missing.len())
    }

    /// Those of `notes` that `book` does not link to (ADR-0049 rule 2), each
    /// once and without the book itself.
    fn missing_in<'a>(
        &self,
        book: &NoteContent,
        notes: &'a [NoteToCollect],
    ) -> Result<Vec<&'a NoteToCollect>> {
        let mut there: HashSet<String> = self
            .book_in(&book.path, &book.text)?
            .notes
            .iter()
            .map(|path| same_file(path))
            .collect();
        there.insert(same_file(&book.path));
        Ok(notes
            .iter()
            .filter(|n| there.insert(same_file(&n.path)))
            .collect())
    }
}

fn invalid(kind: io::ErrorKind, message: &str) -> VaultError {
    VaultError::Io(io::Error::new(kind, message))
}

/// `path` for comparing: a link may spell an accent in another Unicode form
/// than the file system does.
fn same_file(path: &str) -> String {
    path.nfc().collect()
}

/// The link to `note` from the note at `from`: `[Title](file.md)`, or
/// `[[Title]]` to a file whose name no relative link can hold.
fn link(from: &str, note: &NoteToCollect) -> String {
    let Some(destination) = link_to_note(from, &note.path) else {
        return format!("[[{}]]", note.title);
    };
    let title = without_final_tags(&note.title);
    // The title is Markdown as its note has it, so its marks are kept where
    // the link stays one link without a tag; else it is written letter by letter.
    [escaped(title, &['[', ']']), escaped_all(title)]
        .into_iter()
        .map(|text| format!("[{text}]({destination})"))
        .find(|link| links_of(link).len() == 1 && extract_tags(link).is_empty())
        .unwrap_or_else(|| format!("[{}]({destination})", escaped_all(title)))
}

/// `title` without the tags at its end, which are its note's and not the
/// book's; all of it if there is nothing else.
fn without_final_tags(title: &str) -> &str {
    let mut rest = title.trim();
    while let Some(word) = rest.split_whitespace().next_back() {
        if !word.strip_prefix('#').is_some_and(is_tag_name) {
            return rest;
        }
        rest = rest[..rest.len() - word.len()].trim_end();
    }
    title.trim()
}

/// `title` with a backslash before each of `marks` and before a `#` that would
/// start a tag; backslashes that escape something already stay.
fn escaped(title: &str, marks: &[char]) -> String {
    let tags = !extract_tags(title).is_empty();
    let mut out = String::with_capacity(title.len());
    let mut chars = title.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            out.push(c);
            // An escape stays; a backslash of its own must not escape the `]`.
            out.push(chars.next_if(char::is_ascii_punctuation).unwrap_or('\\'));
            continue;
        }
        if marks.contains(&c) || (tags && c == '#') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// `title` read as it is written, whatever Markdown would make of it.
fn escaped_all(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    for c in title.chars() {
        if c.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// `text` with a list item for each of `links`: after the last entry and as
/// it is written, else at the end, before a final line of tags (ADR-0070 rule
/// 4). `None` if they would not be links there.
fn with_entries(text: &str, links: &[String]) -> Option<String> {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let last = last_entry(text);
    let (at, after_blank) = if let Some(entry) = &last {
        (entry.end, false)
    } else {
        let body = skip_front_matter(text);
        let at =
            final_tag_line(body).map_or(text.len(), |tags| text.len() - body.len() + tags.start);
        (at, !text[..at].is_empty())
    };
    let (before, after) = text.split_at(at);
    let mut out = before.to_owned();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push_str(eol);
    }
    if after_blank
        && !out
            .trim_end_matches([' ', '\t'])
            .strip_suffix('\n')
            .is_some_and(|line| line.trim_end_matches('\r').ends_with('\n'))
    {
        out.push_str(eol);
    }
    let mut marker = last.map_or_else(|| Marker::bullet(String::new()), |entry| entry.marker);
    for link in links {
        marker.next();
        out.push_str(&marker.text());
        out.push_str(link);
        out.push_str(eol);
    }
    if after_blank && !after.is_empty() {
        out.push_str(eol); // between the list and the line of tags
    }
    out.push_str(after);
    (links_of(&out).len() >= links_of(text).len() + links.len()).then_some(out)
}

/// The last entry of a book.
struct Entry {
    /// Where its last line ends, with what is nested below it.
    end: usize,
    marker: Marker,
}

/// What stands before the text of a list item.
#[derive(Clone)]
pub(crate) struct Marker {
    /// The indentation, and the `>` of a quote.
    pub(crate) indent: String,
    /// The number of a numbered item.
    pub(crate) number: Option<usize>,
    /// `-`, `*` or `+`, or what follows the number.
    sign: char,
}

impl Marker {
    pub(crate) fn bullet(indent: String) -> Self {
        Self {
            indent,
            number: None,
            sign: '-',
        }
    }

    /// The marker at the start of `item`, after `indent`.
    pub(crate) fn of(item: &str, indent: String) -> Option<Self> {
        let digits = item.len() - item.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        Some(Self {
            indent,
            number: item[..digits].parse().ok(),
            sign: item[digits..].chars().next()?,
        })
    }

    fn next(&mut self) {
        self.number = self.number.map(|n| n + 1);
    }

    fn text(&self) -> String {
        format!("{}{} ", self.indent, self.sign())
    }

    /// The marker itself, without the indentation and the space after it.
    pub(crate) fn sign(&self) -> String {
        let number = self.number.map(|n| n.to_string()).unwrap_or_default();
        format!("{number}{}", self.sign)
    }
}

fn last_entry(text: &str) -> Option<Entry> {
    let arena = Arena::new();
    let root = parse_document(&arena, text, &parse_options());
    let item = root.descendants().filter(|n| is_entry(n)).last()?;
    let pos = item.data().sourcepos;
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let first = pos.start.line.checked_sub(1)?;
    let mut end = pos.end.line.min(lines.len());
    while end > first + 1 && lines[end - 1].trim().is_empty() {
        end -= 1; // empty lines after it belong to what follows
    }
    let line = lines.get(first)?;
    let column = pos.start.column.checked_sub(1)?;
    let indent = line
        .get(..column)?
        .chars()
        .map(|c| {
            if c == '>' || c.is_whitespace() {
                c
            } else {
                ' '
            }
        })
        .collect();
    Some(Entry {
        end: lines[..end].iter().map(|l| l.len()).sum(),
        marker: Marker::of(line.get(column..)?, indent)?,
    })
}

/// Whether `node` is a list item whose own text is nothing but links to
/// notes, with spaces and punctuation (ADR-0070 rule 7).
pub(crate) fn is_entry<'a>(node: &'a AstNode<'a>) -> bool {
    if !matches!(
        node.data().value,
        NodeValue::Item(_) | NodeValue::TaskItem(_)
    ) {
        return false;
    }
    let Some(own) = node.first_child() else {
        return false;
    };
    if !matches!(own.data().value, NodeValue::Paragraph) {
        return false;
    }
    let mut links = 0;
    let only_links = own.children().all(|child| match &child.data().value {
        NodeValue::Link(link) => {
            links += 1;
            is_note_link(&link.url)
        }
        NodeValue::WikiLink(_) => {
            links += 1;
            true
        }
        NodeValue::Text(text) => !text.chars().any(char::is_alphanumeric),
        NodeValue::SoftBreak | NodeValue::LineBreak => true,
        _ => false,
    });
    only_links && links > 0
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::layout::NOTES_DIR;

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

    fn note(path: &str, title: &str) -> NoteToCollect {
        NoteToCollect {
            path: path.to_owned(),
            title: title.to_owned(),
        }
    }

    fn entries(text: &str) -> String {
        with_entries(text, &["[X](x.md)".into(), "[Y](y.md)".into()]).unwrap()
    }

    #[test]
    fn a_new_book_links_the_notes_in_their_order() {
        let (dir, vault) = vault();
        write(&dir, "b.md", "# Beta #songs\n");
        write(&dir, "folk/a song (1).md", "# Alpha\n");
        let made = vault
            .make_book(
                "  Folk \n songs ",
                &[
                    note("b.md", "Beta #songs"),
                    note("folk/a song (1).md", "Alpha"),
                    note("b.md", "Beta"),
                ],
            )
            .unwrap();
        assert_eq!(made.path, "folk-songs.md");
        assert_eq!(
            skip_front_matter(&made.saved.text),
            "# Folk songs\n\n- [Beta](b.md)\n- [Alpha](folk/a%20song%20%281%29.md)\n\n#book\n"
        );
        let book = vault.book(&made.path).unwrap();
        assert_eq!(book.notes, ["b.md", "folk/a song (1).md"]);
        assert!(book.left_out.is_empty(), "{:?}", book.left_out);
        assert!(vault.make_book(" \n", &[]).is_err());
    }

    #[test]
    fn a_title_stays_one_link_and_gives_the_book_no_tag() {
        for (title, text) in [
            ("Plain", "Plain"),
            ("Tuner #radio/qrp #kit", "Tuner"),
            ("About #radio today", "About \\#radio today"),
            ("#radio", "\\#radio"),
            ("C# and #5", "C# and #5"),
            ("A *fine* `day`", "A *fine* `day`"),
            ("Draft [2]", "Draft \\[2\\]"),
            ("snake\\_case", "snake\\_case"),
            ("Ends with \\", "Ends with \\\\"),
            ("See https://a.org", "See https://a.org"),
            ("See <https://a.org>", "See \\<https\\:\\/\\/a\\.org\\>"),
        ] {
            let link = link("", &note("x.md", title));
            assert_eq!(link, format!("[{text}](x.md)"), "{title}");
            assert_eq!(links_of(&link).len(), 1, "{title}");
            assert!(extract_tags(&link).is_empty(), "{title}");
        }
    }

    #[test]
    fn a_note_no_relative_link_can_name_is_linked_by_title() {
        assert_eq!(link("", &note("12:30.md", "Noon")), "[[Noon]]");
    }

    #[test]
    fn entries_go_after_the_last_one_as_it_is_written() {
        for (text, expected) in [
            (
                "# B\n\n- [A](a.md)\n\n#book\n",
                "# B\n\n- [A](a.md)\n- [X](x.md)\n- [Y](y.md)\n\n#book\n",
            ),
            (
                "---\nid: x\n---\n* [A](a.md)\n  * [[N]]\n\n## Later\n\n- text\n",
                "---\nid: x\n---\n* [A](a.md)\n  * [[N]]\n  * [X](x.md)\n  * [Y](y.md)\n\n## Later\n\n- text\n",
            ),
            (
                "9. [A](a.md)\n   Text below.\n",
                "9. [A](a.md)\n   Text below.\n\n- [X](x.md)\n- [Y](y.md)\n",
            ),
            (
                "9) [A](a.md)",
                "9) [A](a.md)\n10) [X](x.md)\n11) [Y](y.md)\n",
            ),
            (
                "- [ ] [A](a.md)\n",
                "- [ ] [A](a.md)\n- [X](x.md)\n- [Y](y.md)\n",
            ),
            (
                "> - [A](a.md)\n\nEnd\n",
                "> - [A](a.md)\n> - [X](x.md)\n> - [Y](y.md)\n\nEnd\n",
            ),
            (
                "- [A](a.md)\r\n\r\nEnd\r\n",
                "- [A](a.md)\r\n- [X](x.md)\r\n- [Y](y.md)\r\n\r\nEnd\r\n",
            ),
        ] {
            assert_eq!(entries(text), expected);
        }
    }

    #[test]
    fn without_an_entry_they_go_to_the_end_before_the_tags() {
        for (text, expected) in [
            ("", "- [X](x.md)\n- [Y](y.md)\n"),
            ("# B", "# B\n\n- [X](x.md)\n- [Y](y.md)\n"),
            (
                "# B\n\nBy [A](a.md) and me.\n\n#book #x\n",
                "# B\n\nBy [A](a.md) and me.\n\n- [X](x.md)\n- [Y](y.md)\n\n#book #x\n",
            ),
            (
                "- [web](https://example.org)\n",
                "- [web](https://example.org)\n\n- [X](x.md)\n- [Y](y.md)\n",
            ),
        ] {
            assert_eq!(entries(text), expected);
        }
        assert_eq!(with_entries("```\ncode\n", &["[X](x.md)".into()]), None);
    }

    #[test]
    fn only_what_a_book_lacks_is_added_after_a_snapshot() {
        let (dir, vault) = vault();
        write(&dir, "one.md", "# One\n");
        write(&dir, "sub/two.md", "# Two\n");
        write(&dir, "three.md", "# Three\n");
        write(&dir, "u\u{308}ben.md", "# Üben\n");
        let before = "---\nid: 01ARZ3NDEKTSV4RRFFQ69G5FAV\n---\n# Book\n\nWith [Three](../three.md) and [Üben](../%C3%BCben.md).\n\n- [[One]]\n- [Gone](gone.md)\n\n#book\n";
        write(&dir, "books/b.md", before);
        let notes = [
            note("three.md", "Three"),
            note("sub/two.md", "Two"),
            note("books/b.md", "Book"),
            note("one.md", "One"),
            note("sub/two.md", "Two"),
        ];
        assert_eq!(vault.missing_in_book("books/b.md", &notes).unwrap(), 1);
        assert_eq!(vault.add_to_book("books/b.md", &notes).unwrap(), 1);
        let text = vault.read_note_text("books/b.md").unwrap().text;
        assert_eq!(
            skip_front_matter(&text),
            skip_front_matter(before).replace("(gone.md)\n", "(gone.md)\n- [Two](../sub/two.md)\n")
        );
        let id = crate::front_matter::get(&text, "id").unwrap();
        assert_eq!(vault.snapshots(&id).unwrap().len(), 1);

        assert_eq!(vault.add_to_book("books/b.md", &notes).unwrap(), 0);
        assert_eq!(vault.read_note_text("books/b.md").unwrap().text, text);
        assert_eq!(vault.snapshots(&id).unwrap().len(), 1);
    }
}
