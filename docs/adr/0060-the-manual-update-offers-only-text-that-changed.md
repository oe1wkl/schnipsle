# ADR-0060: The manual update offers a changed note only text that changed

- Status: Proposed
- Date: 2026-12-05
- Deciders: Willi Kraml
- Related: F-14, ADR-0011, ADR-0042, ADR-0048, ADR-0053, format.md §4, §7

## Context

On 2026-12-05 Help › Update the Manual ran in a dev build on a vault where the owner had changed two example notes: a box ticked in `example-packing-list.md`, a line added to `example-pancakes.md`. The manual's text of both notes is the same in the old and the new version of the app. Still the update wrote `example-packing-list-2.md` and `example-pancakes-2.md` beside them, copies with the same `id`, which the app shows as another version to choose from (ADR-0048 rule 8). Their text was the one the owner had started from.

The update keeps a note whose text is not a listed version, and writes the new text beside it, unless the note's history holds the new text, so the user changed this version. But the history (ADR-0011) does not hold the text a note started from: the editor stores the note as saved after a pause in typing, the user's text. The update stores the text it replaces, and the editor the text another device replaced; the new text written then is not stored. So the check failed for every note the user changed after the app had added it, or after an update had replaced it.

`docs/manual/versions.txt` lists every version of each note the app has carried, by `id`. Most notes, the four example notes among them, are listed in one version. Every beta tester who tried the example notes would get such copies at the next update.

## Decision

**A note the user changed gets the new text beside it only if the manual's text for it may have changed since the version the user changed.** The update keeps it, with no copy, and reports it as kept, when:

1. the list of versions has this version of the note and no other: every version of the app carried this text, so the user's note started from it; or
2. the note's history holds this version's text, as before (ADR-0053: but for `modified` and `pinned`).

Otherwise the new text is written beside it as ADR-0048 rule 8 says. For a note listed in several versions, the vault does not record which of them the user changed. The update then still offers the new text, also when the user changed this very version.

## Options considered

| Option | Pros | Cons |
| --- | --- | --- |
| A: one listed version, or this version in the history (chosen) | Right for every note listed in one version, today all example notes; no change to the vault format; old vaults are covered | A note listed in several versions, changed from this one, still gets a needless copy, whose text is the one the user started from |
| B: kept unless the history holds an earlier listed version | Covers more notes listed in several versions | Wrong in the common case: a note the app added, which the user changed, holds only the user's saves; its new text would never be offered |
| C: record in each manual note, or in `.notesapp/`, which version it started from | Exact for every note | A change to the vault format (format.md, an ADR, fixtures); every manual note changes once; old vaults lack it |
| D: store the new text in the history when the update adds or replaces a note | No format change | History thinning (ADR-0011) removes it after 7 days if the user saves the same day; one more version in every note's history; old vaults lack it |

## Consequences

- Positive: a changed note whose manual text has not changed gets no copy. Vaults from the 0.9 betas are covered for every note listed in one version.
- Negative: `getting-started.md`, `settings.md`, `export.md`, `keyboard.md`, `sync-with-icloud.md`, `tags-and-smart-folders.md` and the book note are listed in several versions. A user who changed one of them from its current text still gets a needless copy beside it. Keeping their own text puts the copy's text into the history, and later updates with that text keep the note, as long as history thinning leaves that version.
- Follow-up work: option C if such copies of notes listed in several versions turn out to bother users.
- Implemented on 2026-12-05: `Manual::never_changed` (`schnipsle-core::manual`) and its use in `schnipsle-core::manual_update`; the report says that the manual has no new text for a kept note; the manual's Settings page says so too.
