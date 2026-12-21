// SPDX-License-Identifier: Apache-2.0
//! Renaming, merging and removing tags (F-11, ADR-0040, ADR-0065).
//!
//! A rename changes every tag whose key is the old tag's or one of its
//! subtags', in note bodies, in smart-folder queries and in the vault's
//! setting for the tag of captured notes. A merge is a rename into a tag that
//! already exists. Only what format.md §5.3 takes as a tag is
//! changed: occurrences of `#old` are found in the note's source, and the
//! ones the tag extraction of [`crate::tags`] does not count (code, links,
//! `\#`, front matter, …) stay as they are. So does every other byte.
//!
//! A removal ([`TagRemoval`]) takes one tag, not its subtags, out of note
//! bodies only: from a line that holds nothing but tags the tag goes, with
//! the line if no tag is left; anywhere else only its `#` goes, so the word
//! stays. Smart folders and the tag of captured notes stay as they are.
//!
//! [`Vault::plan_retag`] and [`Vault::plan_tag_removal`] say what would
//! change; [`Vault::apply_retag`] and [`Vault::apply_tag_removal`] write it
//! note by note, each after a snapshot and only if unchanged since the plan;
//! [`Vault::undo_retag`] puts back what either wrote.

use std::collections::{BTreeSet, HashSet};
use std::fmt;
use std::ops::Range;

use comrak::nodes::{AstNode, NodeValue};
use comrak::{Arena, parse_document};
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::settings::{Change, VaultSettings};
use crate::smart_folders::SmartFolderError;
use crate::tags::{extract_tags, is_valid_name, normalize, parse_options};
use crate::vault::{Result, Vault, VaultError};

/// Why a rename cannot be done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvalidRename {
    /// The name is not a tag by format.md §5.3.
    NotATag(String),
    /// The new name is a subtag of the old one, which would rename forever.
    IntoItself,
}

impl fmt::Display for InvalidRename {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotATag(name) if name.is_empty() => write!(f, "Enter a name for the tag"),
            Self::NotATag(name) => write!(
                f,
                "#{name} is not a tag: use letters, digits, _, - and / between levels"
            ),
            Self::IntoItself => write!(f, "A tag cannot be moved into one of its own subtags"),
        }
    }
}

impl std::error::Error for InvalidRename {}

/// A rename of the tag `old` (and its subtags) to `new`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagRename {
    old: String,
    old_key: String,
    old_levels: usize,
    new: String,
    new_key: String,
}

/// A note's text after a rename.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Renamed {
    /// The whole text, with the tags renamed.
    pub text: String,
    /// How many tags were changed.
    pub occurrences: usize,
}

impl TagRename {
    /// The rename of `old` to `new`, both written with or without `#`.
    ///
    /// # Errors
    /// [`InvalidRename`] if either is not a tag name, or `new` is a subtag of `old`.
    pub fn new(old: &str, new: &str) -> std::result::Result<Self, InvalidRename> {
        let old = tag_name(old)?;
        let new = tag_name(new)?;
        let old_key = normalize(&old);
        let new_key = normalize(&new);
        if new_key.starts_with(&format!("{old_key}/")) {
            return Err(InvalidRename::IntoItself);
        }
        Ok(Self {
            old_levels: old_key.split('/').count(),
            old,
            old_key,
            new,
            new_key,
        })
    }

    /// The old tag, without `#`.
    #[must_use]
    pub fn old(&self) -> &str {
        &self.old
    }

    /// The old tag's key (format.md §5.3).
    #[must_use]
    pub fn old_key(&self) -> &str {
        &self.old_key
    }

    /// The new tag, without `#`, NFC-normalized.
    #[must_use]
    pub fn new_name(&self) -> &str {
        &self.new
    }

    /// The new tag's key (format.md §5.3).
    #[must_use]
    pub fn new_key(&self) -> &str {
        &self.new_key
    }

    /// The tag name `name` renamed, if it is the old tag or one of its
    /// subtags: its first levels are replaced by the new name.
    fn renamed_name(&self, name: &str) -> Option<String> {
        let key = normalize(name);
        if key != self.old_key && !key.starts_with(&format!("{}/", self.old_key)) {
            return None;
        }
        Some(
            match name.splitn(self.old_levels + 1, '/').nth(self.old_levels) {
                Some(rest) => format!("{}/{rest}", self.new),
                None => self.new.clone(),
            },
        )
    }

    /// `markdown` with the tags renamed; `None` if no tag changes.
    #[must_use]
    pub fn rename_text(&self, markdown: &str) -> Option<Renamed> {
        let found: Vec<(Range<usize>, String)> = candidates(markdown)
            .into_iter()
            .filter_map(|range| {
                self.renamed_name(&markdown[range.clone()])
                    .map(|name| (range, name))
            })
            .collect();
        if found.is_empty() {
            return None;
        }
        let real = real_tags(markdown, found.iter().map(|(range, _)| range.clone()));
        let mut text = String::with_capacity(markdown.len());
        let mut last = 0;
        let mut occurrences = 0;
        for ((range, name), is_tag) in found.into_iter().zip(real) {
            if !is_tag || markdown[range.clone()] == name {
                continue;
            }
            text.push_str(&markdown[last..range.start]);
            text.push_str(&name);
            last = range.end;
            occurrences += 1;
        }
        if occurrences == 0 {
            return None;
        }
        text.push_str(&markdown[last..]);
        Some(Renamed { text, occurrences })
    }

    /// What becomes of the tag captured notes get (ADR-0064), if it is the
    /// old tag or one of its subtags; `None` if it stays.
    fn rename_capture_tag(&self, settings: &VaultSettings) -> Option<RenamedCaptureTag> {
        let old = settings.inbox_tag()?;
        let renamed = self.renamed_name(old).filter(|new| new != old)?;
        Some(RenamedCaptureTag {
            old: old.to_owned(),
            renamed,
        })
    }

    /// The smart-folder `query` with its tags renamed, `#tag` and `tag:tag`
    /// alike (`docs/manual/notes/schnipsle-manual/query-language.md`); `None` if none changes.
    /// Phrases in quotes stay as they are.
    #[must_use]
    pub fn rename_query(&self, query: &str) -> Option<String> {
        let mut out = String::new();
        let mut last = 0;
        for range in query_tags(query) {
            let name = &query[range.clone()];
            if let Some(renamed) = self.renamed_name(name)
                && renamed != name
            {
                out.push_str(&query[last..range.start]);
                out.push_str(&renamed);
                last = range.end;
            }
        }
        if last == 0 {
            return None;
        }
        out.push_str(&query[last..]);
        Some(out)
    }
}

/// The byte ranges of the tags a smart-folder `query` names, `#tag` and
/// `tag:tag` alike, without `#` and a trailing `/` or `-`. Phrases in quotes
/// name none.
fn query_tags(query: &str) -> Vec<Range<usize>> {
    let chars: Vec<(usize, char)> = query.char_indices().collect();
    let byte = |i: usize| chars.get(i).map_or(query.len(), |&(b, _)| b);
    let mut found = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i].1 {
            c if c.is_whitespace() || matches!(c, '(' | ')' | '-') => i += 1,
            '"' => {
                i += 1;
                while i < chars.len() && chars[i].1 != '"' {
                    i += 1;
                }
                i += 1;
            }
            _ => {
                let start = i;
                while i < chars.len()
                    && !chars[i].1.is_whitespace()
                    && !matches!(chars[i].1, '(' | ')' | '"')
                {
                    i += 1;
                }
                let word = &query[byte(start)..byte(i)];
                let Some(offset) = tag_in_query_word(word) else {
                    continue;
                };
                let name = word[offset..].trim_end_matches(['/', '-']);
                let at = byte(start) + offset;
                found.push(at..at + name.len());
            }
        }
    }
    found
}

/// `name` without `#` and surrounding spaces, NFC-normalized, if it is a tag
/// name by format.md §5.3.
fn tag_name(name: &str) -> std::result::Result<String, InvalidRename> {
    let name: String = name.trim().trim_start_matches('#').nfc().collect();
    let found = extract_tags(&format!("#{name}"));
    if found.len() == 1 && found[0].name == name {
        Ok(name)
    } else {
        Err(InvalidRename::NotATag(name))
    }
}

