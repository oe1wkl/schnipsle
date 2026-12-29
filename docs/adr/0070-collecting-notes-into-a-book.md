# ADR-0070: Collecting notes into a book, and arranging them

- Status: Accepted
- Date: 2026-12-28
- Deciders: Willi Kraml
- Related: F-06, F-12, ADR-0008, ADR-0049, ADR-0051, ADR-0052, ADR-0065, ADR-0066, ADR-0068, format.md §5.4, §7, §10

## Context

A note that links to other notes can be exported as a book, in the order of its links (ADR-0049). The links are typed by hand, which ADR-0049 names as a drawback.

The owner asked on 2026-12-28 for help with larger books: 40 notes have a tag, or are in a smart folder, and shall become a book. Their titles and links should be collected into a `#book` note by one command, so that only the order is left to do, and moving the entries up and down in the book note should be easy too.

The editor moves the line with the cursor by ⌥↑ and ⌥↓ already, which comes with CodeMirror. That is not in the manual, needs a keyboard, and takes many steps in a list of 40.

## Decision

**"Make a Book…" writes a note with a link to every note the list shows, or adds the missing ones to a book there is. "Arrange…" shows the entries of the open book note as a list to drag into order. A book stays an ordinary note with links; the vault format does not change.**

### Make a Book…

1. **What is collected.** The notes the list shows, all of them and in its order: a tag folder, a smart folder, a search, all notes. The trash does not offer it. A note not downloaded yet is, by the title the index has.
2. **The dialog** says how many notes there are and asks for one of two:
   - **A new book**, with a title to change. The name of the list is filled in: the tag, or the smart folder's name; for a search or all notes the field starts empty and has to be filled.
   - **Add to a book**: one of the notes with the tag `#book`, the last changed first. It says how many of the notes the book does not link to yet.
3. **A new book** is written as any new note, named after its title, and opened:

   ```markdown
   # Folk songs

   - [Greensleeves](greensleeves.md)
   - [Scarborough Fair](scarborough-fair.md)

   #book
   ```

   - The links are relative `.md` links, as in the manual (ADR-0051), percent-encoded where needed. They lead to one file, also when two notes have the same title, and stay right when a note gets another title. The editor opens them with ⌘-click; it does not open `[[Title]]`.
   - The link text is the note's title as its heading has it, with `[` and `]` escaped, and without the tags at its end; a tag within it is escaped. Otherwise the book would get the tags of its notes. A title that would not stay one link is escaped letter by letter.
   - A file no relative link can lead to, such as one with a colon in its name, is linked as `[[Title]]`.
   - The tag that was collected is **not** given to the book, or the book would show up among its own notes.
4. **Adding** puts the missing notes after the book's last entry, in the order of the list; without an entry, at the end of the text, before a final line of tags. Which notes a book has is decided as its export does (ADR-0049 rule 2), so a note linked by `[[Title]]`, or in the middle of a sentence, counts. Nothing in the book is moved, changed or removed, also not the link to a note that no longer has the tag. The book itself is never added. If the links would not be links there, as below a code block left open, nothing is written and the dialog says so. The earlier text goes into the history first, and a book changed elsewhere meanwhile is not overwritten (format.md §7, §10).
5. **The collected notes are not changed**, so their dates stay.
6. **Where.** File › Make a Book… on the Mac, and a button by the list's Export button on every device.

### Arrange…

7. **What is an entry.** A list item whose own text is nothing but links to notes. What is nested under it moves with it. Every other line, such as a sentence with a link in it or a list in a quotation, is not an entry and stays where it is.
8. **The list** shows the entries by their link text, with the note's headings between them as dividers, which do not move. The note's title is not one of them, so nothing gets above it. An entry is dragged by a ≡ handle, by mouse or touch, or moved with ↑ and ↓ on the handle, as smart folders are. Dragged past a heading, it goes to the list under that heading; where there is none, one is started. So parts of a book are made by writing headings in the note and dragging the entries under them.
9. **Done** changes the open note's text in one step, which one Undo takes back (ADR-0066); **Cancel** changes nothing. Only the lines of entries move, as they are written, and only of those that have to: a moved entry goes to the list of the entry before it, with the bullet or number of that list, and a numbered list is numbered again by place. If an order cannot be written, for example below a code block left open, nothing is changed and the dialog says so. If the note changed while the list was open, for example by sync, nothing is written: the list is read again, and says so.
10. **Where.** **Arrange…** in the bar under a note on every device, and in the Edit menu on the Mac; only for a note with two entries or more. It needs no tag: nothing marks a note as a book (ADR-0049 rule 1). `#book` only says which notes rule 2 offers.

### Both

11. **In the core.** What goes into a book, the text added, the entries of a note and the text after arranging are functions of `schnipsle-core` with tests. The app wraps them as commands, and the page shows the dialogs.
12. **The manual** explains both under "A note as a book" in Export, and ⌥↑ and ⌥↓ in Keyboard and VoiceOver.

## Options considered

| Option | Pros | Cons |
| --- | --- | --- |
| Links written into a book note (chosen) | Works with the export there is; no format change; every editor shows it | A book does not follow the tag on its own; adding is a command |
| A book that is a saved search, always up to date | Nothing to add by hand | An order of one's own needs a list of notes in the vault, a format change ADR-0049 decided against; a note could get into a book unseen |
| Relative `.md` links (chosen) | One file, whatever the titles; opened by the editor | Longer to read in the source |
| `[[Title]]` links | Short | Two notes of one title cannot be told apart, and the export leaves both out; a changed title breaks the link; the editor does not open them |
| A list of its own to arrange (chosen) | All entries in few lines, large handles for a finger; works the same on every device; one step to undo | One more dialog |
| Handles in the editor, beside each list item | No dialog | Easily hit while scrolling on the iPhone; 40 entries with text between them take many screens |
| ⌥↑ and ⌥↓ only | There already | Needs a keyboard; one line at a time |
| Headings move with their entries | Whole parts are rearranged in one go | Their other text would have to move too; can follow once someone needs it |

## Consequences

- Positive: a book of 40 notes is made in two steps, and a later note is added without losing the order. The same list arranges any note of links, such as a playlist or a reading list.
- Negative: a book does not notice notes that get the tag later; "Add to a book" has to be used again. The link text is the title at the time of collecting; the export uses the title the note has then.
- Follow-up work:
  - Core, then Make a Book…, then Arrange…, each tried on the Mac, the iPhone and the iPad.
  - ADR-0049's drawback "links typed by hand" is settled for books; completion of note links while typing stays with F-12.
  - Collecting only notes selected in the list, once the list can select several (ADR-0065).
