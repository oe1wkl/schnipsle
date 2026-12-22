# ADR-0068: Three columns on wide windows

- Status: Accepted
- Date: 2026-12-22
- Deciders: Willi Kraml
- Related: F-07, F-09, F-10, N-03, N-06, ADR-0003, ADR-0008, ADR-0018, ADR-0041

## Context

A window wider than 700 px has two columns today: on the left, one after another, the search field, the smart folders, the tags, the list's tools and the note list; on the right, the open note. Below 700 px (the iPhone) one of three views is shown at a time: the list, the tags or the note.

That works for a few hundred notes. After the owner imported a Yojimbo library (ADR-0067, about 1,260 notes and 169 tags, 2026-12-21), the left column became a long scroll: the tag tree takes up to 40 % of the window's height and scrolls inside itself, the smart folders above it take more, and the note list gets what is left. Choosing a folder and then looking through its notes means scrolling past the folders each time. The owner asked for three columns on the Mac, as Mail, Notes and most mail and note apps have: the folders on the left, the notes of the chosen one in the middle, the open note on the right.

The UI is one web page for every platform (ADR-0003), so the layout is decided by the window's width, not by the device; an iPad in landscape is as wide as a small Mac window.

## Decision

**A window at least 1,000 px wide shows three columns: the sidebar (smart folders and tags), the note list with the search field above it, and the open note. The sidebar can be hidden, and the columns' widths can be changed by dragging. Narrower windows keep today's layouts.**

1. **Three columns from 1,000 px.** At a width of at least 1,000 CSS px:
   - **Sidebar** (left): **All notes** at the top, then **Smart folders** and **Tags** (with the untagged notes, as today), each as long as it needs, the column scrolling as a whole (no 40 % limit for the tag tree), and the **Trash** at the bottom, which today is a button among the list's tools.
   - **Note list** (middle): the search field with **Save**, then the line that says which folder or search is shown, the list's tools (sort, export), then the notes. The list fills the column's height.
   - **Note** (right): as today.
2. **Between 701 and 999 px**, the two columns of today: the sidebar stacked above the note list, then the note. **Up to 700 px** (iPhone), one view at a time, as today. The breakpoints follow the window, so an iPad gets three columns in landscape and two in portrait, and a Mac window made narrow goes back to two.
3. **What a row of the list shows.** The title, and below it the date of the last change and the first words of the note's text after its title (about 100 characters, with Markdown marks and the tag line left out). A search or smart folder with words shows the snippet in place of the first words, as today. The note's path, shown today, goes into the row's tooltip. The first words come from the index (a column added to it, so the index is rebuilt once); no note file is read to show the list (ADR-0046). On the iPhone this is to be tried: if too few notes fit, the phone keeps a shorter row (the owner, 2026-12-22). A list sorted by creation date shows that date in place of the last change, or its order would look random; the tooltip has both dates (added 2026-12-22 with the sort order **Recently created**, asked for by the owner: renaming or merging a tag gives every note it changes a new `modified`, ADR-0040 rule 6). The date of the last change is the note's own `modified` (format.md §4), and the file's only if it has none: the file of an imported note is as new as the import (2026-12-22, found by the owner). Every list sorts by the date it shows. The snippet of a search follows the date in the same way. All notes, tag folders and untagged notes can be sorted by change and by creation, newest or oldest first, and by title. The sort menu is there for searches and smart folders too (added 2026-12-22, asked for by the owner): a search offers **Relevance**, its default, which shows the best 200 notes, and by change or creation, each newest or oldest first, or by title, which show all it finds; the choice lasts until the app quits. A smart folder offers the orders of format.md §9, and choosing one changes the folder in the vault, as its form does. Relevance for smart folders would be a new value in the format and is left out.
4. **Widths.** The two borders between the columns can be dragged, with a pointer or by touch (pointer events), and moved with ← and → when focused (as a separator, for VoiceOver). Each column has a smallest width (sidebar 180 px, list 240 px, note 360 px); a double click on a border puts its default back (sidebar 240 px, list 320 px). The widths are kept per device (in the page's storage, like the list's sort order), not in the vault.
5. **Hiding the sidebar.** **View › Hide Sidebar** (⌃⌘S, a new View menu on the Mac) and a button at the top of the note list hide and show the sidebar; the note list and the note get its width. In two columns the same item hides the folders above the list. Whether it is hidden is kept per device.
6. **Keyboard.** Tab goes from the sidebar to the list to the note, as the page's order is today. In the list, ↑ and ↓ move between notes and open the one reached, and Return moves into the note; in the sidebar, the arrow keys move in the trees as today (ADR-0041). ⌥⌘1, ⌥⌘2 and ⌥⌘3 put the focus in the sidebar, the list and the note.
7. **Nothing else changes.** The same choices, menus and dialogs in every layout; the phone's views as they are. No change to the vault's format; the index's new column is a cache (ADR-0009).

## Options considered

| Option | Pros | Cons |
| --- | --- | --- |
| Three columns from 1,000 px, two below, the sidebar can be hidden (chosen) | Folders and notes side by side where there is room; works the same on a Mac and an iPad; small windows keep what works today | Three layouts to keep working; the index grows by a column |
| Three columns at every width above 700 px | One layout fewer | At 701–999 px the note gets too little width (about 300 px) |
| Keep two columns, but let the folders above the list be folded and resized | Least work | The folders and the notes still share one column; scrolling past folders stays |
| The sidebar as an overlay that slides in, never a column | Full width for the list and the note | One more click for every folder; unlike Mail and Notes on the Mac |
| Rows of title and date only, no first words | No index change | Hard to tell notes with similar titles apart, as the imported ones often are |
| Native split views (AppKit, UIKit) around three web views | Platform look and behaviour | Three pages to keep in step; against ADR-0003's single UI |

## Consequences

- Positive:
  - With many notes, a folder and its notes are seen at once, and the list is as tall as the window.
  - The iPad in landscape gets the layout of the Mac.
  - The first words of each note make similar titles easy to tell apart.
- Negative:
  - Three layouts (one, two and three columns) to test; the screenshots and the manual need updating.
  - The index needs a new column and a rebuild after the update (a few seconds for 1,000 notes on the Mac).
  - The list's rows grow from two lines to three, so fewer fit on the iPhone; the phone could keep two lines if that matters.
- Follow-up work:
  - `schnipsle-core`: the first words of a note in the index (schema bump) and in `NoteEntry`.
  - UI: the layout in `ui/src/styles.css` and `ui/index.html`, the borders, the View menu (Mac) and the sidebar button, the keyboard moves, the strings.
  - The manual: the window's parts in "Getting started" and "Tags and smart folders"; "Keyboard" for the new keys.
  - Try it on the Mac (narrow and wide windows), on the iPad in both orientations, and with VoiceOver.