/// Where the tag of a query word starts, if it has one: after `#`, or after
/// `tag:` and any `#`.
fn tag_in_query_word(word: &str) -> Option<usize> {
    if word.starts_with('#') {
        return Some(1);
    }
    let (name, value) = word.split_once(':')?;
    if !name.eq_ignore_ascii_case("tag") {
        return None;
    }
    Some(name.len() + 1 + (value.len() - value.trim_start_matches('#').len()))
}

/// A character that may continue a tag in the source. Combining marks count,
/// so a letter written decomposed stays one tag (§5.3 scans NFC text).
fn is_tag_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-' || is_combining_mark(c)
}

/// The byte ranges of every name following a `#` in `text`, scanned as
/// §5.3 scans visible text but without its word-boundary rule: whether one
/// is a tag is for [`real_tags`] to say.
fn candidates(text: &str) -> Vec<Range<usize>> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let byte = |i: usize| chars.get(i).map_or(text.len(), |&(b, _)| b);
    let mut found = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].1 != '#' {
            i += 1;
            continue;
        }
        let start = i + 1;
        let mut end = start;
        loop {
            while end < chars.len() && is_tag_char(chars[end].1) {
                end += 1;
            }
            if end + 1 < chars.len() && chars[end].1 == '/' && is_tag_char(chars[end + 1].1) {
                end += 1;
            } else {
                break;
            }
        }
        let name = text[byte(start)..byte(end)].trim_end_matches(['-', '/']);
        if !name.is_empty() {
            found.push(byte(start)..byte(start) + name.len());
        }
        i = end.max(i + 1);
    }
    found
}

/// For each of `ranges` (names after a `#`, in order), whether §5.3 takes it
/// as a tag. Each name is replaced by a distinct made-up tag and the text
/// parsed again: those found are tags. The made-up names are letters only,
/// so they change nothing else the parser looks at.
fn real_tags(text: &str, ranges: impl Iterator<Item = Range<usize>>) -> Vec<bool> {
    let lowercase = text.to_lowercase();
    let mut prefix = String::from("schnipsleretag");
    while lowercase.contains(&prefix) {
        prefix.push('x');
    }
    let mut probe = String::with_capacity(text.len());
    let mut last = 0;
    let mut names = Vec::new();
    for (n, range) in ranges.enumerate() {
        let name = format!("{prefix}{}", letters(n));
        probe.push_str(&text[last..range.start]);
        probe.push_str(&name);
        last = range.end;
        names.push(name);
    }
    probe.push_str(&text[last..]);
    let found: HashSet<String> = extract_tags(&probe).into_iter().map(|t| t.key).collect();
    names.iter().map(|name| found.contains(name)).collect()
}

/// `n` written with the letters a–z, never empty: 0 → `a`, 26 → `ba`.
fn letters(mut n: usize) -> String {
    let mut out = Vec::new();
    loop {
        out.push(b'a' + u8::try_from(n % 26).unwrap_or(0));
        n /= 26;
        if n == 0 {
            break;
        }
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// A removal of the tag `name` from notes (ADR-0065): every tag whose key is
/// its key, but not its subtags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagRemoval {
    name: String,
    key: String,
}

/// What removing a tag deletes from a note's text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Removal {
    /// The byte ranges deleted, in order and not overlapping.
    pub deletions: Vec<Range<usize>>,
    /// How many tags are removed.
    pub tags: usize,
    /// How many of them leave their word in the text, as only their `#` goes.
    pub words: usize,
}

impl Removal {
    /// `text` without the deleted ranges.
    #[must_use]
    pub fn apply(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut last = 0;
        for range in &self.deletions {
            out.push_str(&text[last..range.start]);
            last = range.end;
        }
        out.push_str(&text[last..]);
        out
    }
}

/// A line of a note's text, as byte offsets.
#[derive(Debug, Clone, Copy)]
struct Line {
    start: usize,
    /// Where its content ends, before `\r\n` or `\n`.
    end: usize,
    /// Where the next line starts.
    next: usize,
}

/// The lines of `text`; a final line break starts no further line.
fn lines_of(text: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut start = 0;
    for piece in text.split_inclusive('\n') {
        let content = piece.trim_end_matches('\n').trim_end_matches('\r');
        lines.push(Line {
            start,
            end: start + content.len(),
            next: start + piece.len(),
        });
        start += piece.len();
    }
    lines
}

fn is_space(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// A tag in the source: where its `#` is and where its name ends.
type Token = Range<usize>;

/// The tags of `line` if it holds nothing but tags and spaces (ADR-0065 rule
/// 2), each as the range from `#` to the end of its name; `tags` are all tags
/// of the text so, in order.
fn line_of_tags(text: &str, line: Line, tags: &[Token]) -> Option<Vec<Token>> {
    let first = tags.partition_point(|t| t.start < line.start);
    let mut on_line = tags[first..].iter().take_while(|t| t.start < line.end);
    let mut found = Vec::new();
    let mut pos = line.start;
    loop {
        pos += text[pos..line.end].len() - text[pos..line.end].trim_start_matches(is_space).len();
        if pos == line.end {
            break;
        }
        let token = on_line.next().filter(|t| t.start == pos)?;
        pos = token.end;
        if !text[pos..line.end].is_empty() && !text[pos..line.end].starts_with(is_space) {
            return None;
        }
        found.push(token.clone());
    }
    (!found.is_empty()).then_some(found)
}

/// The block structure of a note: for each block but the document, its depth,
/// kind and first line (0-based), in document order. Whether a list is tight
/// is left out, as taking out a line of tags may change only that.
fn outline(text: &str) -> Vec<(usize, String, usize, usize)> {
    fn walk<'a>(node: &'a AstNode<'a>, depth: usize, out: &mut Vec<(usize, String, usize, usize)>) {
        let data = node.data.borrow();
        if !data.value.block() {
            return;
        }
        if depth > 0 {
            let kind = match &data.value {
                NodeValue::List(list) => format!("List {:?}", NodeValue::List(list_shape(list))),
                NodeValue::Item(list) => format!("Item {:?}", NodeValue::Item(list_shape(list))),
                // Its text takes in the empty lines after it.
                NodeValue::FrontMatter(_) => "FrontMatter".to_owned(),
                value => format!("{value:?}"),
            };
            let start = data.sourcepos.start.line.saturating_sub(1);
            let end = data.sourcepos.end.line.saturating_sub(1).max(start);
            out.push((depth, kind, start, end));
        }
        drop(data);
        for child in node.children() {
            walk(child, depth + 1, out);
        }
    }
    fn list_shape(list: &comrak::nodes::NodeList) -> comrak::nodes::NodeList {
        let mut list = list.clone();
        list.tight = false;
        list
    }
    let arena = Arena::new();
    let root = parse_document(&arena, text, &parse_options());
    let mut out = Vec::new();
    walk(root, 0, &mut out);
    out
}

/// The lines `removed` (indices into `lines`) and, for each run of them that
/// an empty line or the end of the note follows, the empty line above it
/// (ADR-0065 rule 2).
fn with_blank_above(text: &str, lines: &[Line], removed: &BTreeSet<usize>) -> BTreeSet<usize> {
    let blank = |i: usize| {
        text[lines[i].start..lines[i].end]
            .trim_matches(is_space)
            .is_empty()
    };
    let mut all = removed.clone();
    // Each run, from its last line.
    for &last in removed {
        if removed.contains(&(last + 1)) {
            continue;
        }
        let mut first = last;
        while first > 0 && removed.contains(&(first - 1)) {
            first -= 1;
        }
        let end_follows = last + 1 >= lines.len() || blank(last + 1);
        if end_follows && first > 0 && blank(first - 1) {
            all.insert(first - 1);
        }
    }
    all
}

