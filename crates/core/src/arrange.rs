// SPDX-License-Identifier: Apache-2.0
//! Putting the entries of a book note, or of any note with links in lists,
//! into another order (ADR-0070 rules 7 to 9). An entry is a list item whose
//! own text is nothing but links to notes; the note's headings divide the
//! entries into sections. Only the lines of entries move.

use std::collections::HashSet;
use std::ops::Range;

use comrak::nodes::{AstNode, ListType, NodeValue};
use comrak::{Arena, parse_document};
use serde::Serialize;

use crate::collect::{Marker, is_entry};
use crate::tags::parse_options;
use crate::vault::skip_front_matter;
use crate::word_count::final_tag_line;

/// A row of the list to arrange, in the order of the note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Row {
    /// A heading, which stays where it is. The note's title is not among them.
    Heading {
        /// 1 to 6.
        level: u8,
        /// What it reads as, without its marks.
        text: String,
    },
    /// An entry.
    Entry {
        /// Its place among the entries of the note, from 0.
        id: usize,
        /// Its text, i.e. that of its links.
        text: String,
        /// How many list items are nested under it and move along.
        nested: usize,
    },
}

/// The entries of the note `text` with the headings between them.
#[must_use]
pub fn rows(text: &str) -> Vec<Row> {
    let found = Found::of(text);
    let mut headings = found.headings.into_iter().peekable();
    let mut rows = Vec::new();
    for (id, entry) in found.entries.into_iter().enumerate() {
        while let Some(heading) = headings.next_if(|h| h.line < entry.lines.start) {
            rows.push(heading.row());
        }
        rows.push(Row::Entry {
            id,
            text: entry.text,
            nested: entry.nested,
        });
    }
    rows.extend(headings.map(Heading::row));
    rows
}

/// How many entries the note `text` has.
#[must_use]
pub fn entry_count(text: &str) -> usize {
    Found::of(text).entries.len()
}

/// `text` with its entries in another order: `sections` has the ids of
/// [`rows`] before the first heading, then those under each heading. An entry
/// goes to the list of the entry before it, or else after it; a section
/// without a list gets one at its end. Entries that keep their order among
/// themselves stay where they are.
///
/// `None` if `sections` does not have each entry of `text` once, or if the
/// moved lines would not be the same entries in their new places.
#[must_use]
pub fn arranged(text: &str, sections: &[Vec<usize>]) -> Option<String> {
    let found = Found::of(text);
    let ids: HashSet<usize> = sections.iter().flatten().copied().collect();
    let count = found.entries.len();
    if sections.len() != found.headings.len() + 1
        || sections.iter().map(Vec::len).sum::<usize>() != count
        || ids.len() != count
        || ids.iter().any(|&id| id >= count)
    {
        return None;
    }
    if sections.iter().flatten().copied().eq(0..count)
        && (0..count).all(|id| sections[found.section(id)].contains(&id))
    {
        return Some(text.to_owned());
    }
    let out = Rewrite::new(text, &found).arrange(sections);
    is_as_asked(&found, &Found::of(&out), sections).then_some(out)
}

/// Whether the note read again has the same headings, with the entries under
/// them that `sections` asks for.
fn is_as_asked(before: &Found, after: &Found, sections: &[Vec<usize>]) -> bool {
    let same_headings = before
        .headings
        .iter()
        .map(|h| (h.level, &h.text))
        .eq(after.headings.iter().map(|h| (h.level, &h.text)));
    let asked = sections
        .iter()
        .enumerate()
        .flat_map(|(section, ids)| ids.iter().map(move |&id| (section, &before.entries[id])))
        .map(|(section, e)| (section, &e.text, &e.links, e.nested));
    let got = after
        .entries
        .iter()
        .enumerate()
        .map(|(id, e)| (after.section(id), &e.text, &e.links, e.nested));
    same_headings && asked.eq(got)
}

/// A heading that divides the entries.
struct Heading {
    line: usize,
    level: u8,
    text: String,
}

impl Heading {
    fn row(self) -> Row {
        Row::Heading {
            level: self.level,
            text: self.text,
        }
    }
}

