// SPDX-License-Identifier: Apache-2.0
//! The number of words in the open note or in the text selected in it, with a
//! reading time, for the line under the note. Counted each time, never stored.

use std::ops::Range;

use comrak::nodes::NodeValue;
use comrak::{Arena, parse_document};
use serde::Serialize;

use crate::excerpt::{body_options, only_tags, visible_text};
use crate::vault::skip_front_matter;

/// Words read in a minute, for the reading time: a calm pace for prose.
const WORDS_PER_MINUTE: usize = 200;

/// What [`count_words`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct WordCount {
    /// Words, as [`count_words`] says.
    pub words: usize,
    /// Reading time in minutes, rounded; at least 1 if there is a word.
    pub minutes: usize,
}

/// Counts the words a reader sees in the note `text`, or in the part of it
/// `selected`, given in UTF-16 units as the editor counts.
///
/// Left out are the front matter, the final line of tags (format.md §5.3), and
/// what is not text to read: Markdown marks, link destinations, pictures and
/// HTML. A song counts with its title and lyrics, not its chords; a score with
/// its title, composer and lyrics. A word is what stands between spaces and has a letter
/// or digit in it, so a lone dash is none.
#[must_use]
pub fn count_words(text: &str, selected: Option<Range<usize>>) -> WordCount {
    let body = skip_front_matter(text);
    let body_start = text.len() - body.len();
    let chosen = selected.map_or(body_start..text.len(), |s| bytes_of(text, &s));
    let tags = final_tag_line(body).map_or(text.len()..text.len(), |line| {
        body_start + line.start..body_start + line.end
    });
    // One text, so that footnotes written below the tags keep their references.
    let mut counted = String::new();
    for part in [body_start..tags.start, tags.end..text.len()] {
        let start = part.start.max(chosen.start);
        let end = part.end.min(chosen.end);
        if start < end {
            counted.push_str(&text[start..end]);
        }
    }
    let words = visible_text(&counted)
        .split(|c: char| c.is_whitespace() || c == '—')
        .filter(|word| word.chars().any(char::is_alphanumeric))
        .count();
    WordCount {
        words,
        minutes: match words {
            0 => 0,
            _ => ((words + WORDS_PER_MINUTE / 2) / WORDS_PER_MINUTE).max(1),
        },
    }
}

/// The bytes of `text` for a range of UTF-16 units; what lies beyond the end
/// is cut off.
fn bytes_of(text: &str, units: &Range<usize>) -> Range<usize> {
    let (mut start, mut end) = (text.len(), text.len());
    let mut unit = 0;
    for (at, c) in text.char_indices() {
        if unit >= units.start && at < start {
            start = at;
        }
        if unit >= units.end {
            end = at;
            break;
        }
        unit += c.len_utf16();
    }
    start.min(end)..end
}

/// Where in `body` the final line of tags is: a last paragraph of nothing but
/// tags. Footnotes are at the end of the tree, wherever they are written.
pub(crate) fn final_tag_line(body: &str) -> Option<Range<usize>> {
    let arena = Arena::new();
    let root = parse_document(&arena, body, &body_options());
    let last = root
        .reverse_children()
        .find(|node| !matches!(node.data().value, NodeValue::FootnoteDefinition(_)))?;
    let data = last.data();
    if !matches!(data.value, NodeValue::Paragraph) {
        return None;
    }
    let mut lines = body.split_inclusive('\n');
    let first = data.sourcepos.start.line.checked_sub(1)?;
    let count = data.sourcepos.end.line.checked_sub(first)?;
    let start: usize = lines.by_ref().take(first).map(str::len).sum();
    let end = start + lines.take(count).map(str::len).sum::<usize>();
    only_tags(&body[start..end]).then_some(start..end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> usize {
        count_words(text, None).words
    }

    /// The words counted with `part` of `text` selected.
    fn words_selected(text: &str, part: &str) -> usize {
        let at = text.find(part).expect("part of the text");
        let start = text[..at].encode_utf16().count();
        let end = start + part.encode_utf16().count();
        count_words(text, Some(start..end)).words
    }

    #[test]
    fn words_as_a_reader_sees_them() {
        for (text, expected) in [
            ("", 0),
            ("# Tuner\n\nBuild the *case* first.\n", 5),
            ("**bold**ly said", 2),
            ("Grüße aus Österreich, 73 de OE1WKL", 6),
            ("a well-known coil – or not — yes—no", 7),
            ("- [ ] solder\n- [x] drill\n\n---\n\n1. test", 3),
            (
                "See [the plan](https://example.org/a) and [[Coil]] `now`.",
                6,
            ),
            ("| a | b |\n| --- | --- |\n| c | d |\n", 4),
            ("![A tuner](a.jpg) here<br>\n\n<div>not this</div>\n", 1),
            ("First\r\nsecond\r\n", 2),
            ("text[^1] here\n\n[^1]: A note below.\n", 5),
        ] {
            assert_eq!(words(text), expected, "{text:?}");
        }
    }

    #[test]
    fn front_matter_and_the_final_tag_line_are_left_out() {
        let text = "---\nid: 01ABC\npinned: true\n---\n# Tuner\n\n#radio\n\nAbout #qrp coils.\n\n#radio #a/b\n#c\n";
        assert_eq!(words(text), 5);
        assert_eq!(words("#radio #qrp\n"), 0);
        // Not a line of tags only, or not the last one.
        assert_eq!(words("Coils\n\n#radio and more\n"), 4);
        assert_eq!(words("Coils\n\n```\n#radio\n```\n"), 2);
        assert_eq!(words("Coils[^1]\n\n#radio\n\n[^1]: Wound by hand.\n"), 4);
    }

    #[test]
    fn songs_and_scores_count_their_words() {
        assert_eq!(
            words("```chordpro\n{title: Boat}\n[C]Row, row, [G]row\n```\n"),
            4
        );
        assert_eq!(words("```abc\nX:1\nT:The Ash Grove\nK:G\nGABc|\n```\n"), 3);
    }

    #[test]
    fn a_selection_counts_only_what_is_in_it() {
        let text = "---\nid: 01ABC\n---\n# 🎵 Lied\n\nGrüße aus *Wien* heute.\n\n#radio #qrp\n";
        assert_eq!(words(text), 5);
        assert_eq!(words_selected(text, "aus *Wien*"), 2);
        assert_eq!(words_selected(text, "Lied\n\nGrüße"), 2);
        assert_eq!(words_selected(text, "🎵"), 0);
        // Nothing of the front matter or the tag line, also when all is selected.
        assert_eq!(words_selected(text, "id: 01ABC"), 0);
        assert_eq!(words_selected(text, "#radio"), 0);
        assert_eq!(words_selected(text, "heute.\n\n#radio #qrp"), 1);
        assert_eq!(words_selected(text, text), 5);
        // Beyond the end, inside a character, and the wrong way round.
        assert_eq!(count_words(text, Some(0..9_999)).words, 5);
        assert_eq!(count_words("🎵 a", Some(1..4)).words, 1);
        #[allow(clippy::reversed_empty_ranges)]
        let reversed = count_words("a b", Some(3..1));
        assert_eq!(reversed.words, 0);
    }

    #[test]
    fn the_reading_time_is_rounded_to_minutes() {
        for (words, minutes) in [(0, 0), (1, 1), (299, 1), (300, 2), (2_000, 10)] {
            let count = count_words(&"wort ".repeat(words), None);
            assert_eq!(count, WordCount { words, minutes });
        }
    }
}
