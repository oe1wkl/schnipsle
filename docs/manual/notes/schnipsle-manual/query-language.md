---
id: 01M8EAJZW0SBC98SYAA2Y0ZTG4
created: 2026-11-27T12:00:00+01:00
modified: 2026-12-22T17:00:00+01:00
---

# Query language

The search field and smart folders (format.md §9) use the same language. A query is a list of terms; a note is found if it matches **all** of them.

## Terms

| Term                | Finds notes …                                                            | Example                                                    |
| ------------------- | ------------------------------------------------------------------------ | ---------------------------------------------------------- |
| `word`              | with a word starting with it; case and accents are ignored               | `antenne` finds "Antennentuner", `gehause` finds "Gehäuse" |
| `"words in order"`  | with these words next to each other                                      | `"40 m band"`                                              |
| `#tag` or `tag:tag` | with the tag or one of its subtags                                       | `#radio` finds `#radio/qrp` too                            |
| `created:…`         | created in a period (front matter `created`, else the file's time)       | `created:2026`                                             |
| `modified:…`        | last changed in a period (front matter `modified`, else the file's time) | `modified:7d`                                              |
| `has:image`         | with an image                                                            |                                                            |
| `has:task`          | with a task (`- [ ]` or `- [x]`)                                         |                                                            |
| `has:link`          | with a link to a note, a file or the web                                 |                                                            |
| `has:chord`         | with a chord in a song sheet (` ```chordpro ` block)                     |                                                            |
| `chord:…`           | with this chord in a song sheet                                          | `chord:Am`, `chord:F#m7`, `chord:D/F#`                     |
| `is:pinned`         | pinned (front matter `pinned: true`)                                     |                                                            |
| `is:untagged`       | without any tag                                                          |                                                            |
| `in:trash`          | in the trash; without it the trash is not searched                       | `#radio in:trash`                                          |

Operators and their values ignore case: `Has:Task` works too. An operator with a value it does not know (`has:music`, `created:soon`) is searched as a word.

## Documents

Words and phrases also find a note by the text of the PDFs it links to, whether it shows them or links to them: `4711` finds the note with the invoice whose text has that number. Notes whose own text has the words come first, then those found only in a PDF, ranked by the PDF's best page. For such a note, the list shows the PDF's name and, if it has several pages, that page and on how many pages the words were found ("In Invoice March, page 2 · found on 5 pages"), and below them the words around the hit. Of two pages that match equally well, the earlier one is shown.

Schnipsle reads a PDF's text once, on the first Mac or iPhone that has the PDF, and keeps it beside the PDF in `attachments`, as `….pdf.txt`. Your other devices search that text without downloading the PDF. A PDF only in iCloud is read once it is downloaded. Scans without a text layer have no text to find yet.

## Songs and scores

How to write them is in [Music](music.md).

Words and phrases find song sheets (format.md §5.7) by their lyrics, read without the chord brackets (`aufgegangen` finds `aufge[D]gangen`), and by the `title`, `subtitle`, `artist`, `composer` and `lyricist` directives. ChordPro comments (`# …`), tablature and other directives are not searched.

Scores in ABC (format.md §5.6) are found by their titles (`T:`), composers (`C:`) and lyrics (`w:` under the notes, `W:` after the tune). Syllables are read as words, so `aufgegangen` finds `w: auf-ge-gan-gen`, also when a word goes on in the next `w:` line. The accents of ABC count as the letters they stand for: `\"u`, `&uuml;` and `\u00fc` are found as `ü`. The notes, the other fields and `%` comments are not searched.

`chord:` compares the whole chord as written in the song: `chord:Am` does not find `Am7` or `A`. The root letter may be lower case (`chord:am`), and `♯`/`♭` count as `#`/`b`. Songs with German note names are searched as written, so `chord:H7` finds a German `[H7]`.

## Combining

| Write    | Meaning                  | Example                     |
| -------- | ------------------------ | --------------------------- |
| `a b`    | both                     | `#radio has:task`           |
| `a OR b` | either; `OR` in capitals | `dipol OR yagi`             |
| `-a`     | not                      | `#radio -#done`             |
| `( … )`  | grouping                 | `(dipol OR yagi) -in:trash` |

`OR` binds weaker than the space: `a b OR c` means "(a and b) or c".

## Dates

A date term takes a period, a comparison or a range:

| Value                | Period                                                    |
| -------------------- | --------------------------------------------------------- |
| `2026`               | the year                                                  |
| `2026-10`            | the month                                                 |
| `2026-10-23`         | the day                                                   |
| `today`, `yesterday` | the day                                                   |
| `7d`, `2w`           | the last 7 days, the last 2 weeks (counted back from now) |
| `3m`, `1y`           | since the same date and time 3 months or 1 year ago       |

| Form           | Meaning                                                          | Example                                       |
| -------------- | ---------------------------------------------------------------- | --------------------------------------------- |
| `created:P`    | within P                                                         | `created:2026-10`                             |
| `created:>P`   | after the end of P                                               | `modified:>2026-06`                           |
| `created:>=P`  | from the start of P                                              | `created:>=2026`                              |
| `created:<P`   | before the start of P                                            | `created:<2026`                               |
| `created:<=P`  | until the end of P                                               | `modified:<=yesterday`                        |
| `created:P..Q` | from the start of P to the end of Q; either side may be left out | `created:2026-01..2026-03`, `modified:..2025` |

Days begin at midnight in your time zone. For the relative forms, `>` and `<` compare with the moment they name: `modified:<7d` finds notes **not** changed in the last 7 days.

## Results

Pinned notes come first, then the rest. Words and phrases rank the results: notes where they occur in the title come first, then by how well the text matches. A query without words (only tags, dates or flags) lists the most recently changed notes first.

The menu above the list changes the order: **Relevance**, as just described, **Recently changed**, **Least recently changed**, **Recently created**, **Least recently created** or **Title**. By relevance, a search shows the best 200 notes; in the other orders it shows all it finds. Your choice lasts until you quit Schnipsle.

## Smart folders

A smart folder is a saved query. Search for something, then tap **Save** next to the search field and give the folder a name; or tap **New smart folder**. The number beside a folder is how many notes it finds now, not counting the trash unless the query asks for `in:trash`. The ✎ button next to a folder changes its name, its query, the folder it sits in and the order of its notes (recently or least recently changed, recently or least recently created, or by title); pinned notes still come first. The menu above the list changes the order too, and the folder keeps it, on your other devices as well. A folder shows all the notes it finds; one saved from a search starts in the order the search had, or with the most recently changed notes first if that was **Relevance**. Deleting a folder never deletes notes, and its subfolders move up a level.

Drag a folder by its ≡ handle to move it: onto the upper or lower edge of another folder to place it before or after that one, onto the middle of a folder to put it inside. With the keyboard, focus the handle and use ↑ and ↓ to reorder, → to move the folder into the one above it, ← to move it out of its parent.

The folders are stored in `.notesapp/smart-folders.yaml` (format.md §9), so they sync with the vault.

#schnipsle_manual