struct Entry {
    /// Its lines, counted from 0, with what is nested under it and without
    /// the empty lines after it.
    lines: Range<usize>,
    /// Where its marker starts in its first line, in bytes.
    column: usize,
    text: String,
    /// Where its links lead, those nested under it too.
    links: Vec<String>,
    nested: usize,
    list: List,
}

/// The list an entry is in.
#[derive(Clone, Copy, PartialEq, Eq)]
struct List {
    /// Where it starts: line and column.
    at: (usize, usize),
    /// How a numbered list is numbered.
    numbers: Option<Numbers>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Numbers {
    first: usize,
    /// 0 for a list that has the same number throughout, else 1.
    step: usize,
}

struct Found {
    headings: Vec<Heading>,
    entries: Vec<Entry>,
}

impl Found {
    fn of(text: &str) -> Self {
        let arena = Arena::new();
        let root = parse_document(&arena, text, &parse_options());
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        // The first line names the note (format.md §5.2): a heading there is
        // its title, and nothing may go above it.
        let headings = root
            .children()
            .filter(|n| !matches!(n.data().value, NodeValue::FrontMatter(_)))
            .skip(1)
            .filter_map(|node| {
                let NodeValue::Heading(heading) = &node.data().value else {
                    return None;
                };
                Some(Heading {
                    line: node.data().sourcepos.start.line.checked_sub(1)?,
                    level: heading.level,
                    text: text_of(node),
                })
            })
            .collect();
        let entries = root
            .descendants()
            .filter(|n| is_entry(n) && !n.ancestors().skip(1).any(is_entry))
            .filter_map(|n| Entry::of(n, &lines))
            .collect();
        Self { headings, entries }
    }

    /// The section the entry `id` is in: how many headings stand before it.
    fn section(&self, id: usize) -> usize {
        let line = self.entries[id].lines.start;
        self.headings.partition_point(|h| h.line < line)
    }
}

impl Entry {
    /// `None` for an item that shares its first line with something before it,
    /// such as the `>` of a quote: its lines cannot be moved as they are.
    fn of<'a>(item: &'a AstNode<'a>, note: &[&str]) -> Option<Self> {
        let pos = item.data().sourcepos;
        let first = pos.start.line.checked_sub(1)?;
        let column = pos.start.column.checked_sub(1)?;
        if !note.get(first)?.get(..column)?.trim().is_empty() {
            return None;
        }
        let mut end = pos.end.line.min(note.len());
        while end > first + 1 && note[end - 1].trim().is_empty() {
            end -= 1; // empty lines after it belong to what follows
        }
        let mut links = Vec::new();
        let mut nested = 0;
        for node in item.descendants().skip(1) {
            match &node.data().value {
                NodeValue::Link(link) => links.push(link.url.clone()),
                NodeValue::WikiLink(link) => links.push(link.url.clone()),
                NodeValue::Item(_) | NodeValue::TaskItem(_) => nested += 1,
                _ => {}
            }
        }
        let own = item.first_child().map(text_of).unwrap_or_default();
        Some(Self {
            lines: first..end.max(first + 1),
            column,
            text: if own.is_empty() {
                links.first().cloned().unwrap_or_default()
            } else {
                own
            },
            links,
            nested,
            list: List::of(item.parent()?, note)?,
        })
    }
}

impl List {
    fn of<'a>(list: &'a AstNode<'a>, lines: &[&str]) -> Option<Self> {
        let start = list.data().sourcepos.start;
        let numbered =
            matches!(&list.data().value, NodeValue::List(l) if l.list_type == ListType::Ordered);
        let numbers = if numbered {
            let all: Vec<usize> = list
                .children()
                .map(|item| {
                    let at = item.data().sourcepos.start;
                    let line = lines.get(at.line.checked_sub(1)?)?;
                    Marker::of(line.get(at.column.checked_sub(1)?..)?, String::new())?.number
                })
                .collect::<Option<_>>()?;
            let first = *all.first()?;
            Some(Numbers {
                first,
                step: usize::from(all.len() < 2 || all.iter().any(|&n| n != first)),
            })
        } else {
            None
        };
        Some(Self {
            at: (start.line, start.column),
            numbers,
        })
    }
}

