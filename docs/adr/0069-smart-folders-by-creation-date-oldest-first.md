# ADR-0069: Smart folders by creation date, oldest first

- Status: Accepted
- Date: 2026-12-22
- Deciders: Willi Kraml
- Related: F-09, ADR-0018, ADR-0067, ADR-0068, format.md §9

## Context

A smart folder's order is kept in the vault, in `sort` of `.notesapp/smart-folders.yaml` (format.md §9): `modified-desc`, `modified-asc`, `created-desc` or `title-asc`. By change, both directions exist; by creation, only newest first. With an imported library whose notes go back to 2009 (ADR-0067), the owner asked for oldest first by creation too (2026-12-22).

## Decision

**`sort` gets a fifth value, `created-asc`: least recently created first. The format's number stays 1.**

1. **Older versions** of Schnipsle do not know the value. By format.md §9 rule 3 they show such a folder as `modified-desc` and keep the value as written, so nothing is lost and no new `format` is needed.
2. **The other lists** (all notes, tag folders, untagged notes, searches) get the same orders by change and by creation, newest or oldest first. They are kept per device or until the app quits (ADR-0068 rule 3), not in the vault.
3. **Pinned notes** come first in both directions, as in every order.

## Options considered

| Option | Pros | Cons |
| --- | --- | --- |
| A new value `created-asc` (chosen) | Follows `modified-asc`; readers from before cope by a rule the format has | A folder looks different on a device not yet updated |
| A separate key for the direction (`reverse: true`) | Works for every order, title too | Two keys for one thing; `modified-asc` exists already; older readers would show the wrong direction without a sign |
| Not in smart folders, only in the other lists | No format change | The same menu would offer different orders depending on what the list shows |

## Consequences

- Positive: the oldest notes of a folder are at the top with one choice; the same orders everywhere.
- Negative: until every device has the new version, the folder is sorted by change on the others.
- Follow-up work: none; format.md §9 and the fixture `9-smart-folders` have the value.
