// SPDX-License-Identifier: Apache-2.0
//! The first words of a note, shown below its title in the note list
//! (ADR-0068 rule 3).

use comrak::nodes::{AstNode, NodeValue};
use comrak::{Arena, Options, parse_document};

use crate::abc;
use crate::chordpro::Song;
use crate::tags::{is_tag_name, parse_options};
use crate::vault::skip_front_matter;

/// Most characters of an excerpt, without the `…` of one that was cut.
pub const EXCERPT_CHARS: usize = 100;

/// How much of the text after the title is parsed, in bytes. Marks, link
/// destinations and lines of tags are left out, so it is more than what is shown.
const PARSED_BYTES: usize = 2_000;

/// The first words of the note `text` after its title (format.md §5.2), on one
/// line and without Markdown marks: at most [`EXCERPT_CHARS`] characters, cut
/// after a word with `…`. Images, HTML and paragraphs of nothing but tags are
/// left out. Empty if nothing else follows the title.
#[must_use]
pub fn excerpt_of(text: &str) -> String {
    let rest = after_title(skip_front_matter(text));
    let mut end = rest.len().min(PARSED_BYTES);
    while !rest.is_char_boundary(end) {
        end -= 1;
    }
    let first_words = Wanted {
        // Spaces and line breaks are joined later, so a little more is collected.
        enough: EXCERPT_CHARS * 8,
        lines_of_tags: false,
    };
    shorten(&visible(&rest[..end], &first_words))
}

/// All visible text of `body`, Markdown without front matter: what
/// [`excerpt_of`] shows the start of, with the title and lines of tags.
pub(crate) fn visible_text(body: &str) -> String {
    let all = Wanted {
        enough: usize::MAX,
        lines_of_tags: true,
    };
    visible(body, &all)
}

/// Which part of a text's visible text is collected.
struct Wanted {
    /// Stop after about this many bytes.
    enough: usize,
    /// Whether paragraphs of nothing but tags belong to it.
    lines_of_tags: bool,
}

fn visible(body: &str, wanted: &Wanted) -> String {
    let arena = Arena::new();
    let mut found = String::new();
    collect(
        parse_document(&arena, body, &body_options()),
        wanted,
        &mut found,
    );
    found
}

/// How a text without its front matter is parsed: a line `---` at its start
/// is a rule there.
pub(crate) fn body_options() -> Options<'static> {
    let mut options = parse_options();
    options.extension.front_matter_delimiter = None;
    options
}

/// What follows the title: the text after the first line that is not empty,
/// and after the underline of a heading written with one.
fn after_title(body: &str) -> &str {
    let mut rest = body;
    let mut title_seen = false;
    while !rest.is_empty() {
        let (line, next) = rest
            .split_once('\n')
            .map_or((rest, ""), |(line, next)| (line, next));
        let line = line.trim();
        if title_seen {
            let underline = !line.is_empty()
                && (line.chars().all(|c| c == '=') || line.chars().all(|c| c == '-'));
            return if underline { next } else { rest };
        }
        title_seen = !line.is_empty();
        rest = next;
    }
    rest
}

/// Appends the visible text below `node`, until there is enough of it.
fn collect<'a>(node: &'a AstNode<'a>, wanted: &Wanted, out: &mut String) {
    if out.len() > wanted.enough {
        return;
    }
    let value = &node.data.borrow().value;
    match value {
        NodeValue::FrontMatter(_)
        | NodeValue::HtmlBlock(_)
        | NodeValue::HtmlInline(_)
        | NodeValue::Image(_)
        | NodeValue::FootnoteReference(_) => {}
        NodeValue::Text(text) => out.push_str(text),
        NodeValue::Code(code) => out.push_str(&code.literal),
        NodeValue::Math(math) => out.push_str(&math.literal),
        NodeValue::SoftBreak | NodeValue::LineBreak => out.push('\n'),
        NodeValue::CodeBlock(block) => {
            let lang = block.info.split_whitespace().next().unwrap_or_default();
            if lang.eq_ignore_ascii_case("chordpro") {
                out.push_str(&Song::parse(&block.literal).index_text());
            } else if lang.eq_ignore_ascii_case("abc") {
                out.push_str(&abc::index_text(&block.literal));
            } else {
                out.push_str(&block.literal);
            }
            out.push('\n');
        }
        _ => {
            let start = out.len();
            for child in node.children() {
                collect(child, wanted, out);
            }
            if !wanted.lines_of_tags
                && matches!(value, NodeValue::Paragraph)
                && only_tags(&out[start..])
            {
                out.truncate(start);
            }
            if value.block() {
                out.push('\n');
            }
        }
    }
}