/// What `node` reads as, without its marks.
fn text_of<'a>(node: &'a AstNode<'a>) -> String {
    let mut out = String::new();
    for node in node.descendants() {
        match &node.data().value {
            NodeValue::Text(text) => out.push_str(text),
            NodeValue::Code(code) => out.push_str(&code.literal),
            NodeValue::SoftBreak | NodeValue::LineBreak => out.push(' '),
            _ => {}
        }
    }
    out.trim().to_owned()
}

/// Entries of one list with nothing but empty lines between them.
struct Run {
    lines: Range<usize>,
    section: usize,
    list: List,
    /// The first entry in it: a moved one is written as that is.
    model: usize,
    /// The entries it had.
    had: Vec<usize>,
    /// The empty lines between two of them.
    gaps: Vec<Range<usize>>,
}

struct Rewrite<'a> {
    found: &'a Found,
    /// The lines of the note, each with its end.
    lines: Vec<String>,
    eol: &'static str,
    /// Whether the note's last line has no end.
    open_end: bool,
    /// Where the note's final line of tags is.
    tag_line: usize,
    runs: Vec<Run>,
}

/// A list to start: before which line, with which entries.
type NewList = (usize, Vec<usize>);

/// A numbered list to number again: an item of it, by line and column.
type Renumber = (usize, usize, Numbers);

