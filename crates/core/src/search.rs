// SPDX-License-Identifier: Apache-2.0
//! Full-text search (F-09) on the index (ADR-0009).
//!
//! A [`Query`] is compiled to SQL with every user term as a parameter: words
//! and phrases become FTS5 matches (`"word"*` for a prefix, `"a b"` for a
//! phrase, always quoted, so FTS5 syntax in the query has no effect), tags
//! become lookups in `note_tags` (which holds the ancestors, so `#a` finds
//! `#a/b`), dates become ranges on `created_ms` or `modified_ms` (days begin
//! at local midnight, from the UTC offset the app passes), `chord:` becomes
//! a lookup in `note_chords`, `has:` and `is:` become flags, and `-`, `OR`
//! and parentheses become `NOT`, `OR` and parentheses in SQL. The trash is searched only by a query that mentions
//! `in:trash`.
//!
//! A note is also found by the text of the attachments it links to, as if it
//! were part of the note (ADR-0063 rule 5): a word or phrase matches a note
//! whose own text has it, or a page of one of its linked files' text
//! (`file_pages`) does.
//!
//! Results are ranked with `bm25` over the words and phrases that must match,
//! the title counting five times the body; notes with a hit only in their
//! attachments' text come after those with one in their own text, ranked by
//! `bm25` over their best page. Results carry a snippet of the text (which
//! starts with a heading title) with the hits marked; the title alone would
//! repeat what the list shows already. A note with a hit only in an
//! attachment's text gets a snippet of its best page instead (the earlier
//! page if two are as good), labelled with the text of its link and, in a
//! document of several pages, the page and how many of its pages have a hit.
//! A query with only tags or exclusions sorts by modification time.
//! [`Index::search_sorted`] orders by a smart folder's `sort` instead.

use std::collections::HashMap;

use rusqlite::params_from_iter;
use rusqlite::types::Value;
use serde::Serialize;

use crate::index::{Index, Result};
use crate::layout::NOTES_DIR;
use crate::query::{DateBound, DateField, Feature, Flag, Query};
use crate::smart_folders::FolderSort;
use crate::stamp::now_ms;

/// Most results returned.
pub const MAX_HITS: usize = 200;

/// Marks the start and end of a hit in a snippet; control characters, so
/// they cannot occur in the text and need no escaping.
const HIT_START: char = '\u{2}';
const HIT_END: char = '\u{3}';

/// Words in a snippet of an attachment's text: the list shows it on two
/// lines, under the attachment's name.
const FILE_SNIPPET_TOKENS: usize = 24;

/// A piece of a snippet. Serialized with camelCase names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnippetPart {
    /// The text.
    pub text: String,
    /// `true` for a word that matched.
    pub hit: bool,
}

/// A note found by [`Index::search`]. Serialized with camelCase names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    /// Path relative to `notes/`.
    pub path: String,
    /// Title per format.md §5.2.
    pub title: String,
    /// When the note last changed ([`crate::NoteEntry::modified_ms`]).
    pub modified_ms: i64,
    /// When the note was created ([`crate::NoteEntry::created_ms`]).
    pub created_ms: i64,
    /// Text around the hits; empty if the query has no words.
    pub snippet: Vec<SnippetPart>,
    /// Set if the snippet comes from the text of an attachment the note
    /// links to (ADR-0063): the text of that link, such as
    /// `Rechnung Huber.pdf`, or empty if the link has none.
    pub snippet_from: Option<String>,
    /// The page (from 1) of that attachment the snippet comes from, if its
    /// text has more than one page.
    pub snippet_page: Option<u32>,
    /// How many pages of that attachment have a hit (any of the words or
    /// phrases searched for), if more than one.
    pub snippet_pages_found: Option<u32>,
    /// In the trash: `path` is then below the vault root
    /// (`.notesapp/trash/…`) and the note must be restored to be opened.
    pub in_trash: bool,
    /// Front matter `pinned: true` (format.md §4): listed first.
    pub pinned: bool,
    /// The note's first words, shown if there is no snippet (ADR-0068).
    pub excerpt: String,
}

/// What dates mean: now, and local time minus UTC in minutes.
#[derive(Debug, Clone, Copy)]
struct Clock {
    now_ms: i64,
    offset_minutes: i64,
}

/// An FTS5 query for one word (as a prefix) or phrase, quoted.
fn fts_term(term: &Query) -> Option<String> {
    let (text, prefix) = match term {
        Query::Word(w) => (w, true),
        Query::Phrase(p) => (p, false),
        _ => return None,
    };
    let quoted = format!("\"{}\"", text.replace('"', "\"\""));
    Some(if prefix { format!("{quoted}*") } else { quoted })
}

