# ADR-0066: Undo of edits made by controls

- Status: Proposed
- Date: 2026-12-21
- Deciders: Willi Kraml
- Related: F-01, N-06, ADR-0031, ADR-0041, ADR-0064, ADR-0065

## Context

Some edits in a note are made by a control rather than by typing:

- a picture, a PDF or another file inserted, dropped or pasted, and the Music menu's inserts;
- a task ticked by its checkbox;
- a song's transposition applied (ADR-0031 rule 4);
- a tag removed by its × under the note (ADR-0065 rule 6).

Each is one change in the editor's own history, so ⌘Z takes it back while the editor has the focus. But Edit › Undo in the Mac's menu bar, and shake to undo, the three-finger swipe and the keyboard's undo key on the iPhone and iPad, do not. They ask the web view, which keeps a list of what was typed only. The editor hears of them only when that list has an entry, and then undoes its own last change, which can be a different one. So after a tag is removed with a click, Edit › Undo does nothing; and on an iPhone without a keyboard such an edit cannot be undone at all, except from the note's history.

## Decision

**On the Mac, Edit › Undo and Edit › Redo are the app's own items, which the page carries out. On the iPhone and iPad, an Undo button under the note takes back the last edit made by a control.**

1. **Mac menu.** Edit › Undo (⌘Z) and Edit › Redo (⇧⌘Z) are the app's own menu items, like New Note, in place of the standard ones. Cut, Copy, Paste and Select All stay standard.
2. **Where they go.** In the main window, the page decides:
   - in the note, among its tags under it, or where no text field has the focus while a note is open, the editor's history takes the step back or forward;
   - in another text field (the search, a dialog's field), the step goes to the web view as before, so its undo works as it always did.

   In any other window, such as the quick entry panel, the step goes to that window's web view, as before.
3. **⌘Z in the editor** keeps working as it does: the editor takes the key before the menu sees it.
4. **iPhone and iPad.** After an edit made by a control, on a screen without a pointer that can hover (`pointer: coarse`), the bar under the note shows **Undo**, as it does after a note is deleted. It takes back that edit through the editor's history and goes away; it also goes once the note is typed in or another note is opened. Shake to undo and the keyboard's undo key keep reaching the web view's list, which holds what was typed.
5. **Which edits count.** Every change the app makes to the note's text from a control, marked as such where it is made. Changes the app makes without the user (the front matter after a save, ADR-0011) are not undoable and do not show the button.

## Options considered

| Option | Pros | Cons |
| --- | --- | --- |
| The app's own Undo and Redo on the Mac, an Undo button on touch screens (chosen) | Menu and ⌘Z do the same; every edit can be undone on the iPhone | The menu items no longer turn grey when there is nothing to undo; one more button in the bar |
| Keep the standard items | No code | Edit › Undo misses edits made by controls, or undoes another one |
| Make the web view's list hold these edits, by letting it make them | Shake and the menu would work unchanged | The web view would edit the page behind the editor's back; fragile, and against how CodeMirror works |
| Undo and Redo buttons always in the bar on touch screens | Always there | Room in a small bar; typing can be undone by shaking already |
| Only the Mac menu | Smaller | The iPhone still cannot undo these edits |

## Consequences

- Positive:
  - Edit › Undo on the Mac takes back the same step as ⌘Z, also after a click on a control.
  - On the iPhone and iPad, inserting a picture, ticking a task or removing a tag can be undone at once.
- Negative:
  - Undo and Redo in the menu are always enabled. With nothing to undo, they do nothing.
  - On the iPhone, shake to undo still misses edits made by controls; the button is the way.
- Follow-up work:
  - `schnipsle-apple`: send undo or redo to the key window's first responder.
  - The menu items and their handling; the mark on edits made by controls; the button.
  - The manual's chapter on the keyboard and the places that say how to undo such an edit; the changelog.
