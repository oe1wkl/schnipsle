# ADR-0065: Removing a tag from notes

- Status: Accepted
- Date: 2026-12-19
- Deciders: Willi Kraml
- Related: F-11, F-25, N-04, ADR-0008, ADR-0011, ADR-0018, ADR-0021, ADR-0040, ADR-0064, [format.md §5.3, §7, §9, §10](../format.md#53-tags)

## Context

Captured notes get the tag `#inbox` (ADR-0064), which should go once a note is sorted. Today that means deleting it by hand in each note. A tag can be renamed or merged in all notes (ADR-0040), but not removed: the rename refuses an empty name.

Allowing the empty name would not remove a tag. A rename replaces the name after the `#` and leaves the `#` itself:

| Before | After a rename to nothing |
| --- | --- |
| `#inbox #radio` | `# #radio`, a heading |
| `#inbox` on a line of its own | `#`, an empty heading |
| `#inbox/later` | `#/later`, no tag at all |

So the `#` has to go too, and then it matters where the tag stands. Tags added by captures and imports are on a line of tags at the end of the note. But a tag can also be a word of a sentence, as in "Notes on #radio from Graz", and taking it out whole would drop a word the user wrote.

ADR-0040 does not settle this. It only decides that a merge keeps both occurrences in a note that had both tags.

## Decision

**Removing a tag is an action of its own, for the open note or for all notes. On a line of tags the tag goes; inside text only its `#` goes, so the word stays. For all notes it has the report, the snapshots and the Undo of ADR-0040.**

1. **Not a rename.** The rename still refuses an empty name, so clearing the name field by mistake never removes a tag.
2. **What changes in a note.** Every tag whose key (§5.3) equals the removed tag's key:
   - **On a line of tags**, a line that holds nothing but tags and spaces, the tag goes with the space that set it apart: `#inbox #radio` becomes `#radio`. If no tag is left, the line goes. If an empty line or the end of the note follows, the empty line above it goes as well.
   - **Anywhere else**, only the `#` goes: "Notes on #radio from Graz" becomes "Notes on radio from Graz", and `- Call Anna #inbox` becomes `- Call Anna inbox`.
   - **If taking out a whole line would change what the text around it is**, only the `#` goes there too. In a paragraph whose first line is `#inbox` and whose second is `1986. A good year`, the second line would otherwise turn into a numbered list.
   - Everything else stays byte for byte, and so does all text that §5.3 does not take as a tag. Notes in the trash and versions in the history are not edited.
3. **Subtags stay.** Removing `inbox` leaves `#inbox/later` as it is. The tag folder `inbox` then remains as long as a subtag does.
4. **Smart folders stay.** Their searches are not rewritten, as there is no right way to take a tag out of one: `#inbox` alone would become empty, which §9 rule 1 forbids, and `#radio #inbox` would suddenly find every radio note. A search for the removed tag then finds only the notes with one of its subtags, or none, until a note has the tag again.
5. **The tag of captured notes stays.** If the removed tag is the vault's `capture_tag`, the setting does not change, and the next captured note gets the tag again.
6. **From the open note.** Each tag of the note, shown in the bar under it, can be removed there. This is one edit in the editor: it is saved like typing, and ⌘Z takes it back. There is no report.
7. **From all notes.** The dialog behind ✎ on a tag folder gets "Remove from all notes…". Before anything is written, it reports:
   - the notes that change, by title;
   - how many tags go, and how many leave their word in the text;
   - the subtags that stay;
   - the smart folders that search for the tag and stay as they are;
   - if it is the tag of captured notes, that new ones will still get it.
8. **Writing and Undo** follow ADR-0040 rules 6 and 7: a hash check and a snapshot for each note, a new `modified`, and a list of the notes skipped. Undo takes back the last change of a tag in all notes, whether a rename or a removal, until the app quits or the vault closes.

The vault format does not change.

## Options considered

| Option | Pros | Cons |
| --- | --- | --- |
| An action of its own: the tag goes from a line of tags, only the `#` inside text (chosen) | No word is lost; lines of tags stay tidy | Two rules; a tag added after a sentence leaves its word behind |
| Rename to an empty name | Hardly any new code | Leaves the `#`, which makes headings (see Context); clearing the field by mistake would remove the tag |
| Always remove `#tag` whole | `- Call Anna #inbox` comes out clean | "Notes on #radio from Graz" loses its word |
| Always remove only the `#` | One rule | Leaves words such as `inbox radio` under the note, which exports then show, as they leave out only a line of tags (ADR-0021) |
| Ask in the dialog whether words stay | Each removal can fit its notes | One answer for all notes at once, where some have the tag in a sentence and some after one |
| Subtags go too, as they move along in a rename | The tag folder is gone at once | Removing `projects` would also take `tuner` from `#projects/tuner`, which the user did not name |
| Rewrite the searches of smart folders | No search for a tag that is gone | Empty or wider searches (rule 4) |

## Consequences

- Positive:
  - A sorted note leaves the inbox with one click, on the Mac and the iPhone.
  - Nothing the user wrote is lost, and every changed note can be taken back from its history.
- Negative:
  - A tag added after a sentence leaves a stray word, such as "Call Anna inbox". The report counts these.
  - After the app quits, nothing lists which notes had the tag; only each note's history does. A rename that merged nothing can be reversed by another rename; a removal cannot.
  - The changed notes move to the top of "Recently changed", and a later re-import skips them as changed here (§12.3), both as after a rename.
  - A note without a heading that starts with a line of tags is titled by that line (§5.2), so its title and file name can change.
- Follow-up work:
  - `schnipsle-core`: the removal in the `retag` module, sharing plan, apply and undo with the rename. Tests for every row of the §5.3 table and for rule 2: first, last and only tag of a line, the same tag twice, a line of tags at the top, in the middle and at the end, tags in headings, lists, quotes, tables and links, and lines whose removal would make a list, a code block or a heading.
  - Tauri commands, the dialog and its report, and the note's tags in the bar as controls; today they are plain text.
  - The manual's chapters on tags and on quick capture, and the changelog.
  - Later, once the note list can select several notes: the same removal for the notes selected.