/// Appends the SQL condition for `query` on the note `n` to `sql`, its
/// parameters to `params`.
fn compile(query: &Query, clock: Clock, sql: &mut String, params: &mut Vec<Value>) {
    match query {
        Query::Word(_) | Query::Phrase(_) => {
            sql.push_str(
                "(n.rowid IN (SELECT rowid FROM notes_fts WHERE notes_fts MATCH ?)
                  OR n.rowid IN (SELECT f.note FROM note_files f
                                 JOIN file_texts t ON t.path = f.path
                                 JOIN file_pages p ON p.file = t.rowid
                                 WHERE p.rowid IN (SELECT rowid FROM file_texts_fts
                                                   WHERE file_texts_fts MATCH ?)))",
            );
            let term = fts_term(query).map(Value::Text);
            params.extend(term.clone());
            params.extend(term);
        }
        Query::Tag(key) => {
            sql.push_str("n.rowid IN (SELECT note FROM note_tags WHERE key = ?)");
            params.push(Value::Text(key.clone()));
        }
        Query::Date(field, bound) => {
            let column = match field {
                DateField::Created => "n.created_ms",
                DateField::Modified => "n.modified_ms",
            };
            let period =
                |spec: crate::dates::DateSpec| spec.period(clock.now_ms, clock.offset_minutes);
            let (from, to) = match *bound {
                DateBound::Within(spec) => {
                    let (a, b) = period(spec);
                    (Some(a), Some(b))
                }
                // `7d` and the like name a moment (7 days ago): `>` and `<`
                // compare with it, whether inclusive or not.
                DateBound::After(spec, inclusive) => {
                    let (a, b) = period(spec);
                    let relative = matches!(spec, crate::dates::DateSpec::Ago(..));
                    (Some(if inclusive || relative { a } else { b }), None)
                }
                DateBound::Before(spec, inclusive) => {
                    let (a, b) = period(spec);
                    let relative = matches!(spec, crate::dates::DateSpec::Ago(..));
                    (None, Some(if inclusive && !relative { b } else { a }))
                }
                DateBound::Between(first, last) => {
                    (first.map(|s| period(s).0), last.map(|s| period(s).1))
                }
            };
            let mut parts = Vec::new();
            if let Some(from) = from {
                parts.push(format!("{column} >= ?"));
                params.push(Value::Integer(from));
            }
            if let Some(to) = to {
                parts.push(format!("{column} < ?"));
                params.push(Value::Integer(to));
            }
            sql.push('(');
            sql.push_str(&parts.join(" AND "));
            sql.push(')');
        }
        Query::Has(feature) => sql.push_str(match feature {
            Feature::Image => "n.has_image = 1",
            Feature::Task => "n.has_task = 1",
            Feature::Link => "n.has_link = 1",
            Feature::Chord => "EXISTS (SELECT 1 FROM note_chords c WHERE c.note = n.rowid)",
        }),
        Query::Chord(name) => {
            sql.push_str("n.rowid IN (SELECT note FROM note_chords WHERE chord = ?)");
            params.push(Value::Text(name.clone()));
        }
        Query::Is(Flag::Pinned) => sql.push_str("n.pinned = 1"),
        Query::Is(Flag::Untagged) => {
            sql.push_str("NOT EXISTS (SELECT 1 FROM note_tags t WHERE t.note = n.rowid)");
        }
        Query::InTrash => sql.push_str("n.state = 'trash'"),
        Query::Not(inner) => {
            sql.push_str("NOT (");
            compile(inner, clock, sql, params);
            sql.push(')');
        }
        Query::And(parts) | Query::Or(parts) => {
            let join = if matches!(query, Query::And(_)) {
                " AND "
            } else {
                " OR "
            };
            sql.push('(');
            for (i, part) in parts.iter().enumerate() {
                if i > 0 {
                    sql.push_str(join);
                }
                compile(part, clock, sql, params);
            }
            sql.push(')');
        }
    }
}

/// Splits a snippet at the hit markers.
fn snippet_parts(snippet: &str) -> Vec<SnippetPart> {
    let mut parts = Vec::new();
    let mut hit = false;
    let mut text = String::new();
    for c in snippet.chars() {
        if c == HIT_START || c == HIT_END {
            if !text.is_empty() {
                parts.push(SnippetPart {
                    text: std::mem::take(&mut text),
                    hit,
                });
            }
            hit = c == HIT_START;
        } else {
            text.push(if c == '\n' || c == '\u{c}' { ' ' } else { c });
        }
    }
    if !text.is_empty() {
        parts.push(SnippetPart { text, hit });
    }
    parts
}

impl Index {
    /// The notes matching `query` (see [`Query::parse`]), pinned ones first,
    /// then best first, at most [`MAX_HITS`]; none for an empty query.
    ///
    /// # Errors
    /// SQLite errors.
    pub fn search(&self, query: &str, offset_minutes: i32) -> Result<Vec<SearchHit>> {
        let now = i64::try_from(now_ms()).unwrap_or(i64::MAX);
        self.search_at(query, now, offset_minutes)
    }

    /// [`Index::search`] at the moment `now_ms`.
    ///
    /// # Errors
    /// SQLite errors.
    pub fn search_at(
        &self,
        query: &str,
        now_ms: i64,
        offset_minutes: i32,
    ) -> Result<Vec<SearchHit>> {
        self.run(query, None, now_ms, offset_minutes)
    }

    /// The notes matching `query`, pinned ones first, then in the order
    /// `sort` (a smart folder, format.md §9, or a search sorted by the user),
    /// all of them; snippets only for the first [`MAX_HITS`].
    ///
    /// # Errors
    /// SQLite errors.
    pub fn search_sorted(
        &self,
        query: &str,
        sort: FolderSort,
        offset_minutes: i32,
    ) -> Result<Vec<SearchHit>> {
        let now = i64::try_from(now_ms()).unwrap_or(i64::MAX);
        self.run(query, Some(sort), now, offset_minutes)
    }

    /// How many notes match `query`, with no limit (the count of a smart
    /// folder); 0 for an empty query.
    ///
    /// # Errors
    /// SQLite errors.
    pub fn count(&self, query: &str, offset_minutes: i32) -> Result<usize> {
        let now = i64::try_from(now_ms()).unwrap_or(i64::MAX);
        self.count_at(query, now, offset_minutes)
    }

