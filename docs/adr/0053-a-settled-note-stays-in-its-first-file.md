# ADR-0053: A settled note stays in its first file, and the manual update ignores `modified`

- Status: Accepted
- Date: 2026-11-29
- Deciders: Willi Kraml
- Related: F-14, ADR-0006, ADR-0042, ADR-0048, format.md §4

## Context

On 2026-11-29 Help › Update the Manual was tried on an iPhone vault that held the first manual. Notes whose text was not a listed version were kept, with the new text beside them as a copy with the same `id` (ADR-0048 rule 8). Settling those copies went wrong in two ways:

1. **Which file keeps the note.** A note and its copy appear in the list under the same title, the copy first, since it was saved last. The iPhone shows no file names. Opened at the copy, "this version" and "the other version" are swapped. Whatever was chosen, the note was written into the file that was open and the other file removed, so the note ended up in `getting-started-2.md`. Links of other notes lead to `getting-started.md`: the title page's link to Getting started led nowhere, and a book export left the part out.
2. **What counts as the new text.** Settling a version stamps a new `modified` (format.md §4). A note settled to the manual's new text then differed from it in that line only. Asked again, the update took it for the user's text and put another copy beside it.

## Decision

**The note stays in the file of the note and its copies created first, whichever of them was opened, and the manual update compares texts without `modified`.**

1. **Settling a conflict** (Keep this version, Use other version): the chosen text is written into the file, among the open one and its copies with the same `id`, that was created first: by the front matter's `created`, then by when the file was created on this file system, then by the shorter path, since a copy's name has a number added. The other files go, as the copies did before, after every text not chosen is in the note's history (ADR-0042). The app then shows the note at that file.
2. **Keep both as separate notes** is unchanged: the later one gets a new `id` (format.md §4), now by the same order.
3. **The manual update** (ADR-0048 rule 8) takes a note, a copy beside it or a version in its history to be the manual's new text when it is that text but for `modified` and `pinned`. Only the comparison with the listed earlier versions stays by hash of the whole file, since only their hashes are listed.
4. **The manual** says in Settings and Sync with iCloud that either of the two can be opened, that the note stays under its name, and that a note kept as a separate note is the user's and is left alone by later updates.

## Options considered

| Option | Pros | Cons |
| --- | --- | --- |
| The first file keeps the note (chosen) | Links stay valid; the same result whichever of the two is opened; the order Keep both already uses | Opened at the copy, the app moves to another file |
| The open file keeps the note (as before) | Nothing moves while the note is open | The result depends on which of two equal titles was tapped; links break |
| The file named like the title keeps the note | The name matches the title | A renamed title or a taken name has no such file; iCloud's copies are named differently |
| Show only one entry per `id` in the list | No choice between equal titles | Hides a file that is there; the copy is a note the user may want to read first |
| Compare without `modified` (chosen) | A note settled to the new text counts as current | Two texts differing only in `modified` count as the same, which is what they are |

## Consequences

- Positive: settling versions keeps the note where links lead, on the iPhone as on the Mac, for iCloud's copies as for the manual's.
- Positive: an update asked again after settling finds nothing left to do.
- Negative: an earlier version of the manual whose `modified` was changed by settling is no longer recognised as the manual's, and is kept as the user's; only hashes of earlier versions are listed.
- Follow-up work: none.