/// Whether taking the lines `removed` (indices into `lines`) out of `text`
/// leaves every other block as it was (ADR-0065 rule 2): the same blocks,
/// starting on the same lines, counted without the lines taken out.
fn same_blocks(text: &str, lines: &[Line], removed: &BTreeSet<usize>) -> bool {
    let mut after = String::with_capacity(text.len());
    let mut last = 0;
    for &i in removed {
        after.push_str(&text[last..lines[i].start]);
        last = lines[i].next;
    }
    after.push_str(&text[last..]);
    let shift = |line: usize| line - removed.range(..line).count();
    let before: Vec<(usize, String, usize)> = outline(text)
        .into_iter()
        .filter_map(|(depth, kind, start, end)| {
            let kept = (start..=end).find(|l| !removed.contains(l))?;
            Some((depth, kind, shift(kept)))
        })
        .collect();
    let after: Vec<(usize, String, usize)> = outline(&after)
        .into_iter()
        .map(|(depth, kind, start, _)| (depth, kind, start))
        .collect();
    before == after
}

impl TagRemoval {
    /// The removal of `name`, written with or without `#`.
    ///
    /// # Errors
    /// [`InvalidRename::NotATag`] if it is not a tag name.
    pub fn new(name: &str) -> std::result::Result<Self, InvalidRename> {
        let name = tag_name(name)?;
        Ok(Self {
            key: normalize(&name),
            name,
        })
    }

    /// The tag, without `#`, NFC-normalized.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The tag's key (format.md §5.3).
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// What removing the tag deletes from `markdown`, a note's whole text;
    /// `None` if it does not have the tag.
    ///
    /// On a line of nothing but tags and spaces the tag goes with the space
    /// that set it apart, and the line goes if no tag is left; then the empty
    /// line above goes as well if an empty line or the end of the note
    /// follows. Anywhere else, and where taking out a line would change what
    /// the blocks around it are, only the `#` goes.
    #[must_use]
    pub fn removal(&self, markdown: &str) -> Option<Removal> {
        let named: Vec<Range<usize>> = candidates(markdown)
            .into_iter()
            .filter(|range| is_valid_name(&markdown[range.clone()]))
            .collect();
        let real = real_tags(markdown, named.iter().cloned());
        let tags: Vec<Token> = named
            .into_iter()
            .zip(real)
            .filter_map(|(range, is_tag)| is_tag.then(|| range.start - 1..range.end))
            .collect();
        let ours = |token: &Token| normalize(&markdown[token.start + 1..token.end]) == self.key;
        if !tags.iter().any(ours) {
            return None;
        }
        let lines = lines_of(markdown);
        let mut deletions: Vec<Range<usize>> = Vec::new();
        let mut words = 0;
        let mut count = 0;
        let mut whole: Vec<(usize, Vec<Token>)> = Vec::new();
        let mut next_tag = 0;
        for (i, &line) in lines.iter().enumerate() {
            let first = next_tag;
            while next_tag < tags.len() && tags[next_tag].start < line.next {
                next_tag += 1;
            }
            let here = &tags[first..next_tag];
            if !here.iter().any(ours) {
                continue;
            }
            let Some(tokens) = line_of_tags(markdown, line, &tags) else {
                for token in here.iter().filter(|t| ours(t)) {
                    deletions.push(token.start..token.start + 1);
                    words += 1;
                    count += 1;
                }
                continue;
            };
            if tokens.iter().all(ours) {
                whole.push((i, tokens));
                continue;
            }
            // Each tag goes with the space before it if a kept tag precedes
            // it, else with the space after it.
            let mut kept_before = false;
            for (n, token) in tokens.iter().enumerate() {
                if !ours(token) {
                    kept_before = true;
                    continue;
                }
                count += 1;
                if kept_before {
                    deletions.push(tokens[n - 1].end..token.end);
                } else {
                    deletions.push(token.start..tokens[n + 1].start);
                }
            }
        }

        // Whole lines, one after another, each only if the blocks around
        // stay as they are with it and those before it taken out.
        let mut removed = BTreeSet::new();
        for (i, tokens) in whole {
            count += tokens.len();
            let mut trying = removed.clone();
            trying.insert(i);
            if same_blocks(
                markdown,
                &lines,
                &with_blank_above(markdown, &lines, &trying),
            ) {
                removed = trying;
            } else {
                for token in tokens {
                    deletions.push(token.start..token.start + 1);
                    words += 1;
                }
            }
        }
        for i in with_blank_above(markdown, &lines, &removed) {
            deletions.push(lines[i].start..lines[i].next);
        }
        deletions.sort_by_key(|range| range.start);
        // Ranges that touch become one, so that each byte is deleted once.
        let mut merged: Vec<Range<usize>> = Vec::with_capacity(deletions.len());
        for range in deletions {
            match merged.last_mut() {
                Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
                _ => merged.push(range),
            }
        }
        Some(Removal {
            deletions: merged,
            tags: count,
            words,
        })
    }

    /// `markdown` without the tag; `None` if it does not have it.
    #[must_use]
    pub fn remove_text(&self, markdown: &str) -> Option<String> {
        self.removal(markdown).map(|r| r.apply(markdown))
    }

    /// Whether a smart-folder `query` names the tag itself, not only a subtag.
    #[must_use]
    pub fn in_query(&self, query: &str) -> bool {
        query_tags(query)
            .into_iter()
            .any(|range| normalize(&query[range]) == self.key)
    }
}

/// What a rename will change, for the user to confirm. Serialized with
/// camelCase names; given back to [`Vault::apply_retag`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetagPlan {
    /// The tag renamed, without `#`.
    pub old: String,
    /// Its new name, without `#`.
    pub new: String,
    /// `true` if the new name is a tag already, so the two are merged.
    pub merge: bool,
    /// The notes that change, in the order given.
    pub notes: Vec<PlannedNote>,
    /// The smart folders whose query changes.
    pub folders: Vec<PlannedFolder>,
    /// The tag captured notes get, if it changes.
    pub capture_tag: Option<RenamedCaptureTag>,
    /// Notes that could not be read, which keep their tags.
    pub skipped: Vec<SkippedNote>,
}

/// What removing a tag will change, for the user to confirm (ADR-0065 rule
/// 7). Serialized with camelCase names; given back to
/// [`Vault::apply_tag_removal`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovalPlan {
    /// The tag removed, without `#`.
    pub tag: String,
    /// The notes that change, in the order given; `occurrences` counts the
    /// tags removed in each.
    pub notes: Vec<PlannedNote>,
    /// How many tags are removed in all.
    pub tags: usize,
    /// How many of them leave their word in the text.
    pub words: usize,
    /// The subtags, which stay, without `#`.
    pub subtags: Vec<String>,
    /// The smart folders that search for the tag, which stay as they are.
    pub folders: Vec<FolderSearch>,
    /// `true` if it is the tag captured notes get, which they still will.
    pub capture_tag: bool,
    /// Notes that could not be read, which keep the tag.
    pub skipped: Vec<SkippedNote>,
}

/// A smart folder whose search names a tag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderSearch {
    /// The folder's `id`.
    pub id: String,
    /// Its `name`.
    pub name: String,
    /// Its query.
    pub query: String,
}

/// A note a rename or removal changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedNote {
    /// Path relative to `notes/`.
    pub path: String,
    /// Its title (format.md §5.2).
    pub title: String,
    /// The hash of the content the plan was made from.
    pub hash: String,
    /// How many tags change in it.
    pub occurrences: usize,
}

/// A smart folder a rename changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedFolder {
    /// The folder's `id`.
    pub id: String,
    /// Its `name`.
    pub name: String,
    /// Its query now.
    pub query: String,
    /// Its query after the rename.
    pub renamed: String,
}

/// The setting for the tag of captured notes (ADR-0064), changed by a rename.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenamedCaptureTag {
    /// The tag now, without `#`.
    pub old: String,
    /// The tag after the rename, without `#`.
    pub renamed: String,
}

/// A note left as it is, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkippedNote {
    /// Path relative to `notes/`.
    pub path: String,
    /// Its title, or the path if it could not be read.
    pub title: String,
    /// Why, for the user.
    pub reason: String,
}

/// What a rename, a removal or an undo of either did. Serialized with
/// camelCase names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RetagOutcome {
    /// The notes written.
    pub changed: Vec<String>,
    /// The notes left as they are.
    pub skipped: Vec<SkippedNote>,
    /// How many smart folders changed.
    pub folders: usize,
    /// Why the smart folders could not be changed, if they could not.
    pub folders_error: Option<String>,
    /// The tag captured notes get now, without `#`, if it changed.
    pub capture_tag: Option<String>,
    /// Why the tag of captured notes could not be changed, if it could not.
    pub capture_tag_error: Option<String>,
}