    /// [`Index::count`] at the moment `now_ms`.
    ///
    /// # Errors
    /// SQLite errors.
    pub fn count_at(&self, query: &str, now_ms: i64, offset_minutes: i32) -> Result<usize> {
        let Some(query) = Query::parse(query) else {
            return Ok(0);
        };
        let (condition, params) = Self::condition(&query, now_ms, offset_minutes);
        let count: i64 = self.db().query_row(
            &format!("SELECT count(*) FROM notes n WHERE {condition}"),
            params_from_iter(&params),
            |row| row.get(0),
        )?;
        Ok(usize::try_from(count).unwrap_or(0))
    }

    /// The SQL condition on the note `n` for `query`, the trash left out
    /// unless the query mentions it, and its parameters.
    fn condition(query: &Query, now_ms: i64, offset_minutes: i32) -> (String, Vec<Value>) {
        let clock = Clock {
            now_ms,
            offset_minutes: i64::from(offset_minutes),
        };
        // Without `in:trash` the trash is not searched.
        let mut condition = if query.mentions_trash() {
            String::new()
        } else {
            "n.state = 'active' AND ".to_owned()
        };
        let mut params = Vec::new();
        compile(query, clock, &mut condition, &mut params);
        (condition, params)
    }

    fn run(
        &self,
        query: &str,
        sort: Option<FolderSort>,
        now_ms: i64,
        offset_minutes: i32,
    ) -> Result<Vec<SearchHit>> {
        let Some(query) = Query::parse(query) else {
            return Ok(Vec::new());
        };
        let (condition, mut params) = Self::condition(&query, now_ms, offset_minutes);
        // By relevance, a search shows the best [`MAX_HITS`]. In another order
        // it shows all: cut off by rank, notes would be missing from a list
        // by date. A smart folder shows all its notes, as its count says.
        let limit = if sort.is_some() {
            String::new()
        } else {
            format!(" LIMIT {MAX_HITS}")
        };

        let rank_terms: Vec<String> = query
            .positive_terms()
            .into_iter()
            .filter_map(fts_term)
            .collect();
        let rank_query = (!rank_terms.is_empty()).then(|| rank_terms.join(" OR "));
        let order = match sort {
            None => None,
            Some(FolderSort::ModifiedDesc) => Some("n.modified_ms DESC"),
            Some(FolderSort::ModifiedAsc) => Some("n.modified_ms ASC"),
            Some(FolderSort::CreatedDesc) => Some("n.created_ms DESC"),
            Some(FolderSort::CreatedAsc) => Some("n.created_ms ASC"),
            Some(FolderSort::TitleAsc) => Some("n.title_key, n.title"),
        };
        // The ranking is computed once (MATERIALIZED), not per note; snippets
        // only for the hits returned, in a second query that goes through the
        // matches once: `+rowid` keeps the rowid list away from FTS5, which
        // would otherwise run the MATCH again for every rowid in it. `d` ranks
        // a note by the best page of its attachments' texts.
        let sql = if let Some(rank_query) = &rank_query {
            params.insert(0, Value::Text(rank_query.clone()));
            params.insert(1, Value::Text(rank_query.clone()));
            format!(
                "WITH r AS MATERIALIZED (
                     SELECT rowid, bm25(notes_fts, 5.0, 1.0) AS rank
                     FROM notes_fts WHERE notes_fts MATCH ?),
                 x AS MATERIALIZED (
                     SELECT rowid, bm25(file_texts_fts) AS rank
                     FROM file_texts_fts WHERE file_texts_fts MATCH ?),
                 d AS MATERIALIZED (
                     SELECT f.note AS note, min(x.rank) AS rank
                     FROM x
                     JOIN file_pages p ON p.rowid = x.rowid
                     JOIN file_texts t ON t.rowid = p.file
                     JOIN note_files f ON f.path = t.path
                     GROUP BY f.note)
                 SELECT n.rowid, n.path, n.title, n.modified_ms, n.state, n.pinned, r.rank IS NULL,
                        n.excerpt, n.created_ms
                 FROM notes n
                 LEFT JOIN r ON r.rowid = n.rowid
                 LEFT JOIN d ON d.note = n.rowid
                 WHERE {condition}
                 ORDER BY n.pinned DESC, {}, n.path{limit}",
                order.unwrap_or(
                    "r.rank IS NULL, r.rank, d.rank IS NULL, d.rank, n.modified_ms DESC"
                )
            )
        } else {
            format!(
                "SELECT n.rowid, n.path, n.title, n.modified_ms, n.state, n.pinned, 0, n.excerpt,
                        n.created_ms
                 FROM notes n
                 WHERE {condition}
                 ORDER BY n.pinned DESC, {}, n.path{limit}",
                order.unwrap_or("n.modified_ms DESC")
            )
        };
        let mut statement = self.db().prepare(&sql)?;
        let prefix = format!("{NOTES_DIR}/");
        let rows = statement.query_map(params_from_iter(&params), |row| {
            let path: String = row.get(1)?;
            let in_trash = row.get::<_, String>(4)? == "trash";
            Ok(Found {
                rowid: row.get(0)?,
                only_in_files: row.get(6)?,
                hit: SearchHit {
                    path: path.strip_prefix(&prefix).unwrap_or(&path).to_owned(),
                    title: row.get(2)?,
                    modified_ms: row.get(3)?,
                    created_ms: row.get(8)?,
                    snippet: Vec::new(),
                    snippet_from: None,
                    snippet_page: None,
                    snippet_pages_found: None,
                    in_trash,
                    pinned: row.get(5)?,
                    excerpt: row.get(7)?,
                },
            })
        })?;
        let mut hits: Vec<Found> = rows.collect::<rusqlite::Result<_>>()?;
        if let Some(rank_query) = rank_query
            && !hits.is_empty()
        {
            let first = hits.len().min(MAX_HITS);
            self.own_snippets(&rank_query, &mut hits[..first])?;
            self.file_snippets(&rank_query, &mut hits[..first])?;
        }
        Ok(hits.into_iter().map(|found| found.hit).collect())
    }

    /// Snippets of the notes' own text for the hits found there.
    fn own_snippets(&self, rank_query: &str, hits: &mut [Found]) -> Result<()> {
        let own: Vec<&mut Found> = hits.iter_mut().filter(|f| !f.only_in_files).collect();
        if own.is_empty() {
            return Ok(());
        }
        let marks = vec!["?"; own.len()].join(", ");
        let mut snippets = self.db().prepare(&format!(
            "SELECT rowid, snippet(notes_fts, 1, char(2), char(3), '…', 16) FROM notes_fts
             WHERE notes_fts MATCH ? AND +rowid IN ({marks})"
        ))?;
        let args = std::iter::once(Value::Text(rank_query.to_owned()))
            .chain(own.iter().map(|found| Value::Integer(found.rowid)));
        let snippets: HashMap<i64, String> = snippets
            .query_map(params_from_iter(args), |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for found in own {
            if let Some(snippet) = snippets.get(&found.rowid) {
                found.hit.snippet = snippet_parts(snippet);
            }
        }
        Ok(())
    }

    /// Snippets of an attachment's text for the hits found only there: from
    /// the page that matches best (the earlier one, then the attachment
    /// first in path order, if two are as good), labelled with its link, its
    /// page and the number of the attachment's pages with a hit.
    fn file_snippets(&self, rank_query: &str, hits: &mut [Found]) -> Result<()> {
        let in_files: Vec<&mut Found> = hits.iter_mut().filter(|f| f.only_in_files).collect();
        if in_files.is_empty() {
            return Ok(());
        }
        // FTS5's functions only work in a query of their own table, so the
        // snippets are made first and joined with the notes after.
        let marks = vec!["?"; in_files.len()].join(", ");
        let mut snippets = self.db().prepare(&format!(
            "WITH s AS MATERIALIZED (
                 SELECT rowid,
                        snippet(file_texts_fts, 0, char(2), char(3), '…', {FILE_SNIPPET_TOKENS})
                            AS snippet,
                        bm25(file_texts_fts) AS rank
                 FROM file_texts_fts
                 WHERE file_texts_fts MATCH ?
                   AND +rowid IN (SELECT p.rowid FROM file_pages p
                                  JOIN file_texts t ON t.rowid = p.file
                                  JOIN note_files f ON f.path = t.path
                                  WHERE f.note IN ({marks})))
             SELECT f.note, t.rowid, f.label, s.snippet, p.page, t.pages FROM s
             JOIN file_pages p ON p.rowid = s.rowid
             JOIN file_texts t ON t.rowid = p.file
             JOIN note_files f ON f.path = t.path
             WHERE f.note IN ({marks})
             ORDER BY f.note, s.rank, p.page, t.path"
        ))?;
        let rowids = in_files.iter().map(|found| Value::Integer(found.rowid));
        let args = std::iter::once(Value::Text(rank_query.to_owned()))
            .chain(rowids.clone())
            .chain(rowids);
        let rows = snippets.query_map(params_from_iter(args), |row| {
            let page: i64 = row.get(4)?;
            let pages: i64 = row.get(5)?;
            Ok((
                row.get::<_, i64>(0)?,
                FileSnippet {
                    file: row.get(1)?,
                    label: row.get(2)?,
                    text: row.get(3)?,
                    page: (pages > 1).then(|| u32::try_from(page).unwrap_or(0)),
                },
            ))
        })?;
        // A note's best page comes first; every row is a page with a hit.
        let mut best: HashMap<i64, FileSnippet> = HashMap::new();
        let mut pages_found: HashMap<(i64, i64), u32> = HashMap::new();
        for row in rows {
            let (note, snippet) = row?;
            *pages_found.entry((note, snippet.file)).or_default() += 1;
            best.entry(note).or_insert(snippet);
        }
        for found in in_files {
            if let Some(snippet) = best.remove(&found.rowid) {
                let pages = pages_found
                    .get(&(found.rowid, snippet.file))
                    .copied()
                    .unwrap_or(1);
                found.hit.snippet = snippet_parts(&snippet.text);
                found.hit.snippet_from = Some(snippet.label);
                found.hit.snippet_page = snippet.page;
                found.hit.snippet_pages_found = (pages > 1).then_some(pages);
            }
        }
        Ok(())
    }
}

