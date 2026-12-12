# Schnipsle manual

The manual is a vault of its own: each part is a note in [`notes/schnipsle-manual/`](notes/schnipsle-manual/), carrying the tag `#schnipsle_manual`. Schnipsle adds these notes to the vault it makes at its first start, and **Help › Manual** opens them (ADR-0048, ADR-0051).

In reading order:

1. [Schnipsle manual](notes/schnipsle-manual/schnipsle-manual.md), the title page
2. [Getting started](notes/schnipsle-manual/getting-started.md)
3. [Markdown](notes/schnipsle-manual/markdown.md)
4. [Notes and pictures](notes/schnipsle-manual/notes-and-pictures.md)
5. [Quick capture](notes/schnipsle-manual/quick-capture.md)
6. [Tags and smart folders](notes/schnipsle-manual/tags-and-smart-folders.md)
7. [Query language](notes/schnipsle-manual/query-language.md)
8. [Vaults and files](notes/schnipsle-manual/vaults-and-files.md)
9. [Sync with iCloud](notes/schnipsle-manual/sync-with-icloud.md)
10. [History and trash](notes/schnipsle-manual/history-and-trash.md)
11. [Import](notes/schnipsle-manual/import.md)
12. [Export](notes/schnipsle-manual/export.md)
13. [Music](notes/schnipsle-manual/music.md)
14. [Settings](notes/schnipsle-manual/settings.md)
15. [Keyboard and VoiceOver](notes/schnipsle-manual/keyboard.md)
16. [Example: Pancakes](notes/schnipsle-manual/example-pancakes.md)
17. [Example: Tomato soup](notes/schnipsle-manual/example-tomato-soup.md)
18. [Example: Packing list](notes/schnipsle-manual/example-packing-list.md)
19. [Example: A walk by the lake](notes/schnipsle-manual/example-a-walk-by-the-lake.md)

Writing a manual note: keep its `id` and `created`, change `modified` with the text, link other parts with relative links (`[Music](music.md)`), and end it with the tag line `#schnipsle_manual`. Pictures go into `attachments/` as format.md §6 says, and example notes carry tags under `#schnipsle_manual` (such as `#schnipsle_manual/recipes`) and are listed under "Examples to try". A test in `crates/core/src/manual.rs` checks all of this.

[`versions.txt`](versions.txt) lists every version of each note the app has carried, so that **Help › Update the Manual** can tell a note nobody changed from one the user changed (ADR-0048 rule 8). When you change a note, the same test prints the line to add; never remove a line.