impl<'a> Rewrite<'a> {
    fn new(text: &str, found: &'a Found) -> Self {
        let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_owned).collect();
        let open_end = !text.is_empty() && !text.ends_with('\n');
        if let Some(last) = lines.last_mut().filter(|_| open_end) {
            last.push_str(eol);
        }
        let body = skip_front_matter(text);
        let tag_line = final_tag_line(body).map_or(lines.len(), |tags| {
            text[..text.len() - body.len() + tags.start]
                .split_inclusive('\n')
                .count()
        });
        let mut runs: Vec<Run> = Vec::new();
        for (id, entry) in found.entries.iter().enumerate() {
            let section = found.section(id);
            if let Some(run) = runs.last_mut().filter(|run| {
                run.section == section
                    && run.list == entry.list
                    && run.lines.end <= entry.lines.start
                    && lines[run.lines.end..entry.lines.start]
                        .iter()
                        .all(|l| is_blank(l))
            }) {
                run.gaps.push(run.lines.end..entry.lines.start);
                run.lines.end = entry.lines.end;
                run.had.push(id);
            } else {
                runs.push(Run {
                    lines: entry.lines.clone(),
                    section,
                    list: entry.list,
                    model: id,
                    had: vec![id],
                    gaps: Vec::new(),
                });
            }
        }
        Self {
            found,
            lines,
            eol,
            open_end,
            tag_line,
            runs,
        }
    }

    fn arrange(&self, sections: &[Vec<usize>]) -> String {
        let (runs, new_lists) = self.places(sections);
        let mut out: Vec<String> = Vec::new();
        let mut renumber: Vec<Renumber> = Vec::new();
        let mut at = 0;
        let mut new_lists = new_lists.into_iter().peekable();
        for (run, ids) in self.runs.iter().zip(&runs) {
            while let Some((line, ids)) = new_lists.next_if(|(line, _)| *line <= run.lines.start) {
                self.copy(&mut out, &mut at, line);
                self.start_list(&mut out, line, &ids);
            }
            self.copy(&mut out, &mut at, run.lines.start);
            at = run.lines.end;
            if *ids == run.had {
                out.extend_from_slice(&self.lines[run.lines.clone()]);
                continue;
            }
            if ids.is_empty() && out.last().is_none_or(|l| is_blank(l)) {
                // One empty line is enough where the list was.
                while self.lines.get(at).is_some_and(|l| is_blank(l)) {
                    at += 1;
                }
            }
            if let Some(numbers) = run.list.numbers {
                // Without entries, an item after them may be of the same list.
                renumber.push((out.len(), self.found.entries[run.model].column, numbers));
            }
            self.write_run(&mut out, run, ids);
        }
        for (line, ids) in new_lists {
            self.copy(&mut out, &mut at, line);
            self.start_list(&mut out, line, &ids);
        }
        self.copy(&mut out, &mut at, self.lines.len());
        for (line, column, numbers) in renumber {
            number_again(&mut out, line, column, numbers);
        }
        let mut text = out.concat();
        if self.open_end && text.ends_with(self.eol) {
            text.truncate(text.len() - self.eol.len());
        }
        text
    }

    /// The entries each run gets, and the lists to start: before which line,
    /// with which entries.
    fn places(&self, sections: &[Vec<usize>]) -> (Vec<Vec<usize>>, Vec<NewList>) {
        let mut runs = vec![Vec::new(); self.runs.len()];
        let mut new_lists = Vec::new();
        let run_of: Vec<usize> = (0..self.runs.len())
            .flat_map(|run| self.runs[run].had.iter().map(move |_| run))
            .collect();
        for (section, ids) in sections.iter().enumerate() {
            let own: Vec<usize> = ids
                .iter()
                .copied()
                .filter(|&id| self.runs[run_of[id]].section == section)
                .collect();
            let stay = longest_rising(&own);
            let first = ids
                .iter()
                .find(|id| stay.contains(id))
                .map(|&id| run_of[id])
                .or_else(|| self.runs.iter().position(|run| run.section == section));
            let Some(mut run) = first else {
                if !ids.is_empty() {
                    new_lists.push((self.end_of(section), ids.clone()));
                }
                continue;
            };
            for id in ids {
                if stay.contains(id) {
                    run = run_of[*id];
                }
                runs[run].push(*id);
            }
        }
        (runs, new_lists)
    }

    /// The line a list goes before that is started at the end of `section`.
    fn end_of(&self, section: usize) -> usize {
        let start = section
            .checked_sub(1)
            .map_or(0, |before| self.found.headings[before].line + 1);
        let next = self.found.headings.get(section).map(|h| h.line);
        let mut end = next.unwrap_or(self.lines.len());
        if (start..end).contains(&self.tag_line) {
            end = self.tag_line;
        }
        while end > start && is_blank(&self.lines[end - 1]) {
            end -= 1;
        }
        end
    }

    /// Copies the lines from `at` to before `to`.
    fn copy(&self, out: &mut Vec<String>, at: &mut usize, to: usize) {
        if *at < to {
            out.extend_from_slice(&self.lines[*at..to]);
            *at = to;
        }
    }

    /// Writes `ids` as a list of their own before `line`.
    fn start_list(&self, out: &mut Vec<String>, line: usize, ids: &[usize]) {
        if out.last().is_some_and(|l| !is_blank(l)) {
            out.push(self.eol.to_owned());
        }
        for &id in ids {
            self.write_entry(out, id, &Marker::bullet(String::new()));
        }
        if self.lines.get(line).is_some_and(|l| !is_blank(l)) {
            out.push(self.eol.to_owned());
        }
    }

    fn write_run(&self, out: &mut Vec<String>, run: &Run, ids: &[usize]) {
        let model = &self.found.entries[run.model];
        let line = &self.lines[model.lines.start];
        let (indent, item) = line.split_at(model.column);
        let Some(marker) = Marker::of(item, indent.to_owned()) else {
            return;
        };
        for (place, &id) in ids.iter().enumerate() {
            if place > 0
                && let Some(gap) = run.gaps.get(place - 1).or(run.gaps.last())
            {
                out.extend_from_slice(&self.lines[gap.clone()]);
            }
            self.write_entry(out, id, &marker);
        }
    }

    /// Writes the lines of the entry `id` with `marker` before it.
    fn write_entry(&self, out: &mut Vec<String>, id: usize, marker: &Marker) {
        let entry = &self.found.entries[id];
        let start = out.len();
        out.extend_from_slice(&self.lines[entry.lines.clone()]);
        set_marker(&mut out[start..], entry.column, marker);
    }
}