/// A snippet of a page of a note's attachments' text.
struct FileSnippet {
    /// The attachment's row in `file_texts`.
    file: i64,
    label: String,
    text: String,
    page: Option<u32>,
}

/// A note found, before its snippet is added.
struct Found {
    rowid: i64,
    /// Its own text has none of the words; only its attachments' text has.
    only_in_files: bool,
    hit: SearchHit,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{FileStamp, NoteState, analyze};

    fn index(notes: &[(&str, &str, u64)]) -> Index {
        let mut index = Index::in_memory().unwrap();
        for (path, text, mtime_ms) in notes {
            let state = if path.starts_with(".notesapp") {
                NoteState::Trash
            } else {
                NoteState::Active
            };
            let stamp = FileStamp {
                mtime_ms: *mtime_ms,
                size: 1,
                hash: (*path).to_owned(),
            };
            index
                .put(path, state, &stamp, &analyze(path, text))
                .unwrap();
        }
        index
    }

    fn sample() -> Index {
        index(&[
            (
                "notes/tuner.md",
                "# Antennentuner\nGehäuse bohren, Lötzinn kaufen. #radio/qrp",
                3,
            ),
            (
                "notes/test.md",
                "# Antennentest 40 m\nDipol auf dem Dach. #radio",
                2,
            ),
            (
                "notes/chor.md",
                "# Chorprobe\nDienstag, Antenne der Kirche? #chor",
                1,
            ),
            ("notes/einkauf.md", "# Einkauf\nMilch, Brot, Lötzinn", 4),
            (".notesapp/trash/X.md", "# Antenne im Müll #radio", 5),
        ])
    }