/// `true` for one or more tags and nothing else.
pub(crate) fn only_tags(text: &str) -> bool {
    let mut words = text.split_whitespace().peekable();
    words.peek().is_some() && words.all(|w| w.strip_prefix('#').is_some_and(is_tag_name))
}

/// `text` on one line, cut after the last word that fits.
fn shorten(text: &str) -> String {
    let mut out = String::new();
    let mut length = 0;
    for word in text.split_whitespace() {
        let word_length = word.chars().count();
        let space = usize::from(!out.is_empty());
        if length + space + word_length > EXCERPT_CHARS {
            if out.is_empty() {
                out.extend(word.chars().take(EXCERPT_CHARS));
            }
            out.push('…');
            return out;
        }
        if space == 1 {
            out.push(' ');
        }
        out.push_str(word);
        length += space + word_length;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_words_after_the_title() {
        for (text, expected) in [
            (
                "# Tuner\n\nBuild the *case* first.\n",
                "Build the case first.",
            ),
            ("---\nid: x\n---\n# Tuner\nBuild it.", "Build it."),
            ("Tuner\n=====\n\nBuild it.", "Build it."),
            ("Tuner\n---\nBuild it.\n---\nMore", "Build it. More"),
            ("First line\nsecond line", "second line"),
            ("\n\n# Tuner\r\n\r\nBuild it.\r\n", "Build it."),
            ("# Tuner\n\n- [ ] solder\n- [x] drill\n", "solder drill"),
            (
                "# T\n\nSee [the plan](https://example.org/a) and [[Coil]] `now`.",
                "See the plan and Coil now.",
            ),
            ("# T\n\n| a | b |\n| --- | --- |\n| c | d |\n", "a b c d"),
            ("# Only a title", ""),
            ("", ""),
        ] {
            assert_eq!(excerpt_of(text), expected, "{text:?}");
        }
    }

    #[test]
    fn pictures_html_and_lines_of_tags_are_left_out() {
        let text = "# T\n\n#radio #qrp/tuner\n\n![T.pdf](../attachments/ab/cd.pdf)\n\n<div>x</div>\n\n\
                    About #radio.\n\n#other";
        assert_eq!(excerpt_of(text), "About #radio.");
        assert_eq!(excerpt_of("# T\n\n![T.pdf](a.pdf)\n\n#radio"), "");
    }

    #[test]
    fn a_song_shows_its_words_without_chords() {
        let text = "# Song\n\n```chordpro\n[C]Row, row, [G]row\n```\n";
        assert_eq!(excerpt_of(text), "Row, row, row");
    }

    #[test]
    fn long_text_is_cut_after_a_word() {
        let excerpt = excerpt_of(&format!("# T\n\n{}", "wörter ".repeat(2_000)));
        assert_eq!(excerpt.chars().count(), 98);
        assert!(excerpt.ends_with("wörter…"), "{excerpt}");
        // One word longer than the limit, and a cut inside a character.
        let one = excerpt_of(&format!("# T\n\nx{}", "ö".repeat(2_000)));
        assert_eq!(one.chars().count(), EXCERPT_CHARS + 1);
    }
}