/// Gives the list item written in `lines`, whose marker is at `column`,
/// another marker, and moves the lines below it along, so that they stay
/// nested under it.
fn set_marker(lines: &mut [String], column: usize, marker: &Marker) {
    let Some((first, below)) = lines.split_first_mut() else {
        return;
    };
    let item = &first[column..];
    let digits = item.len() - item.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let old = digits + 1;
    let sign = marker.sign();
    let before = column + old;
    let after = marker.indent.len() + sign.len();
    let line = format!("{}{sign}{}", marker.indent, &item[old..]);
    *first = line;
    for line in below.iter_mut().filter(|l| !is_blank(l)) {
        if after > before {
            line.insert_str(0, &" ".repeat(after - before));
        } else if after < before {
            if line.starts_with('\t') {
                line.replace_range(..1, "    ");
            }
            let spaces = line.len() - line.trim_start_matches(' ').len();
            line.replace_range(..spaces.min(before - after), "");
        }
    }
}

/// Numbers the list again that has an item at `line` and `column`, if there is
/// one. The number of lines stays the same.
fn number_again(lines: &mut [String], line: usize, column: usize, numbers: Numbers) {
    let text = lines.concat();
    let arena = Arena::new();
    let root = parse_document(&arena, &text, &parse_options());
    let Some(list) = root.descendants().find_map(|node| {
        let start = node.data().sourcepos.start;
        let is_item = matches!(
            node.data().value,
            NodeValue::Item(_) | NodeValue::TaskItem(_)
        );
        (is_item && (start.line, start.column) == (line + 1, column + 1))
            .then(|| node.parent())
            .flatten()
    }) else {
        return;
    };
    for (place, item) in list.children().enumerate() {
        let pos = item.data().sourcepos;
        let (first, column) = (pos.start.line - 1, pos.start.column - 1);
        let end = pos.end.line.clamp(first + 1, lines.len());
        // An item that starts within a line is numbered with what is before it.
        let Some((indent, rest)) = lines[first].split_at_checked(column) else {
            continue;
        };
        let Some(mut marker) = Marker::of(rest, indent.to_owned()) else {
            continue;
        };
        if marker.number.is_none() {
            return; // another kind of list
        }
        marker.number = Some(numbers.first + place * numbers.step);
        set_marker(&mut lines[first..end], column, &marker);
    }
}

fn is_blank(line: &str) -> bool {
    line.trim().is_empty()
}