    fn paths(index: &Index, query: &str) -> Vec<String> {
        index
            .search(query, 0)
            .unwrap()
            .into_iter()
            .map(|h| h.path)
            .collect()
    }

    const INVOICE: &str =
        "attachments/d7/d7722ea22d04ddfd70c3324d4f086d6fe33b76d42510335ce76df47bf8a18ee4.pdf";
    const LETTER: &str =
        "attachments/32/32b4dde00e8649b73af265695f87a616f3710300c299255880c0d33fd0af70af.pdf";

    /// Notes with documents (ADR-0063): the invoice's text is known, the
    /// letter's is not.
    fn documents() -> Index {
        let mut index = index(&[
            (
                "notes/rechnung.md",
                &format!("# Rechnung Huber\n![Rechnung Huber.pdf](../{INVOICE})"),
                1,
            ),
            (
                "notes/steuer/belege.md",
                &format!(
                    "# Belege 2026\n[die Rechnung](../../{INVOICE}) und ![](../../{LETTER}) \
                     und ![lose](lose.pdf)"
                ),
                2,
            ),
            ("notes/mast.md", "# Mast\nDer Antennenmast steht.", 3),
            (
                ".notesapp/trash/X.md",
                &format!("# Alt\n![Kopie](../../{INVOICE})"),
                4,
            ),
        ]);
        let stamp = crate::index::TextStamp {
            mtime_ms: 1,
            size: 1,
        };
        index
            .put_file_text(
                INVOICE,
                stamp,
                "Rechnung Nr. 4711\nFunkgeräte Huber, Antennenmast 12 m\u{c}Zahlbar innerhalb von 14 Tagen.",
            )
            .unwrap();
        index
    }

    #[test]
    fn notes_are_found_by_their_documents_text() {
        let index = documents();
        // Equally good hits in one document: the newest note first.
        assert_eq!(paths(&index, "4711"), ["steuer/belege.md", "rechnung.md"]);
        assert_eq!(
            paths(&index, "zahlbar belege"),
            ["steuer/belege.md"],
            "one word in the note, one in its document"
        );
        assert_eq!(paths(&index, "\"innerhalb von\""), paths(&index, "4711"));
        assert!(paths(&index, "4711 -rechnung").is_empty());
        assert_eq!(paths(&index, "4711 in:trash"), [".notesapp/trash/X.md"]);
    }

    #[test]
    fn a_hit_in_the_note_ranks_above_one_in_its_documents() {
        let index = documents();
        // "Antennenmast" is in the note mast.md and in the invoice.
        assert_eq!(
            paths(&index, "antennenmast"),
            ["mast.md", "steuer/belege.md", "rechnung.md"]
        );
        let hits = index.search("antennenmast", 0).unwrap();
        assert_eq!(hits[0].snippet_from, None);
        assert_eq!(hits[1].snippet_from.as_deref(), Some("die Rechnung"));
        assert_eq!(hits[2].snippet_from.as_deref(), Some("Rechnung Huber.pdf"));
        let text: String = hits[2].snippet.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(
            text,
            "Rechnung Nr. 4711 Funkgeräte Huber, Antennenmast 12 m"
        );
        // The invoice has two pages: the snippet names its page.
        assert_eq!(hits[2].snippet_page, Some(1));
        let on_two = index.search("innerhalb", 0).unwrap();
        assert_eq!(on_two[0].snippet_page, Some(2));
        let text: String = on_two[0].snippet.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(text, "Zahlbar innerhalb von 14 Tagen.");
        assert!(
            hits[2]
                .snippet
                .iter()
                .any(|p| p.hit && p.text == "Antennenmast")
        );
        // A word of the note's own title: its own snippet, not the document's.
        let hits = index.search("rechnung", 0).unwrap();
        assert!(hits.iter().all(|h| h.snippet_from.is_none()));
    }

    #[test]
    fn a_document_of_one_page_names_no_page() {
        let mut index = documents();
        let stamp = crate::index::TextStamp {
            mtime_ms: 1,
            size: 1,
        };
        index
            .put_file_text(LETTER, stamp, "Sehr geehrter Herr Huber,\nanbei der Plan.")
            .unwrap();
        let hits = index.search("geehrter", 0).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(
            hits[0].snippet_from.as_deref(),
            Some(""),
            "a link without text"
        );
        assert_eq!(hits[0].snippet_page, None);
        // A page with no text is not searched, but counts.
        index
            .put_file_text(LETTER, stamp, "\u{c} \u{c}Seite drei")
            .unwrap();
        assert_eq!(index.search("seite", 0).unwrap()[0].snippet_page, Some(3));
    }

    #[test]
    fn the_earlier_of_two_equal_pages_wins_and_the_pages_found_are_counted() {
        let mut index = documents();
        let stamp = crate::index::TextStamp {
            mtime_ms: 1,
            size: 1,
        };
        // Pages 2 and 4 are as good; page 3 has the word less often.
        index
            .put_file_text(
                LETTER,
                stamp,
                "Vorwort\u{c}Mast und Mast\u{c}Ein Mast, viel anderes Gerede hier\u{c}Mast und Mast",
            )
            .unwrap();
        let hits = index.search("mast", 0).unwrap();
        let belege = hits.iter().find(|h| h.path == "steuer/belege.md").unwrap();
        assert_eq!(belege.snippet_page, Some(2));
        assert_eq!(belege.snippet_pages_found, Some(3));
        // One page with a hit: no count.
        let hits = index.search("vorwort", 0).unwrap();
        assert_eq!(hits[0].snippet_page, Some(1));
        assert_eq!(hits[0].snippet_pages_found, None);
    }

