# Two notes with one `id` in one run (format.md §12.4 rule 5)

A vault after an archive import that wrote two notes with the `id` `…Z`: the archive held two files with it, so the second became a copy beside the first (§13.3 rules 2.6 and 3). Since then `notes/sked.md` was deleted for good, and the copy `notes/sked-2.md` was moved to the trash. `notes/logbook.md` is not part of the run.

Undoing run `01KC1RN0000000000000000001` goes through its entries in reverse:

| Entry             | Undo                                                                                                               |
| ----------------- | ------------------------------------------------------------------------------------------------------------------ |
| `notes/sked-2.md` | in the trash already (rule 3): the trashed note's `original_path` is the entry's `path`                            |
| `notes/sked.md`   | missing (rules 3 and 5): the note in the trash with its `id` came from `notes/sked-2.md`, the other entry's `path` |

With the copy restored first, so that the undo itself moves it to the trash, the second entry is still missing. `crates/import/tests/undo.rs` checks both.
