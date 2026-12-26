// SPDX-License-Identifier: Apache-2.0
//! Tags to suggest while one is typed: those of the vault that match what is
//! there so far, in the spelling the tag folders show (ADR-0008 rule 5).
//!
//! Case and accents do not matter for a match, so `osterreich` finds
//! `Österreich`. The best kind of match comes first, and within a kind the
//! tags on the most notes. A tag used only as a parent (`#projects` of
//! `#projects/tuner`) is a tag folder too and is suggested like any other.

use rusqlite::params;
use serde::Serialize;

use crate::index::{Index, Result};
use crate::layout::NOTES_DIR;
use crate::tags::normalize;
use crate::vault::title_sort_key;

/// A match in the middle of a word needs this many characters.
const INSIDE_A_WORD: usize = 2;

/// A tag to suggest. Serialized with camelCase names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagSuggestion {
    /// The tag as shown, without `#`, e.g. `Projects/Tuner`.
    pub name: String,
    /// Notes with it or a tag below it, as in the tag folder.
    pub count: usize,
}

/// How a tag matches what was typed, best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Match {
    /// It is the tag typed.
    Same,
    /// The same but for accents.
    SameLetters,
    /// It starts with what was typed.
    Start,
    /// A word in it does: `tuner` in `projects/tuner` or `my-tuner`.
    Word,
    /// It contains what was typed.
    Inside,
}

/// How the tag `key` matches `typed`, which is `folded` without accents.
fn match_of(key: &str, typed: &str, folded: &str) -> Option<Match> {
    if key == typed {
        return Some(Match::Same);
    }
    let tag = title_sort_key(key);
    if tag == folded {
        return Some(Match::SameLetters);
    }
    if tag.starts_with(folded) {
        return Some(Match::Start);
    }
    let at_word = |(at, _): (usize, &str)| tag[..at].ends_with(['/', '-', '_']);
    if tag.match_indices(folded).any(at_word) {
        return Some(Match::Word);
    }
    (folded.chars().count() >= INSIDE_A_WORD && tag.contains(folded)).then_some(Match::Inside)
}

impl Index {
    /// At most `limit` tags matching `typed` (without `#`), the best first;
    /// the most used ones if nothing is typed yet.
    ///
    /// `open_note` (relative to `notes/`) is the note being typed in. It is
    /// saved while its text is written, so the tag typed so far may already be
    /// in the index: it is left out unless another note has it too, as a
    /// suggestion says that a tag exists.
    ///
    /// # Errors
    /// SQLite errors.
    pub fn suggest_tags(
        &self,
        typed: &str,
        open_note: Option<&str>,
        limit: usize,
    ) -> Result<Vec<TagSuggestion>> {
        let typed = normalize(typed);
        let folded = title_sort_key(&typed);
        let open = open_note.map(|path| format!("{NOTES_DIR}/{path}"));
        let mut query = self.db().prepare_cached(
            "SELECT t.key, count(*), count(CASE WHEN n.path = ?1 THEN 1 END) FROM note_tags t
             JOIN notes n ON n.rowid = t.note AND n.state = 'active' GROUP BY t.key",
        )?;
        let rows = query.query_map(params![open], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?;
        let mut found = Vec::new();
        for row in rows {
            let (key, count, in_open) = row?;
            let Some(kind) = match_of(&key, &typed, &folded) else {
                continue;
            };
            if kind == Match::Same && count == in_open {
                continue;
            }
            found.push((kind, count, key));
        }
        found.sort_by_cached_key(|(kind, count, key)| (*kind, -count, title_sort_key(key)));
        found.truncate(limit);
        if found.is_empty() {
            return Ok(Vec::new());
        }
        let names = self.tag_names()?;
        Ok(found
            .into_iter()
            .map(|(_, count, key)| TagSuggestion {
                name: names.get(&key).cloned().unwrap_or(key),
                count: usize::try_from(count).unwrap_or(0),
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{FileStamp, NoteState, analyze};

    fn index(notes: &[(&str, &str)]) -> Index {
        let mut index = Index::in_memory().unwrap();
        for (path, text) in notes {
            let state = if path.starts_with(".notesapp") {
                NoteState::Trash
            } else {
                NoteState::Active
            };
            let stamp = FileStamp {
                mtime_ms: 1,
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
            ("notes/a.md", "#Radio #cw #projects/Tuner"),
            ("notes/b.md", "#radio #antenna"),
            ("notes/c.md", "#radio #Österreich #antenna-tuner"),
            ("notes/d.md", "#cw #projects/shed"),
            (".notesapp/trash/e.md", "#radiosonde"),
        ])
    }

    fn names(index: &Index, typed: &str) -> Vec<String> {
        let found = index.suggest_tags(typed, None, 20).unwrap();
        found.into_iter().map(|s| s.name).collect()
    }

    #[test]
    fn nothing_typed_suggests_the_most_used() {
        let found = sample().suggest_tags("", None, 3).unwrap();
        let listed: Vec<_> = found.iter().map(|s| (s.name.as_str(), s.count)).collect();
        // The usual spelling, and the parent of two tags counts both notes.
        assert_eq!(listed, [("radio", 3), ("cw", 2), ("projects", 2)]);
    }

    #[test]
    fn the_start_of_a_tag_beats_a_word_in_it_and_the_middle_of_a_word() {
        let index = sample();
        assert_eq!(names(&index, "an"), ["antenna", "antenna-tuner"]);
        assert_eq!(names(&index, "t"), ["antenna-tuner", "projects/Tuner"]);
        assert_eq!(names(&index, "enn"), ["antenna", "antenna-tuner"]);
        // One letter in the middle of a word says nothing.
        assert_eq!(names(&index, "w"), [""; 0]);
    }

    #[test]
    fn levels_can_be_typed_with_their_slash() {
        let index = sample();
        assert_eq!(
            names(&index, "projects/"),
            ["projects/shed", "projects/Tuner"]
        );
        assert_eq!(names(&index, "Projects/t"), ["projects/Tuner"]);
    }

    #[test]
    fn case_and_accents_do_not_matter() {
        let index = index(&[
            ("notes/a.md", "#Österreich #schon"),
            ("notes/b.md", "#schon #schön"),
        ]);
        assert_eq!(names(&index, "oster"), ["Österreich"]);
        assert_eq!(names(&index, "ÖSTER"), ["Österreich"]);
        assert_eq!(names(&index, "o\u{308}ster"), ["Österreich"]); // decomposed
        // The tag typed comes first, though the other one is used more.
        assert_eq!(names(&index, "schön"), ["schön", "schon"]);
    }

    #[test]
    fn trash_and_unknown_tags_are_not_suggested() {
        let index = sample();
        assert_eq!(names(&index, "radios"), [""; 0]);
        assert_eq!(names(&index, "antena"), [""; 0]);
        assert_eq!(names(&index, "100%"), [""; 0]);
    }

    #[test]
    fn the_tag_being_typed_is_no_suggestion_for_itself() {
        // Saved in the middle of the word: `#antena` and `#cw` are in the open note.
        let index = index(&[
            ("notes/open.md", "#antena #cw"),
            ("notes/b.md", "#cw #antenna"),
        ]);
        let found = |typed: &str| {
            let found = index.suggest_tags(typed, Some("open.md"), 20).unwrap();
            found.into_iter().map(|s| s.name).collect::<Vec<_>>()
        };
        assert_eq!(found("antena"), [""; 0]);
        assert_eq!(found("cw"), ["cw"]); // another note has it
        assert_eq!(found("ante"), ["antena", "antenna"]);
    }
}