    #[test]
    fn documents_text_is_kept_once_and_can_go() {
        let mut index = documents();
        assert_eq!(
            index.linked_files().unwrap(),
            [LETTER, INVOICE, "notes/steuer/lose.pdf"]
        );
        // The notes that link to a file, without the one in the trash.
        let linking = index.notes_linking(INVOICE).unwrap();
        assert_eq!(
            linking,
            [
                ("notes/rechnung.md".to_owned(), "Rechnung Huber".to_owned()),
                (
                    "notes/steuer/belege.md".to_owned(),
                    "Belege 2026".to_owned()
                ),
            ]
        );
        assert!(
            index
                .notes_linking("attachments/00/none.pdf")
                .unwrap()
                .is_empty()
        );
        // Only attachments get a text file.
        assert_eq!(index.files_to_read("pdf").unwrap(), [LETTER]);
        index.mark_read(LETTER).unwrap();
        assert!(index.files_to_read("pdf").unwrap().is_empty());
        assert!(index.remove_file_text(INVOICE).unwrap());
        assert!(paths(&index, "4711").is_empty());
        assert_eq!(index.files_to_read("pdf").unwrap(), [INVOICE]);
    }

    #[test]
    fn words_match_as_prefixes_without_case_or_diacritics() {
        let index = sample();
        let mut found = paths(&index, "ANTENNE");
        found.sort();
        assert_eq!(found, ["chor.md", "test.md", "tuner.md"]);
        assert_eq!(paths(&index, "gehause"), ["tuner.md"]);
        let mut lot = paths(&index, "lotzinn");
        lot.sort();
        assert_eq!(lot, ["einkauf.md", "tuner.md"]);
        assert!(
            paths(&index, "müll").is_empty(),
            "the trash is not searched"
        );
    }

    #[test]
    fn titles_rank_first() {
        let index = sample();
        let found = paths(&index, "antenne");
        assert_eq!(
            found.last().map(String::as_str),
            Some("chor.md"),
            "{found:?}"
        );
    }

    #[test]
    fn phrases_tags_exclusions_and_or() {
        let index = sample();
        assert_eq!(paths(&index, "\"dipol auf dem dach\""), ["test.md"]);
        assert!(paths(&index, "\"dach dipol\"").is_empty());
        let mut radio = paths(&index, "#radio");
        radio.sort();
        assert_eq!(
            radio,
            ["test.md", "tuner.md"],
            "#radio also finds #radio/qrp"
        );
        assert_eq!(paths(&index, "#radio/qrp"), ["tuner.md"]);
        assert_eq!(paths(&index, "antenne -#radio"), ["chor.md"]);
        assert_eq!(
            paths(&index, "lötzinn -(#radio OR brot)"),
            Vec::<String>::new()
        );
        let mut either = paths(&index, "dipol OR chorprobe");
        either.sort();
        assert_eq!(either, ["chor.md", "test.md"]);
        // Only tags or exclusions: newest first.
        assert_eq!(paths(&index, "-#radio"), ["einkauf.md", "chor.md"]);
    }

    #[test]
    fn fts_syntax_in_the_query_is_just_text() {
        let index = sample();
        for query in [
            "NEAR(a b)",
            "\"",
            "title:antenne",
            "a*b",
            "^x",
            "(",
            "-",
            "\"\"\"",
            "'; DROP TABLE notes; --",
        ] {
            assert!(index.search(query, 0).is_ok(), "{query}");
        }
        assert_eq!(index.len().unwrap(), 5);
    }

    #[test]
    fn snippets_mark_the_hits() {
        let index = sample();
        let hit = &index.search("dipol", 0).unwrap()[0];
        let marked: Vec<_> = hit
            .snippet
            .iter()
            .filter(|p| p.hit)
            .map(|p| p.text.as_str())
            .collect();
        assert_eq!(marked, ["Dipol"]);
        let all: String = hit.snippet.iter().map(|p| p.text.as_str()).collect();
        assert!(all.contains("Dipol auf dem Dach"), "{all}");
        assert!(index.search("#chor", 0).unwrap()[0].snippet.is_empty());
        // A word of the title: the snippet shows it in the text, not the
        // title alone again.
        let hit = &index.search("antennentest", 0).unwrap()[0];
        let all: String = hit.snippet.iter().map(|p| p.text.as_str()).collect();
        assert!(all.starts_with("Antennentest 40 m Dipol"), "{all}");
        assert!(hit.snippet[0].hit);
        assert!(index.search("", 0).unwrap().is_empty());
    }

    #[test]
    fn song_sheets_by_lyrics_and_chords() {
        let index = index(&[
            (
                "notes/lied.md",
                "# Lied\n```chordpro\n{artist: Burns}\n[Am]Should [F]auld ac[C/E]quaintance\n```\n",
                1,
            ),
            (
                "notes/text.md",
                "# Text\n[Am] is no chord outside a song",
                2,
            ),
        ]);
        assert_eq!(paths(&index, "has:chord"), ["lied.md"]);
        assert_eq!(paths(&index, "chord:am"), ["lied.md"]);
        assert_eq!(paths(&index, "chord:C/E"), ["lied.md"]);
        assert!(paths(&index, "chord:A").is_empty(), "whole chords only");
        assert_eq!(paths(&index, "-has:chord"), ["text.md"]);
        assert_eq!(paths(&index, "acquaintance burns"), ["lied.md"]);
    }