/// What [`Vault::undo_retag`] needs to undo a rename or a removal: the text
/// each note had before, and the hash it had after. Kept by the app, not in
/// the vault.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RetagUndo {
    notes: Vec<(String, String, String)>,
    folders: Vec<PlannedFolder>,
    capture_tag: Option<RenamedCaptureTag>,
}

impl RetagUndo {
    /// `true` if the rename or removal wrote nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.notes.is_empty() && self.folders.is_empty() && self.capture_tag.is_none()
    }
}

impl Vault {
    /// What renaming per `rename` changes in the notes at `paths` (relative
    /// to `notes/`, e.g. those the index has under the old tag), in the smart
    /// folders and in the setting for the tag of captured notes. `merge` says
    /// whether the new tag exists already. Nothing is written.
    ///
    /// # Errors
    /// [`SmartFolderError`] if the smart folders or the settings cannot be read.
    pub fn plan_retag(
        &self,
        rename: &TagRename,
        paths: &[String],
        merge: bool,
    ) -> std::result::Result<RetagPlan, SmartFolderError> {
        let mut notes = Vec::new();
        let mut skipped = Vec::new();
        for path in paths {
            match self.read_note_text(path) {
                Ok(note) => {
                    if let Some(renamed) = rename.rename_text(&note.text) {
                        notes.push(PlannedNote {
                            path: note.path,
                            title: note.title,
                            hash: note.hash,
                            occurrences: renamed.occurrences,
                        });
                    }
                }
                Err(e) => skipped.push(SkippedNote {
                    path: path.clone(),
                    title: path.clone(),
                    reason: e.to_string(),
                }),
            }
        }
        let folders = self
            .smart_folders()?
            .list()
            .into_iter()
            .filter_map(|folder| {
                rename
                    .rename_query(&folder.query)
                    .map(|renamed| PlannedFolder {
                        id: folder.id,
                        name: folder.name,
                        query: folder.query,
                        renamed,
                    })
            })
            .collect();
        Ok(RetagPlan {
            old: rename.old().to_owned(),
            new: rename.new_name().to_owned(),
            merge,
            notes,
            folders,
            capture_tag: rename.rename_capture_tag(&self.settings()?),
            skipped,
        })
    }

    /// Carries out `plan`. Each note is renamed only if it still has the
    /// content the plan was made from, after a snapshot of it (format.md §7);
    /// a note changed since, or that cannot be written, is skipped and the
    /// others are still renamed. The smart folders (format.md §9 rule 7) and
    /// the tag of captured notes are renamed on their current content.
    /// Returns what was done and what [`Vault::undo_retag`] needs.
    ///
    /// # Errors
    /// [`InvalidRename`] (as an I/O error of kind `InvalidInput`) if the plan
    /// names no valid rename, or [`VaultError::ReadOnly`]; nothing is written
    /// then.
    pub fn apply_retag(&self, plan: &RetagPlan) -> Result<(RetagOutcome, RetagUndo)> {
        if let Some(why) = self.read_only() {
            return Err(VaultError::ReadOnly(why.to_owned()));
        }
        let rename = TagRename::new(&plan.old, &plan.new)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
        let (mut outcome, mut undo) = self.change_notes(&plan.notes, "rename", |text| {
            rename.rename_text(text).map(|r| r.text)
        });
        let renamed = self.edit_smart_folders(|folders| {
            let mut changed = Vec::new();
            for folder in folders.list() {
                if let Some(query) = rename.rename_query(&folder.query) {
                    folders.update(&folder.id, None, Some(&query), None)?;
                    changed.push(PlannedFolder {
                        id: folder.id,
                        name: folder.name,
                        query: folder.query,
                        renamed: query,
                    });
                }
            }
            Ok(changed)
        });
        match renamed {
            Ok(changed) => {
                outcome.folders = changed.len();
                undo.folders = changed;
            }
            Err(e) => outcome.folders_error = Some(e.to_string()),
        }
        match self.change_capture_tag(|settings| rename.rename_capture_tag(settings)) {
            Ok(changed) => {
                outcome.capture_tag = changed.as_ref().map(|c| c.renamed.clone());
                undo.capture_tag = changed;
            }
            Err(e) => outcome.capture_tag_error = Some(e.to_string()),
        }
        Ok((outcome, undo))
    }

    /// Changes the tag of captured notes as `change` says from the settings
    /// in the file; the change made, if any. The default tag is not written,
    /// as in Settings.
    fn change_capture_tag(
        &self,
        change: impl Fn(&VaultSettings) -> Option<RenamedCaptureTag>,
    ) -> Result<Option<RenamedCaptureTag>> {
        let mut made = None;
        self.edit_settings_with(|settings| {
            made = change(settings);
            made.iter()
                .map(|c| {
                    let tag = Some(c.renamed.clone());
                    Change::CaptureTag(tag.filter(|tag| *tag != settings.capture_tag.default))
                })
                .collect()
        })?;
        Ok(made)
    }

    /// Changes each of `notes` as `change` says, if it still has the content
    /// the plan (of a `what`, for the user) was made from, after a snapshot
    /// of it; the others are skipped. What was written, and what
    /// [`Vault::undo_retag`] needs.
    fn change_notes(
        &self,
        notes: &[PlannedNote],
        what: &str,
        change: impl Fn(&str) -> Option<String>,
    ) -> (RetagOutcome, RetagUndo) {
        let mut outcome = RetagOutcome::default();
        let mut undo = RetagUndo::default();
        for planned in notes {
            let skip = |reason: String| SkippedNote {
                path: planned.path.clone(),
                title: planned.title.clone(),
                reason,
            };
            match self.change_note(planned, &change) {
                Ok(Some((before, after_hash))) => {
                    outcome.changed.push(planned.path.clone());
                    undo.notes.push((planned.path.clone(), before, after_hash));
                }
                Ok(None) => {}
                Err(VaultError::Conflict { .. }) => outcome
                    .skipped
                    .push(skip(format!("It changed since the {what} was planned"))),
                Err(e) => outcome.skipped.push(skip(e.to_string())),
            }
        }
        (outcome, undo)
    }

    /// Changes one planned note as `change` says; the text it had and the
    /// hash it has now, or `None` if nothing changed.
    fn change_note(
        &self,
        planned: &PlannedNote,
        change: impl Fn(&str) -> Option<String>,
    ) -> Result<Option<(String, String)>> {
        let note = self.read_note_text(&planned.path)?;
        if note.hash != planned.hash {
            return Err(VaultError::Conflict {
                path: planned.path.clone(),
                current_hash: Some(note.hash),
            });
        }
        let Some(changed) = change(&note.text) else {
            return Ok(None);
        };
        self.snapshot_note(&note.path, Some(&note.text))?;
        let saved = self.write_note(&note.path, &changed, &note.hash)?;
        Ok(Some((note.text, saved.hash)))
    }

    /// What removing a tag per `removal` changes in the notes at `paths`
    /// (relative to `notes/`, e.g. those the index has under the tag and its
    /// subtags), and what stays: its subtags, the smart folders that search
    /// for it, and the tag of captured notes (ADR-0065 rule 7). Nothing is
    /// written.
    ///
    /// # Errors
    /// [`SmartFolderError`] if the smart folders or the settings cannot be read.
    pub fn plan_tag_removal(
        &self,
        removal: &TagRemoval,
        paths: &[String],
    ) -> std::result::Result<RemovalPlan, SmartFolderError> {
        let mut plan = RemovalPlan {
            tag: removal.name().to_owned(),
            notes: Vec::new(),
            tags: 0,
            words: 0,
            subtags: Vec::new(),
            folders: Vec::new(),
            capture_tag: false,
            skipped: Vec::new(),
        };
        let below = format!("{}/", removal.key());
        let mut subtags: Vec<(String, String)> = Vec::new();
        for path in paths {
            let note = match self.read_note_text(path) {
                Ok(note) => note,
                Err(e) => {
                    plan.skipped.push(SkippedNote {
                        path: path.clone(),
                        title: path.clone(),
                        reason: e.to_string(),
                    });
                    continue;
                }
            };
            for tag in extract_tags(&note.text) {
                if tag.key.starts_with(&below) && !subtags.iter().any(|(key, _)| *key == tag.key) {
                    subtags.push((tag.key, tag.name));
                }
            }
            if let Some(found) = removal.removal(&note.text) {
                plan.tags += found.tags;
                plan.words += found.words;
                plan.notes.push(PlannedNote {
                    path: note.path,
                    title: note.title,
                    hash: note.hash,
                    occurrences: found.tags,
                });
            }
        }
        subtags.sort();
        plan.subtags = subtags.into_iter().map(|(_, name)| name).collect();
        plan.folders = self
            .smart_folders()?
            .list()
            .into_iter()
            .filter(|folder| removal.in_query(&folder.query))
            .map(|folder| FolderSearch {
                id: folder.id,
                name: folder.name,
                query: folder.query,
            })
            .collect();
        plan.capture_tag = self
            .settings()?
            .inbox_tag()
            .is_some_and(|tag| normalize(tag) == removal.key());
        Ok(plan)
    }