/// The longest part of `ids` that rises: the entries that need not move.
fn longest_rising(ids: &[usize]) -> HashSet<usize> {
    // For each length, where the part with the lowest end stops; and what
    // stands before each id in its part.
    let mut ends: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = Vec::with_capacity(ids.len());
    for (at, id) in ids.iter().enumerate() {
        let length = ends.partition_point(|&end| ids[end] < *id);
        before.push(length.checked_sub(1).map(|l| ends[l]));
        if length == ends.len() {
            ends.push(at);
        } else {
            ends[length] = at;
        }
    }
    let mut rising = HashSet::new();
    let mut next = ends.last().copied();
    while let Some(at) = next {
        rising.insert(ids[at]);
        next = before[at];
    }
    rising
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rows as short lines: `# Part 1`, `0 Alpha`, `1 Beta +2`.
    fn shown(text: &str) -> Vec<String> {
        rows(text)
            .into_iter()
            .map(|row| match row {
                Row::Heading { text, .. } => format!("# {text}"),
                Row::Entry { id, text, nested } if nested > 0 => format!("{id} {text} +{nested}"),
                Row::Entry { id, text, .. } => format!("{id} {text}"),
            })
            .collect()
    }

    fn check(text: &str, sections: &[&[usize]], expected: &str) {
        let sections: Vec<Vec<usize>> = sections.iter().map(|s| s.to_vec()).collect();
        assert_eq!(arranged(text, &sections).as_deref(), Some(expected));
        let crlf = |text: &str| text.replace('\n', "\r\n");
        assert_eq!(arranged(&crlf(text), &sections), Some(crlf(expected)));
    }

    const BOOK: &str = "---\nid: X\n---\n# Songs\n\nIntro with [a link](a.md).\n\n\
        - [A](a.md)\n- [B](b.md)\n\n## Part 1\n\n- [C](c.md)\n- a word on [C](c.md)\n\
        - [D](d.md) · [[E]]\n\n## Part 2\n\n#book\n";

    #[test]
    fn lists_the_entries_and_the_headings_between_them() {
        assert_eq!(
            shown(BOOK),
            ["0 A", "1 B", "# Part 1", "2 C", "3 D · E", "# Part 2"]
        );
        assert_eq!(entry_count(BOOK), 4);
        assert_eq!(
            shown("- [A *a*](a.md)\n  - [B](b.md)\n    - more\n- [ ] [](c.md)\n"),
            ["0 A a +2", "1 c.md"]
        );
        // Not entries: a quote, code, a web link, text.
        assert!(
            rows("> - [A](a.md)\n\n```\n- [A](a.md)\n```\n\n- [W](https://a.org)\n- text\n")
                .is_empty()
        );
    }

    #[test]
    fn the_same_order_changes_nothing() {
        assert_eq!(
            arranged(BOOK, &[vec![0, 1], vec![2, 3], vec![]]).as_deref(),
            Some(BOOK)
        );
    }

    #[test]
    fn asks_for_each_entry_once() {
        for sections in [
            vec![vec![0, 1, 2, 3]],
            vec![vec![0, 1], vec![2], vec![]],
            vec![vec![0, 1], vec![2, 2], vec![]],
            vec![vec![0, 1], vec![2, 4], vec![]],
        ] {
            assert_eq!(arranged(BOOK, &sections), None, "{sections:?}");
        }
    }

    #[test]
    fn moves_entries_within_a_list() {
        check(
            "# T\n\n- [A](a.md)\n- [B](b.md)\n  - [N](n.md)\n\n  more\n- [C](c.md)\n\nEnd\n",
            &[&[2, 1, 0]],
            "# T\n\n- [C](c.md)\n- [B](b.md)\n  - [N](n.md)\n\n  more\n- [A](a.md)\n\nEnd\n",
        );
        // Without an end to the last line.
        check(
            "- [A](a.md)\n- [B](b.md)",
            &[&[1, 0]],
            "- [B](b.md)\n- [A](a.md)",
        );
        // Empty lines between the items stay between them.
        check(
            "- [A](a.md)\n\n- [B](b.md)\n\n- [C](c.md)\n\nx\n",
            &[&[1, 0, 2]],
            "- [B](b.md)\n\n- [A](a.md)\n\n- [C](c.md)\n\nx\n",
        );
    }

    #[test]
    fn moves_entries_under_another_heading() {
        // To a list there is, and to one that is started, before the tags.
        check(
            BOOK,
            &[&[1], &[2, 0], &[3]],
            "---\nid: X\n---\n# Songs\n\nIntro with [a link](a.md).\n\n\
             - [B](b.md)\n\n## Part 1\n\n- [C](c.md)\n- [A](a.md)\n- a word on [C](c.md)\n\
             \n## Part 2\n\n- [D](d.md) · [[E]]\n\n#book\n",
        );
        // A list that is left empty goes, with one of the empty lines.
        check(
            "# T\n\n- [A](a.md)\n- [B](b.md)\n\n## One\n## Two\nText\n",
            &[&[], &[1], &[0]],
            "# T\n\n## One\n\n- [B](b.md)\n\n## Two\nText\n\n- [A](a.md)\n",
        );
    }

    #[test]
    fn text_between_two_lists_stays_between_them() {
        check(
            "- [A](a.md)\n- [B](b.md)\n\nThen:\n\n- [C](c.md)\n- [D](d.md)\n",
            &[&[1, 2, 3, 0]],
            "- [B](b.md)\n\nThen:\n\n- [C](c.md)\n- [D](d.md)\n- [A](a.md)\n",
        );
    }

    #[test]
    fn a_numbered_list_is_numbered_by_place() {
        check(
            "1. [A](a.md)\n2. text\n3. [B](b.md)\n   - [N](n.md)\n",
            &[&[1, 0]],
            "1. [B](b.md)\n   - [N](n.md)\n2. [A](a.md)\n3. text\n",
        );
        // One number throughout stays so, and a list keeps its first number.
        check(
            "1. [A](a.md)\n1. [B](b.md)\n1. [C](c.md)\n\n## P\n\n5) [D](d.md)\n6) [E](e.md)\n",
            &[&[2, 0, 1], &[4, 3]],
            "1. [C](c.md)\n1. [A](a.md)\n1. [B](b.md)\n\n## P\n\n5) [E](e.md)\n6) [D](d.md)\n",
        );
        // The first entry goes; what is left starts with its number.
        check(
            "1. [A](a.md)\n2. text\n\n## P\n\n- [B](b.md)\n",
            &[&[], &[0, 1]],
            "1. text\n\n## P\n\n- [A](a.md)\n- [B](b.md)\n",
        );
    }

    #[test]
    fn what_is_nested_stays_nested_when_the_marker_gets_wider() {
        let list = |order: &[&str]| -> String {
            let items = order.iter().enumerate().map(|(i, name)| {
                let number = format!("{}. ", i + 1);
                let below = " ".repeat(number.len());
                format!("{number}[{name}](x.md)\n{below}- under {name}\n")
            });
            items.collect::<Vec<_>>().concat()
        };
        let names = ["A", "B", "C", "D", "E", "F", "G", "H", "I", "J"];
        let mut moved = names.to_vec();
        moved.rotate_left(1);
        let order: Vec<usize> = (1..10).chain([0]).collect();
        check(&list(&names), &[&order], &list(&moved));
        // From bullets into a nested list, and out of it.
        check(
            "- Part\n  1. [A](a.md)\n     - a\n\n## P\n\n- [B](b.md)\n  - b\n",
            &[&[0, 1], &[]],
            "- Part\n  1. [A](a.md)\n     - a\n  2. [B](b.md)\n     - b\n\n## P\n\n",
        );
    }

    #[test]
    fn keeps_the_box_of_a_task() {
        check(
            "- [x] [A](a.md)\n- [ ] [B](b.md)\n",
            &[&[1, 0]],
            "- [ ] [B](b.md)\n- [x] [A](a.md)\n",
        );
    }

    #[test]
    fn changes_nothing_if_an_entry_would_not_be_one_in_its_place() {
        // A list started at the end would be code there.
        assert_eq!(
            arranged(
                "- [A](a.md)\n- [B](b.md)\n\n## P\n\n```\nopen\n",
                &[vec![0], vec![1]]
            ),
            None
        );
        // Without the entry, the rule below would make the text a heading.
        assert_eq!(
            arranged(
                "# T\n\nText\n- [A](a.md)\n---\n\n## P\n\n- [B](b.md)\n",
                &[vec![], vec![0, 1]]
            ),
            None
        );
    }

    #[test]
    fn every_order_of_a_mixed_note_keeps_all_its_lines() {
        let text = "# T\n\n- [A](a.md)\n  - [N](n.md)\n- x\n- [B](b.md)\n\n## P\n\nText\n\n\
                    1. [C](c.md)\n   [[More]]\n2. [D](d.md)\n\n## Q\n\n#book\n";
        let words = |text: &str| {
            let mut words: Vec<String> = text
                .split_whitespace()
                .filter(|w| !matches!(*w, "-" | "1." | "2." | "3." | "4." | "5."))
                .map(str::to_owned)
                .collect();
            words.sort();
            words
        };
        let mut tried = 0;
        for order in 0..24_usize {
            let mut left = vec![0, 1, 2, 3];
            let mut rest = order;
            let ids: Vec<usize> = (1..=4)
                .rev()
                .map(|n| {
                    let id = left.remove(rest % n);
                    rest /= n;
                    id
                })
                .collect();
            for first in 0..=4 {
                for second in first..=4 {
                    let sections = [
                        ids[..first].to_vec(),
                        ids[first..second].to_vec(),
                        ids[second..].to_vec(),
                    ];
                    let out = arranged(text, &sections);
                    let out = out.unwrap_or_else(|| panic!("{sections:?}"));
                    assert_eq!(words(&out), words(text), "{sections:?}\n{out}");
                    assert!(!out.contains("\n\n\n"), "{sections:?}\n{out}");
                    tried += 1;
                }
            }
        }
        assert_eq!(tried, 24 * 15);
    }
}