    #[test]
    fn smart_folder_order() {
        let index = index(&[
            (
                "notes/b.md",
                "---\ncreated: 2026-01-02T00:00:00Z\n---\n# Äpfel #obst",
                3,
            ),
            (
                "notes/a.md",
                "---\ncreated: 2026-01-03T00:00:00Z\n---\n# birnen #obst",
                1,
            ),
            (
                "notes/c.md",
                "---\ncreated: 2026-01-01T00:00:00Z\n---\n# Apfel #obst",
                2,
            ),
        ]);
        let order = |sort| -> Vec<String> {
            index
                .search_sorted("#obst", sort, 0)
                .unwrap()
                .into_iter()
                .map(|h| h.title)
                .collect()
        };
        assert_eq!(
            order(FolderSort::ModifiedDesc),
            ["Äpfel #obst", "Apfel #obst", "birnen #obst"]
        );
        assert_eq!(
            order(FolderSort::ModifiedAsc),
            ["birnen #obst", "Apfel #obst", "Äpfel #obst"]
        );
        assert_eq!(
            order(FolderSort::CreatedDesc),
            ["birnen #obst", "Äpfel #obst", "Apfel #obst"]
        );
        assert_eq!(
            order(FolderSort::CreatedAsc),
            ["Apfel #obst", "Äpfel #obst", "birnen #obst"]
        );
        assert_eq!(
            order(FolderSort::TitleAsc),
            ["Apfel #obst", "Äpfel #obst", "birnen #obst"]
        );
    }

    /// Imported notes: the files are of the same day, the notes are not. The
    /// date shown is the one sorted by, in every list.
    #[test]
    fn lists_go_by_the_notes_own_change_date() {
        let note = |year: u32| format!("---\nmodified: {year}-09-24T17:27:48Z\n---\nText #pdf");
        let (new, old) = (note(2015), note(2009));
        let index = index(&[
            ("notes/old.md", &old, 5_000_000_000_000),
            ("notes/new.md", &new, 4_000_000_000_000),
        ]);
        let dates = ["2015-09-24T17:27:48Z", "2009-09-24T17:27:48Z"]
            .map(|d| crate::dates::parse_rfc3339(d).unwrap());
        let shown = |hits: Vec<SearchHit>| hits.iter().map(|h| h.modified_ms).collect::<Vec<_>>();
        assert_eq!(shown(index.search("#pdf", 0).unwrap()), dates);
        let sorted = index.search_sorted("#pdf", FolderSort::ModifiedDesc, 0);
        assert_eq!(shown(sorted.unwrap()), dates);
        let in_tag = index
            .notes_in(&["pdf".to_owned()], crate::SortOrder::Modified)
            .unwrap();
        assert_eq!(
            in_tag.iter().map(|n| n.modified_ms).collect::<Vec<_>>(),
            dates
        );
    }

    #[test]
    fn a_smart_folder_lists_and_counts_all_its_notes() {
        let mut notes: Vec<(String, String, u64)> = (0..MAX_HITS + 5)
            .map(|n| {
                let path = format!("notes/pdf-{n}.md");
                (path, format!("# Paper {n}\nKurzwelle #pdf"), 1)
            })
            .collect();
        notes.push((
            ".notesapp/trash/old.md".to_owned(),
            "# Old\nKurzwelle #pdf".to_owned(),
            1,
        ));
        notes.push(("notes/other.md".to_owned(), "# Other #radio".to_owned(), 1));
        let refs: Vec<(&str, &str, u64)> = notes
            .iter()
            .map(|(p, t, m)| (p.as_str(), t.as_str(), *m))
            .collect();
        let index = index(&refs);

        let all = MAX_HITS + 5;
        for query in ["#pdf", "kurzwelle"] {
            let listed = index.search_sorted(query, FolderSort::TitleAsc, 0).unwrap();
            assert_eq!(listed.len(), all, "{query}");
            assert_eq!(index.count(query, 0).unwrap(), all, "{query}");
        }
        // Snippets only for the first ones; the search field stays limited.
        let listed = index
            .search_sorted("kurzwelle", FolderSort::TitleAsc, 0)
            .unwrap();
        assert!(!listed[0].snippet.is_empty());
        assert!(listed[all - 1].snippet.is_empty());
        assert_eq!(index.search("#pdf", 0).unwrap().len(), MAX_HITS);

        assert_eq!(index.count("#pdf in:trash", 0).unwrap(), 1);
        assert_eq!(index.count("#radio", 0).unwrap(), 1);
        assert_eq!(index.count("", 0).unwrap(), 0);
        assert_eq!(index.count("#nothing", 0).unwrap(), 0);
    }

    #[test]
    fn hits_and_tag_folders_carry_the_first_words() {
        let index = index(&[("notes/a.md", "# Apfel\nEin *Apfel*.\n\n#obst", 1)]);
        let hit = &index
            .search_sorted("#obst", FolderSort::TitleAsc, 0)
            .unwrap()[0];
        assert_eq!((hit.excerpt.as_str(), hit.snippet.len()), ("Ein Apfel.", 0));
        assert_eq!(index.search("ein", 0).unwrap()[0].excerpt, "Ein Apfel.");
        let entries = index
            .notes_in(&["obst".to_owned()], crate::SortOrder::Title)
            .unwrap();
        assert_eq!(entries[0].excerpt, "Ein Apfel.");
    }