    /// Carries out `plan`: each note loses the tag only if it still has the
    /// content the plan was made from, after a snapshot of it (format.md §7);
    /// a note changed since, or that cannot be written, is skipped and the
    /// others still change. Smart folders and settings are not touched.
    /// Returns what was done and what [`Vault::undo_retag`] needs.
    ///
    /// # Errors
    /// [`InvalidRename`] (as an I/O error of kind `InvalidInput`) if the plan
    /// names no tag, or [`VaultError::ReadOnly`]; nothing is written then.
    pub fn apply_tag_removal(&self, plan: &RemovalPlan) -> Result<(RetagOutcome, RetagUndo)> {
        if let Some(why) = self.read_only() {
            return Err(VaultError::ReadOnly(why.to_owned()));
        }
        let removal = TagRemoval::new(&plan.tag)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
        Ok(self.change_notes(&plan.notes, "removal", |text| removal.remove_text(text)))
    }

    /// Undoes a rename or a removal: each note that still has the content it
    /// wrote gets its earlier text back, after a snapshot of the current one;
    /// a note changed since is kept and listed. After a rename, smart folders
    /// whose query is still the renamed one get the old query back, and so
    /// does the tag of captured notes.
    ///
    /// # Errors
    /// [`VaultError::ReadOnly`]; nothing is written then.
    pub fn undo_retag(&self, undo: &RetagUndo) -> Result<RetagOutcome> {
        if let Some(why) = self.read_only() {
            return Err(VaultError::ReadOnly(why.to_owned()));
        }
        let mut outcome = RetagOutcome::default();
        for (path, before, after_hash) in &undo.notes {
            let restored = self.read_note_text(path).and_then(|note| {
                if note.hash != *after_hash {
                    return Err(VaultError::Conflict {
                        path: path.clone(),
                        current_hash: Some(note.hash),
                    });
                }
                self.snapshot_note(path, Some(&note.text))?;
                self.write_note(path, before, after_hash)
            });
            match restored {
                Ok(_) => outcome.changed.push(path.clone()),
                Err(e) => outcome.skipped.push(SkippedNote {
                    path: path.clone(),
                    title: path.clone(),
                    reason: match e {
                        VaultError::Conflict { .. } => {
                            "It changed again since, so it is kept".to_owned()
                        }
                        e => e.to_string(),
                    },
                }),
            }
        }
        if !undo.folders.is_empty() {
            let restored = self.edit_smart_folders(|folders| {
                let mut count = 0;
                for folder in folders.list() {
                    if let Some(old) = undo
                        .folders
                        .iter()
                        .find(|f| f.id == folder.id && f.renamed == folder.query)
                    {
                        folders.update(&folder.id, None, Some(&old.query), None)?;
                        count += 1;
                    }
                }
                Ok(count)
            });
            match restored {
                Ok(count) => outcome.folders = count,
                Err(e) => outcome.folders_error = Some(e.to_string()),
            }
        }
        if let Some(renamed) = &undo.capture_tag {
            let restored = self.change_capture_tag(|settings| {
                (settings.inbox_tag() == Some(renamed.renamed.as_str())).then(|| {
                    RenamedCaptureTag {
                        old: renamed.renamed.clone(),
                        renamed: renamed.old.clone(),
                    }
                })
            });
            match restored {
                Ok(changed) => outcome.capture_tag = changed.map(|c| c.renamed),
                Err(e) => outcome.capture_tag_error = Some(e.to_string()),
            }
        }
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::smart_folders::FolderSort;

    fn rename(old: &str, new: &str) -> TagRename {
        TagRename::new(old, new).unwrap()
    }

    fn renamed(old: &str, new: &str, text: &str) -> Option<String> {
        rename(old, new).rename_text(text).map(|r| r.text)
    }

    #[test]
    fn names_are_checked() {
        assert_eq!(rename("#radio", " Funk ").new_name(), "Funk");
        assert_eq!(rename("Gru\u{308}n", "x").old(), "Grün");
        for bad in ["", "#", "123", "a b", "00f", "radio/"] {
            assert!(
                matches!(TagRename::new("radio", bad), Err(InvalidRename::NotATag(_))),
                "{bad}"
            );
        }
        assert_eq!(
            TagRename::new("projects", "Projects/old"),
            Err(InvalidRename::IntoItself)
        );
        // Into its parent, or a spelling of itself, is fine.
        rename("projects/tuner", "projects");
        rename("radio", "Radio");
    }

    #[test]
    fn tags_and_subtags_are_renamed() {
        assert_eq!(
            renamed(
                "projects",
                "Work",
                "Tuner #Projects/Tuner and #projects, not #projectsX.\n"
            )
            .as_deref(),
            Some("Tuner #Work/Tuner and #Work, not #projectsX.\n")
        );
        assert_eq!(
            renamed("radio/qrp", "kits", "#Radio/QRP/40m #radio #radio/qrp-").as_deref(),
            Some("#kits/40m #radio #kits-")
        );
        assert_eq!(
            renamed("a", "b", "#a #a #A").map(|t| t.len()),
            Some("#b #b #b".len())
        );
        let r = rename("a", "b").rename_text("#a x #A").unwrap();
        assert_eq!(r.occurrences, 2);
        assert_eq!(renamed("radio", "funk", "no tags here"), None);
    }

    #[test]
    fn only_tags_change() {
        let text = "---\nid: x\nnote: '#radio'\n---\n\
            # Heading #radio\n\n\
            Real #radio, `#radio`, \\#radio, page#radio, [#radio](x.md#radio), \
            [x](https://e.org/#radio), C#radio, <span title=\"#radio\">#radio</span>\n\n\
            ```\n#radio\n```\n\n    #radio\n\n\
            ![#radio](p.png) $#radio$ **#radio** \\_#radio\n";
        let expected = "---\nid: x\nnote: '#radio'\n---\n\
            # Heading #funk\n\n\
            Real #funk, `#radio`, \\#radio, page#radio, [#funk](x.md#radio), \
            [x](https://e.org/#radio), C#radio, <span title=\"#radio\">#funk</span>\n\n\
            ```\n#radio\n```\n\n    #radio\n\n\
            ![#radio](p.png) $#radio$ **#funk** \\_#funk\n";
        assert_eq!(renamed("radio", "funk", text).as_deref(), Some(expected));
        assert_eq!(
            extract_tags(expected)
                .into_iter()
                .map(|t| t.key)
                .collect::<Vec<_>>(),
            ["funk"]
        );
    }

    // The example table of format.md §5.3: each tag found there is renamed,
    // and the rows without tags stay as they are.
    #[test]
    fn spec_examples() {
        let rows = [
            (
                "Antenna test #radio #projects/tuner",
                "projects",
                Some("Antenna test #radio #x/tuner"),
            ),
            ("# Heading", "heading", None),
            ("Colour #00ff00 and issue #123", "radio", None),
            ("Grüße an #Österreich", "österreich", Some("Grüße an #x")),
            ("`#notatag`", "notatag", None),
            ("https://example.com/page#anchor", "anchor", None),
            ("C# and F#", "radio", None),
            ("#cw_training, #m32.", "m32", Some("#cw_training, #x.")),
            (
                "Ideas to #add for the #decade",
                "decade",
                Some("Ideas to #add for the #x"),
            ),
            ("Not a tag: \\#literal", "literal", None),
        ];
        for (text, old, expected) in rows {
            assert_eq!(renamed(old, "x", text).as_deref(), expected, "{text}");
        }
    }

    #[test]
    fn decomposed_letters_stay_one_tag() {
        assert_eq!(
            renamed("grün", "green", "Farbe #Gru\u{308}n/hell.").as_deref(),
            Some("Farbe #green/hell.")
        );
    }

    #[test]
    fn a_spelling_rename_changes_only_other_spellings() {
        let r = rename("radio", "Radio")
            .rename_text("#Radio #radio #RADIO")
            .unwrap();
        assert_eq!(r.text, "#Radio #Radio #Radio");
        assert_eq!(r.occurrences, 2);
        assert_eq!(rename("radio", "Radio").rename_text("#Radio"), None);
    }

    #[test]
    fn queries_are_renamed() {
        let r = rename("radio", "Funk");
        assert_eq!(
            r.rename_query("#radio -#Radio/QRP (tag:radio OR tag:#radio/kits) \"#radio\" #radiox")
                .as_deref(),
            Some("#Funk -#Funk/QRP (tag:Funk OR tag:#Funk/kits) \"#radio\" #radiox")
        );
        assert_eq!(r.rename_query("#radio/"), Some("#Funk/".to_owned()));
        assert_eq!(r.rename_query("radio has:task"), None);
    }

    fn vault() -> (tempfile::TempDir, Vault) {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::create(dir.path()).unwrap();
        (dir, vault)
    }

    fn all(vault: &Vault) -> Vec<String> {
        vault
            .list_notes()
            .unwrap()
            .into_iter()
            .map(|n| n.path)
            .collect()
    }

    #[test]
    fn a_rename_is_planned_applied_and_undone() {
        let (dir, vault) = vault();
        vault
            .create_note("tuner.md", "# Tuner\n\n#Radio/QRP kit\n")
            .unwrap();
        vault
            .create_note("log.md", "# Log\n\n`#radio` only\n")
            .unwrap();
        vault.create_note("other.md", "# Other\n\n#cw\n").unwrap();
        vault
            .edit_smart_folders(|f| {
                f.add("QRP", "#radio/qrp -#done", None, FolderSort::default())?;
                f.add("CW", "#cw", None, FolderSort::default())
            })
            .unwrap();

        let rename = rename("radio", "Funk");
        let plan = vault.plan_retag(&rename, &all(&vault), false).unwrap();
        assert_eq!(plan.notes.len(), 1);
        assert_eq!(plan.notes[0].path, "tuner.md");
        assert_eq!(plan.notes[0].title, "Tuner");
        assert_eq!(plan.notes[0].occurrences, 1);
        assert_eq!(plan.folders.len(), 1);
        assert_eq!(plan.folders[0].renamed, "#Funk/qrp -#done");
        assert!(
            vault
                .read_note_text("tuner.md")
                .unwrap()
                .text
                .contains("#Radio/QRP"),
            "a plan writes nothing"
        );

        let before = vault.read_note_text("tuner.md").unwrap().text;
        let (outcome, undo) = vault.apply_retag(&plan).unwrap();
        assert_eq!(outcome.changed, ["tuner.md"]);
        assert!(outcome.skipped.is_empty());
        assert_eq!(outcome.folders, 1);
        let after = vault.read_note_text("tuner.md").unwrap().text;
        assert!(after.contains("#Funk/QRP kit"), "{after}");
        let versions = vault.versions("tuner.md").unwrap();
        assert!(!versions.is_empty(), "the old version is in the history");
        let queries: Vec<String> = vault
            .smart_folders()
            .unwrap()
            .list()
            .into_iter()
            .map(|f| f.query)
            .collect();
        assert_eq!(queries, ["#Funk/qrp -#done", "#cw"]);

        let undone = vault.undo_retag(&undo).unwrap();
        assert_eq!(undone.changed, ["tuner.md"]);
        assert_eq!(undone.folders, 1);
        let back = vault.read_note_text("tuner.md").unwrap().text;
        assert!(back.contains("#Radio/QRP kit"), "{back}");
        assert_eq!(
            front_matter_body(&back),
            front_matter_body(&before),
            "the body is as before"
        );
        let queries: Vec<String> = vault
            .smart_folders()
            .unwrap()
            .list()
            .into_iter()
            .map(|f| f.query)
            .collect();
        assert_eq!(queries, ["#radio/qrp -#done", "#cw"]);
        drop(dir);
    }

    fn front_matter_body(text: &str) -> &str {
        text.splitn(3, "---\n").nth(2).unwrap_or(text)
    }

    #[test]
    fn notes_changed_meanwhile_are_left_alone() {
        let (_dir, vault) = vault();
        vault.create_note("a.md", "# A\n\n#radio\n").unwrap();
        vault.create_note("b.md", "# B\n\n#radio\n").unwrap();
        let plan = vault
            .plan_retag(&rename("radio", "funk"), &all(&vault), false)
            .unwrap();
        assert_eq!(plan.notes.len(), 2);

        // Changed elsewhere after the plan: it is not renamed.
        let b = vault.note_file("b.md").unwrap();
        let changed = fs::read_to_string(&b).unwrap() + "more #radio\n";
        fs::write(&b, &changed).unwrap();
        let (outcome, undo) = vault.apply_retag(&plan).unwrap();
        assert_eq!(outcome.changed, ["a.md"]);
        assert_eq!(outcome.skipped.len(), 1);
        assert_eq!(outcome.skipped[0].path, "b.md");
        assert_eq!(fs::read_to_string(&b).unwrap(), changed);

        // Changed after the rename: the undo keeps it.
        let a = vault.note_file("a.md").unwrap();
        let edited = fs::read_to_string(&a).unwrap() + "edited\n";
        fs::write(&a, &edited).unwrap();
        let undone = vault.undo_retag(&undo).unwrap();
        assert!(undone.changed.is_empty());
        assert_eq!(undone.skipped.len(), 1);
        assert_eq!(fs::read_to_string(&a).unwrap(), edited);
    }

    fn settings_file(vault: &Vault) -> String {
        fs::read_to_string(vault.root().join(crate::layout::SETTINGS_FILE)).unwrap_or_default()
    }

    /// Renames `old` to `new` in the whole vault.
    fn retag(vault: &Vault, old: &str, new: &str) -> (RetagPlan, RetagOutcome, RetagUndo) {
        let plan = vault
            .plan_retag(&rename(old, new), &all(vault), false)
            .unwrap();
        let (outcome, undo) = vault.apply_retag(&plan).unwrap();
        (plan, outcome, undo)
    }

    #[test]
    fn the_tag_of_captured_notes_is_renamed_with_it() {
        let (_dir, vault) = vault();
        vault.create_note("a.md", "# A\n\n#inbox\n").unwrap();
        let root = vault.root().to_owned();
        fs::write(
            root.join(crate::layout::SETTINGS_FILE),
            "# mine\nchord_notation: german\n",
        )
        .unwrap();
        let before = settings_file(&vault);

        // The default tag, which the file does not name.
        let plan = vault
            .plan_retag(&rename("Inbox", "Eingang"), &all(&vault), false)
            .unwrap();
        let expected = RenamedCaptureTag {
            old: "inbox".to_owned(),
            renamed: "Eingang".to_owned(),
        };
        assert_eq!(plan.capture_tag, Some(expected));
        assert_eq!(settings_file(&vault), before, "a plan writes nothing");
        let (outcome, undo) = vault.apply_retag(&plan).unwrap();
        assert_eq!(outcome.capture_tag.as_deref(), Some("Eingang"));
        assert_eq!(outcome.capture_tag_error, None);
        assert_eq!(vault.settings().unwrap().inbox_tag(), Some("Eingang"));
        assert!(settings_file(&vault).starts_with(&before), "the rest stays");

        let undone = vault.undo_retag(&undo).unwrap();
        assert_eq!(undone.capture_tag.as_deref(), Some("inbox"));
        assert_eq!(settings_file(&vault), before, "the default is not written");
    }

    #[test]
    fn the_tag_of_captured_notes_moves_with_its_parent() {
        let (_dir, vault) = vault();
        let set = |tag: &str| {
            vault
                .edit_settings(&[Change::CaptureTag(Some(tag.to_owned()))])
                .unwrap();
        };
        set("todo/Neu");
        let (_, outcome, undo) = retag(&vault, "todo", "work/open");
        assert_eq!(outcome.capture_tag.as_deref(), Some("work/open/Neu"));
        assert!(!undo.is_empty(), "the setting alone can be undone");
        vault.undo_retag(&undo).unwrap();
        assert_eq!(vault.settings().unwrap().inbox_tag(), Some("todo/Neu"));

        // Another tag, also one that only begins alike, leaves it alone.
        for old in ["todo/ne", "tod", "neu"] {
            let (plan, outcome, undo) = retag(&vault, old, "x");
            assert_eq!(plan.capture_tag, None, "{old}");
            assert_eq!(outcome.capture_tag, None, "{old}");
            assert!(undo.is_empty(), "{old}");
        }
        // Turned off, it stays off.
        set("");
        let (plan, outcome, _) = retag(&vault, "inbox", "x");
        assert_eq!((plan.capture_tag, outcome.capture_tag), (None, None));
        assert_eq!(vault.settings().unwrap().inbox_tag(), None);
    }

    #[test]
    fn an_undo_keeps_a_tag_of_captured_notes_chosen_since() {
        let (_dir, vault) = vault();
        let (_, _, undo) = retag(&vault, "inbox", "Eingang");
        vault
            .edit_settings(&[Change::CaptureTag(Some("later".to_owned()))])
            .unwrap();
        let undone = vault.undo_retag(&undo).unwrap();
        assert_eq!(undone.capture_tag, None);
        assert_eq!(vault.settings().unwrap().inbox_tag(), Some("later"));
    }

    #[test]
    fn a_merge_keeps_every_occurrence() {
        let (_dir, vault) = vault();
        vault
            .create_note("a.md", "# A\n\n#ham #amateurfunk\n")
            .unwrap();
        let plan = vault
            .plan_retag(&rename("ham", "Amateurfunk"), &all(&vault), true)
            .unwrap();
        assert!(plan.merge);
        vault.apply_retag(&plan).unwrap();
        let text = vault.read_note_text("a.md").unwrap().text;
        assert!(text.contains("#Amateurfunk #amateurfunk"), "{text}");
    }

    fn removed(tag: &str, text: &str) -> Option<String> {
        TagRemoval::new(tag).unwrap().remove_text(text)
    }

    #[test]
    fn a_removal_needs_a_tag() {
        assert_eq!(TagRemoval::new("#Inbox").unwrap().name(), "Inbox");
        assert_eq!(TagRemoval::new("Inbox").unwrap().key(), "inbox");
        for bad in ["", "#", "123", "a b"] {
            assert!(TagRemoval::new(bad).is_err(), "{bad}");
        }
    }

    // The example table of format.md §5.3: each tag found there is removed,
    // here only its `#` as none stands on a line of tags; the rest stays.
    #[test]
    fn spec_examples_lose_the_tag() {
        let rows = [
            (
                "Antenna test #radio #projects/tuner",
                "radio",
                Some("Antenna test radio #projects/tuner"),
            ),
            (
                "Antenna test #radio #projects/tuner",
                "projects/tuner",
                Some("Antenna test #radio projects/tuner"),
            ),
            ("Antenna test #radio #projects/tuner", "projects", None),
            ("# Heading", "heading", None),
            ("Colour #00ff00 and issue #123", "radio", None),
            (
                "Grüße an #Österreich",
                "österreich",
                Some("Grüße an Österreich"),
            ),
            ("`#notatag`", "notatag", None),
            ("https://example.com/page#anchor", "anchor", None),
            ("C# and F#", "radio", None),
            ("#cw_training, #m32.", "m32", Some("#cw_training, m32.")),
            (
                "Ideas to #add for the #decade",
                "decade",
                Some("Ideas to #add for the decade"),
            ),
            ("Not a tag: \\#literal", "literal", None),
        ];
        for (text, tag, expected) in rows {
            assert_eq!(removed(tag, text).as_deref(), expected, "{text}");
        }
    }

    #[test]
    fn a_tag_goes_from_a_line_of_tags() {
        let rows = [
            // First, last, middle and only tag of the line.
            ("Text\n\n#inbox #radio\n", "Text\n\n#radio\n"),
            ("Text\n\n#radio #inbox\n", "Text\n\n#radio\n"),
            ("Text\n\n#a #inbox #b\n", "Text\n\n#a #b\n"),
            ("Text\n\n#inbox\n", "Text\n"),
            // The same tag twice, in any spelling.
            ("Text\n\n#inbox #radio #Inbox\n", "Text\n\n#radio\n"),
            ("Text\n\n#inbox #INBOX\n", "Text\n"),
            // Spaces the user wrote stay, but for the one that set the tag apart.
            ("Text\n\n  #inbox   #a\t#b  \n", "Text\n\n  #a\t#b  \n"),
            ("Text\n\n#a  #inbox #b\n", "Text\n\n#a #b\n"),
            // Line breaks as written, and no final one.
            ("Text\r\n\r\n#inbox\r\n", "Text\r\n"),
            ("Text\r\n\r\n#radio #inbox\r\n", "Text\r\n\r\n#radio\r\n"),
            ("Text\n\n#inbox", "Text\n"),
            ("Text\n#inbox", "Text\n"),
            ("#inbox", ""),
        ];
        for (text, expected) in rows {
            assert_eq!(
                removed("inbox", text).as_deref(),
                Some(expected),
                "{text:?}"
            );
        }
    }

    #[test]
    fn lines_of_tags_at_the_top_middle_and_end() {
        let front = "---\nid: 01J\n---\n";
        // At the top: the empty line below stays, as no empty line is above.
        assert_eq!(
            removed("inbox", &format!("{front}#inbox\n\nText\n")),
            Some(format!("{front}\nText\n"))
        );
        // In the middle, between empty lines: one of them goes with it.
        assert_eq!(
            removed("inbox", "First\n\n#inbox\n\nSecond\n").as_deref(),
            Some("First\n\nSecond\n")
        );
        // In the middle of a paragraph: only the line goes.
        assert_eq!(
            removed("inbox", "First\n#inbox\nSecond\n").as_deref(),
            Some("First\nSecond\n")
        );
        // Under the text, and two lines of tags.
        assert_eq!(
            removed("inbox", "Text\n\n#inbox\n#inbox #radio\n").as_deref(),
            Some("Text\n\n#radio\n")
        );
        assert_eq!(
            removed("inbox", "Text\n\n#inbox\n\n#inbox\n").as_deref(),
            Some("Text\n")
        );
        // The front matter is not a line of tags.
        assert_eq!(removed("inbox", "---\ntags: '#inbox'\n---\nText\n"), None);
    }

    #[test]
    fn inside_text_only_the_hash_goes() {
        let rows = [
            ("Notes on #inbox from Graz\n", "Notes on inbox from Graz\n"),
            ("- Call Anna #inbox\n", "- Call Anna inbox\n"),
            ("- #inbox\n", "- inbox\n"),
            ("- [ ] #inbox #radio\n", "- [ ] inbox #radio\n"),
            ("> #inbox #radio\n", "> inbox #radio\n"),
            ("# Title #inbox\n", "# Title inbox\n"),
            (
                "| a | #inbox |\n| - | - |\n| #inbox | b |\n",
                "| a | inbox |\n| - | - |\n| inbox | b |\n",
            ),
            (
                "[#inbox](x.md) and [x](y.md#inbox)\n",
                "[inbox](x.md) and [x](y.md#inbox)\n",
            ),
            ("**#inbox** #inbox.\n", "**inbox** inbox.\n"),
            ("#inbox, #radio\n", "inbox, #radio\n"),
            ("#inbox-\n", "inbox-\n"),
        ];
        for (text, expected) in rows {
            assert_eq!(
                removed("inbox", text).as_deref(),
                Some(expected),
                "{text:?}"
            );
        }
        let r = TagRemoval::new("inbox")
            .unwrap()
            .removal("Call #inbox\n\n#inbox #a\n")
            .unwrap();
        assert_eq!((r.tags, r.words), (2, 1));
    }

    #[test]
    fn only_real_tags_go() {
        let text = "Real #inbox, `#inbox`, \\#inbox, page#inbox, C#inbox, \
            <span title=\"#inbox\">x</span>\n\n```\n#inbox\n```\n\n    #inbox\n\n\
            ![#inbox](p.png) $#inbox$\n";
        let expected = "Real inbox, `#inbox`, \\#inbox, page#inbox, C#inbox, \
            <span title=\"#inbox\">x</span>\n\n```\n#inbox\n```\n\n    #inbox\n\n\
            ![#inbox](p.png) $#inbox$\n";
        assert_eq!(removed("inbox", text).as_deref(), Some(expected));
        // A line with a tag and something else that is no tag is no line of tags.
        assert_eq!(
            removed("inbox", "#inbox `#x`\n").as_deref(),
            Some("inbox `#x`\n")
        );
        assert_eq!(
            removed("inbox", "#inbox #00f\n").as_deref(),
            Some("inbox #00f\n")
        );
    }

    #[test]
    fn subtags_stay() {
        assert_eq!(removed("inbox", "#inbox/later #Inbox/x\n"), None);
        assert_eq!(
            removed("inbox", "Text\n\n#inbox #inbox/later\n").as_deref(),
            Some("Text\n\n#inbox/later\n")
        );
        assert_eq!(
            removed("inbox/later", "Text\n\n#inbox #inbox/later\n").as_deref(),
            Some("Text\n\n#inbox\n")
        );
    }

    #[test]
    fn a_line_stays_where_taking_it_out_changes_the_text_around() {
        let rows = [
            // A paragraph's first line: the second would start a list…
            ("#inbox\n1986. A good year\n", "inbox\n1986. A good year\n"),
            ("#inbox\n2. Two\n", "inbox\n2. Two\n"),
            // …or a code block…
            ("#inbox\n    not code\n", "inbox\n    not code\n"),
            // …and a heading would become a rule or a paragraph.
            ("#inbox\n---\n", "inbox\n---\n"),
            ("#inbox\n===\n", "inbox\n===\n"),
            // Two lists would become one.
            ("- a\n\n#inbox\n\n- b\n", "- a\n\ninbox\n\n- b\n"),
        ];
        for (text, expected) in rows {
            assert_eq!(
                removed("inbox", text).as_deref(),
                Some(expected),
                "{text:?}"
            );
        }
        // Where the next line does not change, the line goes.
        for (text, expected) in [
            ("#inbox\nA good year\n", "A good year\n"),
            ("Text\n#inbox\n1. One\n", "Text\n1. One\n"),
            ("- a\n\n  #inbox\n", "- a\n"),
            ("> quote\n#inbox\n", "> quote\n"),
            ("# Title\n\n#inbox\n\n## Part\n", "# Title\n\n## Part\n"),
        ] {
            assert_eq!(
                removed("inbox", text).as_deref(),
                Some(expected),
                "{text:?}"
            );
        }
        // A list may start under a paragraph anyway.
        assert_eq!(
            removed("inbox", "#inbox\n- a list\n").as_deref(),
            Some("- a list\n")
        );
        let r = TagRemoval::new("inbox")
            .unwrap()
            .removal("#inbox #Inbox\n1986. A good year\n")
            .unwrap();
        assert_eq!((r.tags, r.words), (2, 2));
    }

    #[test]
    fn queries_name_the_tag() {
        let r = TagRemoval::new("Inbox").unwrap();
        assert!(r.in_query("#inbox"));
        assert!(r.in_query("#radio -tag:#INBOX"));
        assert!(!r.in_query("#inbox/later \"#inbox\" inbox"));
    }

    #[test]
    fn a_removal_is_planned_applied_and_undone() {
        let (_dir, vault) = vault();
        vault
            .create_note("a.md", "# A\n\nCall Anna #inbox\n\n#inbox #radio\n")
            .unwrap();
        vault.create_note("b.md", "# B\n\n#Inbox/later\n").unwrap();
        vault.create_note("c.md", "# C\n\n#radio\n").unwrap();
        vault
            .edit_smart_folders(|f| {
                f.add("Inbox", "#inbox", None, FolderSort::default())?;
                f.add("Later", "#inbox/later", None, FolderSort::default())
            })
            .unwrap();
        let settings = settings_file(&vault);

        let removal = TagRemoval::new("inbox").unwrap();
        let plan = vault.plan_tag_removal(&removal, &all(&vault)).unwrap();
        assert_eq!(plan.tag, "inbox");
        assert_eq!(plan.notes.len(), 1);
        assert_eq!(plan.notes[0].title, "A");
        assert_eq!(plan.notes[0].occurrences, 2);
        assert_eq!((plan.tags, plan.words), (2, 1));
        assert_eq!(plan.subtags, ["Inbox/later"]);
        assert_eq!(plan.folders.len(), 1);
        assert_eq!(plan.folders[0].name, "Inbox");
        assert!(plan.capture_tag, "the default tag of captured notes");
        assert!(plan.skipped.is_empty());

        let before = vault.read_note_text("a.md").unwrap().text;
        let (outcome, undo) = vault.apply_tag_removal(&plan).unwrap();
        assert_eq!(outcome.changed, ["a.md"]);
        assert_eq!((outcome.folders, outcome.capture_tag), (0, None));
        let after = vault.read_note_text("a.md").unwrap().text;
        assert!(after.ends_with("\nCall Anna inbox\n\n#radio\n"), "{after}");
        assert!(!vault.versions("a.md").unwrap().is_empty());
        assert_eq!(settings_file(&vault), settings, "the setting stays");
        let queries: Vec<String> = vault
            .smart_folders()
            .unwrap()
            .list()
            .into_iter()
            .map(|f| f.query)
            .collect();
        assert_eq!(queries, ["#inbox", "#inbox/later"], "the searches stay");

        let undone = vault.undo_retag(&undo).unwrap();
        assert_eq!(undone.changed, ["a.md"]);
        let back = vault.read_note_text("a.md").unwrap().text;
        assert_eq!(front_matter_body(&back), front_matter_body(&before));
    }

    #[test]
    fn a_removal_leaves_notes_changed_meanwhile() {
        let (_dir, vault) = vault();
        vault.create_note("a.md", "# A\n\n#inbox\n").unwrap();
        vault.create_note("b.md", "# B\n\n#inbox\n").unwrap();
        let removal = TagRemoval::new("inbox").unwrap();
        let plan = vault.plan_tag_removal(&removal, &all(&vault)).unwrap();
        let b = vault.note_file("b.md").unwrap();
        let changed = fs::read_to_string(&b).unwrap() + "more\n";
        fs::write(&b, &changed).unwrap();
        let (outcome, undo) = vault.apply_tag_removal(&plan).unwrap();
        assert_eq!(outcome.changed, ["a.md"]);
        assert_eq!(outcome.skipped[0].path, "b.md");
        assert_eq!(
            outcome.skipped[0].reason,
            "It changed since the removal was planned"
        );
        assert_eq!(fs::read_to_string(&b).unwrap(), changed);

        let a = vault.note_file("a.md").unwrap();
        let edited = fs::read_to_string(&a).unwrap() + "edited\n";
        fs::write(&a, &edited).unwrap();
        let undone = vault.undo_retag(&undo).unwrap();
        assert!(undone.changed.is_empty());
        assert_eq!(fs::read_to_string(&a).unwrap(), edited);
    }

    #[test]
    fn another_tag_of_captured_notes_is_not_reported() {
        let (_dir, vault) = vault();
        vault
            .edit_settings(&[Change::CaptureTag(Some("Eingang".to_owned()))])
            .unwrap();
        let plan = vault
            .plan_tag_removal(&TagRemoval::new("inbox").unwrap(), &[])
            .unwrap();
        assert!(!plan.capture_tag);
        let plan = vault
            .plan_tag_removal(&TagRemoval::new("eingang").unwrap(), &[])
            .unwrap();
        assert!(plan.capture_tag);
    }

    #[test]
    fn letters_count_on() {
        assert_eq!(letters(0), "a");
        assert_eq!(letters(25), "z");
        assert_eq!(letters(26), "ba");
    }
}