    #[test]
    fn pinned_notes_come_first() {
        let index = index(&[
            ("notes/a.md", "# Apfel\nobst obst obst", 3),
            ("notes/b.md", "---\npinned: true\n---\n# Birne\nobst", 1),
            ("notes/c.md", "# Clementine\nobst", 2),
        ]);
        let titles = |hits: Vec<SearchHit>| -> Vec<(String, bool)> {
            hits.into_iter().map(|h| (h.title, h.pinned)).collect()
        };
        let expected = |rest: [&str; 2]| {
            let mut out = vec![("Birne".to_owned(), true)];
            out.extend(rest.map(|t| (t.to_owned(), false)));
            out
        };
        // Best match first among the others, by rank and by modification.
        assert_eq!(
            titles(index.search_at("obst", 10, 0).unwrap()),
            expected(["Apfel", "Clementine"])
        );
        assert_eq!(
            titles(index.search_at("-xyz", 10, 0).unwrap()),
            expected(["Apfel", "Clementine"])
        );
        assert_eq!(
            titles(
                index
                    .search_sorted("obst", FolderSort::TitleAsc, 0)
                    .unwrap()
            ),
            expected(["Apfel", "Clementine"])
        );
        assert_eq!(
            titles(
                index
                    .search_sorted("obst", FolderSort::ModifiedAsc, 0)
                    .unwrap()
            ),
            expected(["Clementine", "Apfel"])
        );
    }

    fn found(index: &Index, query: &str, now: i64, offset: i32) -> Vec<String> {
        let mut paths: Vec<String> = index
            .search_at(query, now, offset)
            .unwrap()
            .into_iter()
            .map(|h| h.path)
            .collect();
        paths.sort();
        paths
    }

    #[test]
    fn dates_flags_and_the_trash() {
        let ms = |s: &str| crate::dates::parse_rfc3339(s).unwrap();
        let fm = |created: &str, modified: &str, extra: &str| {
            format!("---\ncreated: {created}\nmodified: {modified}\n{extra}---\n")
        };
        let late = fm(
            "2025-12-31T23:30:00+01:00",
            "2026-10-22T09:00:00+02:00",
            "pinned: true\n",
        );
        let early = fm("2026-01-01T00:30:00+01:00", "2026-10-01T12:00:00+02:00", "");
        let notes = [
            (
                "notes/silvester.md",
                format!("{late}# Silvester\n- [ ] Sekt kaufen [[Einkauf]]"),
            ),
            (
                "notes/neujahr.md",
                format!("{early}# Neujahr\n![Feuerwerk](f.png) #fest"),
            ),
            // No front matter: the file time counts (2026-10-23 08:00 UTC).
            (
                "notes/plain.md",
                "# Ohne Kopf\n[Web](https://example.org)".to_owned(),
            ),
            (".notesapp/trash/X.md", format!("{early}# Weg #fest")),
        ];
        let mut index = Index::in_memory().unwrap();
        for (path, text) in &notes {
            let state = if path.starts_with(".notesapp") {
                NoteState::Trash
            } else {
                NoteState::Active
            };
            let stamp = FileStamp {
                mtime_ms: u64::try_from(ms("2026-10-23T08:00:00Z")).unwrap(),
                size: 1,
                hash: (*path).to_owned(),
            };
            index
                .put(path, state, &stamp, &analyze(path, text))
                .unwrap();
        }
        let now = ms("2026-10-23T10:00:00Z");

        // Days and years begin at local midnight.
        assert_eq!(found(&index, "created:2025", now, 60), ["silvester.md"]);
        assert_eq!(found(&index, "created:2026-01-01", now, 60), ["neujahr.md"]);
        assert_eq!(
            found(&index, "created:2025-12-31", now, 0),
            ["neujahr.md", "silvester.md"],
            "in UTC both are on Dec 31"
        );
        assert_eq!(
            found(&index, "created:>=2026", now, 60),
            ["neujahr.md", "plain.md"]
        );
        assert_eq!(found(&index, "created:<2026", now, 60), ["silvester.md"]);
        assert_eq!(
            found(&index, "modified:2026-10-01..2026-10-21", now, 120),
            ["neujahr.md"]
        );
        assert_eq!(
            found(&index, "modified:..2026-09", now, 120),
            Vec::<String>::new()
        );
        assert_eq!(found(&index, "modified:today", now, 120), ["plain.md"]);
        assert_eq!(
            found(&index, "modified:yesterday", now, 120),
            ["silvester.md"]
        );
        assert_eq!(
            found(&index, "modified:7d", now, 120),
            ["plain.md", "silvester.md"]
        );
        assert_eq!(found(&index, "modified:<7d", now, 120), ["neujahr.md"]);
        assert_eq!(
            found(&index, "modified:>7d", now, 120),
            ["plain.md", "silvester.md"]
        );

        assert_eq!(found(&index, "has:task", now, 0), ["silvester.md"]);
        assert_eq!(found(&index, "has:image", now, 0), ["neujahr.md"]);
        assert_eq!(
            found(&index, "has:link", now, 0),
            ["plain.md", "silvester.md"]
        );
        assert_eq!(found(&index, "is:pinned", now, 0), ["silvester.md"]);
        assert_eq!(
            found(&index, "is:untagged", now, 0),
            ["plain.md", "silvester.md"]
        );
        assert_eq!(found(&index, "tag:fest", now, 0), ["neujahr.md"]);

        // The trash only when asked, and marked.
        let trashed = index.search_at("#fest in:trash", now, 0).unwrap();
        assert_eq!(trashed.len(), 1);
        assert!(trashed[0].in_trash);
        assert_eq!(trashed[0].path, ".notesapp/trash/X.md");
        assert_eq!(found(&index, "#fest -in:trash", now, 0), ["neujahr.md"]);
    }
}
