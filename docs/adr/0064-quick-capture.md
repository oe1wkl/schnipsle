# ADR-0064: Quick capture: one core function, several ways in, an inbox tag

- Status: Accepted
- Date: 2026-12-12
- Deciders: Willi Kraml
- Related: F-21, F-25, ADR-0008, ADR-0039, ADR-0042, ADR-0043, ADR-0062, ADR-0063, format.md §3, §5.2, §5.3, §6, §7, §10

## Context

The owner wants to make a note quickly from the clipboard, from a file in the Finder or from a web page, without first going through the app (F-25, asked for on 2026-12-05). Yojimbo does this with its Quick Input panel, its Drop Dock, a Services menu item and bookmarklets, and Schnipsle has to take that over before Yojimbo is retired. `docs/design/next-features.md` §7 analysed it; the owner put it in M8, after Documents, since captured files become document notes.

What exists:

- New Note (⌘N) makes an empty note in `notes/`, named after its title (format.md §3).
- Pictures and PDFs can be pasted or dropped into a note; they are stored as attachments (format.md §6) and shown with the image syntax (ADR-0062). A PDF's text is read and searched (ADR-0063).
- Imports put tags the user adds on a final tag line (format.md §12.1 rule 5, ADR-0043).
- The app has no handling of files opened with it, no URL scheme, no global shortcut, no Services and no share extension.

Some of the ways in take content from other programs, and one of them, a link, can be opened by any web page. Captured text must never be lost on the way (ADR-0042, format.md §10).

## Decision

**Every way in collects a title, text, a URL, files and tags, and hands them to one core function, `Vault::capture`, which writes an ordinary note with an inbox tag. The ways in come one after another: the clipboard and files given to the app, a quick entry panel, Services, a `schnipsle://new` link, and last a share extension.**

1. **One core function.** `Vault::capture` in `schnipsle-core` takes an optional title, text, URL, files (name, bytes and date) and tags, and writes one note:
   - in `notes/`, named after its title (format.md §3), as New Note does;
   - with `id`, `created` and `modified` as any new note; a captured note is an ordinary note, with no `source` and no other mark;
   - its body, in this order, each part only if given: `# Title` on the first line when the title comes from outside the text (the panel's title field, a file's name, a link's `title`); the URL as `<https://…>` on a line of its own; the text; one line per file, linked as when it is added to a note (a PDF or a picture shown with `![name](…)`, any other file with `[name](…)`); and the final tag line.
   - Without a title, the note's title is its first line (format.md §5.2): the first line of the text, or the URL if there is no text.
2. **The inbox tag.** Every captured note gets a tag that marks it as not yet sorted, `#inbox` unless the vault sets another. It goes first on the final tag line, before the tags the user gave, after an empty line, as for imports: a tag the text already carries is not repeated (format.md §12.1 rule 5). Tags the user gives must each be a tag by format.md §5.3; others are refused before anything is written, with a message (ADR-0043).
   - The tag is a setting of the vault, `capture_tag` in `.notesapp/settings.yaml` (ADR-0039), so it is the same on every device: `capture_tag: Eingang`. It is written without `#`. An empty value (`capture_tag: ""`) means no inbox tag; a value that is not a tag means the default. Settings shows it under "This vault".
   - The panel (rule 6) shows the inbox tag in its tags field, where it can be removed for one note.
3. **Notes made from files.** A file given to the app on its own (dropped on its Dock icon or its note list, opened with it, copied in the Finder, sent by Services or the share extension) becomes a note of its own, a document note (a file dropped into an open note is still added to that note, as now):
   - its title is the file's name without its extension;
   - `created` is the file's creation date (its modification date if the system gives none) when that is earlier than now, so an archive of scans sorts by when the papers were made; `modified` is now;
   - a Markdown or text file (`.md`, `.markdown`, `.txt`) becomes a note with its text instead of an attachment, with line endings made LF and NFC, as an import does (format.md §12.1 rule 3); a heading or first line in it gives the title, else the file's name;
   - a folder is not taken; the notice names it.
   - The Dock icon takes a drop only of the kinds of files the app declares, so the app declares every file (`public.data`), with the rank "Alternate": Schnipsle then takes any file but never becomes the default app for one. If Schnipsle is not running, the drop starts it and the note is made once the vault is open.
   - More than ten files at once are not written before the user agrees ("Make 37 notes?"), so a slip of the mouse does not fill the vault.
   - A file whose content is already an attachment still gets a note of its own (the attachment is stored once, format.md §6); the notice names the notes that already link to it.
   - Adding many documents with a dry run and undo (F-21, `next-features.md` §5.3) stays a separate item; it makes each note with the same function.
4. **Order of writing, and nothing lost.** The attachments are stored first, then the note, which is written atomically and never over an existing file (format.md §10). If the note cannot be written, nothing captured is lost: the panel keeps its content with the message (ADR-0042); the share extension's inbox keeps its entry (rule 9); the clipboard, the files and the selection that Services sent are still where they came from, and the message says the note was not written. Attachments already stored stay; they are stored once, so a second try adds nothing. A read-only vault takes no capture and says so.
5. **New Note from Clipboard** (Mac: File › New Note from Clipboard, ⌃⌘V; the iPhone: an item in the New Note menu). It takes what the clipboard holds, in this order: files copied in the Finder (one note each, rule 3); else pictures and the text and URL that came with them, in one note; else a URL with the title the copying app gave it (Safari gives the page's title); else plain text. Converting HTML from the clipboard to Markdown, as the HTML import does, can come later. The note opens in the main window, as a new note does; for several files, the first opens and a notice says how many were made. On the iPhone the system asks before the app reads the clipboard; that is its rule, not the app's.
6. **The quick entry panel** (Mac). A small window over every other app, with a title, text, tags and a place to drop files. Save (⌘Return) writes the note and closes the panel; the main window stays as it is.
   - It opens with a global shortcut, a setting of this Mac (ADR-0039) because shortcuts clash differently on each Mac. There is none until the user picks one in Settings; the panel also opens from File › Quick Entry… and the Dock icon's menu. The shortcut works while Schnipsle runs, with or without a window.
   - Closing the panel without saving keeps what it holds, on this Mac, for the next time it opens; only Discard empties it. Quitting the app keeps it too.
   - `tauri-plugin-global-shortcut` (MIT or Apache-2.0).
7. **Services** (Mac). "New Schnipsle Note" in the Services menu of every app, for selected text, and in the Finder's Quick Actions, for selected files. It writes at once, without the panel: text becomes one note, files one note each (rule 3). A notice says what was made, with a button to open it. Declared with `NSServices` in `Info.macos.plist`, with a service provider in `schnipsle-apple`.
8. **The `schnipsle://new` link** (Mac and iPhone). It takes `title`, `text`, `url` and `tags` (separated by spaces or commas, with or without `#`); other parameters are ignored. It serves bookmarklets in any browser, and Shortcuts, Alfred or Raycast.
   - Any web page can open such a link, so it never writes a note on its own: it opens the panel filled in (on the iPhone, the same form as a sheet), and only the user's Save writes.
   - It never takes files or paths: a web page must not be able to attach a file from the user's disk.
   - If the panel already holds unsaved content, a link does not replace it; a notice says the link was not taken.
   - `tauri-plugin-deep-link` (MIT or Apache-2.0).
9. **The share extension** (iPhone, later the Mac). "Schnipsle" in the share sheet of Safari, Files, Photos and other apps. The extension runs apart from the app, with a tight memory limit, and does not hold the app's access to the vault folder; writing there from it would also bypass the app's index and file coordination. So it does not write to the vault:
   - It writes each share as one entry in an inbox folder of the app's app group: a folder with `capture.json` (title, text, URL, tags) and the shared files, written under a temporary name and renamed when complete.
   - The app files each complete entry into the vault with `Vault::capture` when it starts and whenever it becomes active, in the order they came. It deletes an entry only after its note is written. An entry that cannot be filed stays and is tried again; the app says why.
   - The inbox folder is the app's own and never part of the vault, so the vault format does not change.
10. **Security.** Content from other programs is stored as text and files and never run. A capture fetches nothing from the network: a URL is written as a link, and pictures referenced by a web page are not downloaded. Only the user's Save writes what a link brought.
11. **The format stays 1.** A captured note is an ordinary note. The only addition is the vault setting `capture_tag` (format.md §7, revision 0.24). The example in `tests/fixtures/format/7-settings/settings.yaml` sets it.
12. **Order of work.** (1) `Vault::capture`, the inbox tag, New Note from Clipboard and files given to the app; (2) the quick entry panel and its shortcut; (3) Services; (4) the link; (5) the share extension, which needs an extension target in the hand-patched Xcode project (`docs/dev-setup.md` §6), an app group, and App Store review. Each step is a release of its own, with its section in the manual.

## Options considered

| Option | Pros | Cons |
| --- | --- | --- |
| One core function behind every way in (chosen) | One set of rules for titles, tags, files and safety; tested once in the core; each way in stays small | Ways in that could do more (a web clipper that tidies a page) are limited to what the function takes |
| Each way in writes notes its own way | Each can fit its source closely | Different titles, tags and safety rules per way in; the same bugs fixed several times |
| No inbox tag; captured notes are only "recent" | Nothing added to notes | Captured notes are not told apart from others once a few days have passed; no smart folder can list what is left to sort |
| The inbox tag as a setting of each device | Each device could differ | The same vault would sort captures differently by device; a tag is a property of the vault's notes, so its name belongs with the vault |
| A link that writes at once | One step less for bookmarklets | Any web page could write notes into the vault, as often as it likes |
| The share extension writing straight into the vault | Notes appear without opening the app | The extension does not hold the vault's access, runs with little memory, and would write behind the app's index and coordination |
| `created` of a document note as now | Plain: when the note was made | An archive of scanned papers would sort by the day it was dropped in, not by the papers' own dates; `next-features.md` §5.3 proposed the file's date |

## Consequences

- Positive:
  - Yojimbo's quick input is covered: the clipboard, files, a panel, Services and bookmarklets, and on the iPhone the share sheet.
  - Every captured note carries the inbox tag, so a smart folder or the tag list shows what is left to sort.
  - Captured notes are ordinary notes: search, export, the archive and other tools need nothing new.
- Negative:
  - A global shortcut, a URL scheme, Services and an extension each add something to keep working with every macOS and iOS release; the extension also adds an Xcode target to the hand-patched project.
  - A link always needs the user's Save, one step more than Yojimbo's bookmarklet.
  - The share extension's captures reach the vault only when the app runs next.
  - A document note's `created` is the file's date, not the day the note was made; sorting by created puts it among notes of that time.
- Follow-up work:
  - Core: `Vault::capture` with rules 1 to 4, the `capture_tag` setting with its default and validation, and tests for titles, tags, files, document notes and failure.
  - `src-tauri`: New Note from Clipboard, files dropped on the Dock icon or the note list, or opened with the app (`RunEvent::Opened`; the document type `public.data` with the rank "Alternate" in `Info.macos.plist`), the panel window and its shortcut, Services, the link, the share extension's inbox.
  - UI: the panel, the notices, the setting under "This vault", the shortcut under "This Mac".
  - The manual: a chapter on quick capture, growing with each step; the changelog.

## Amendments

- 2026-12-12: On the Mac the quick entry panel (rule 6) is a non-activating `NSPanel`, made from the Tauri window with `tauri-nspanel`: floating, on every Space and over apps in full screen. Since macOS 10.14 an ordinary window of an app with a Dock icon cannot show over another app's full screen; a panel that does not activate its app can. The panel takes the keyboard without bringing Schnipsle to the front, so the app the user is in stays in front and gets the keyboard back when the panel closes. Making the window a panel changes its class at run time and uses one private AppKit call (`_setPreventsActivation:`), which the Developer ID build allows (ADR-0036); the library skips the call if macOS no longer has it. Hiding the Dock icon while the panel is open (Electron's way) was rejected: the icon would vanish and come back each time.
- 2026-12-13, after the owner tried Services (rule 7) on the Mac:
  - Rule 7: the note a service makes opens in the main window, which comes to the front, as with New Note from Clipboard and files dropped on the Dock icon; the note that was open is saved first. A notice with an Open button that left the open note as it was proved confusing: Schnipsle came to the front showing another note.
  - Rule 7: the service also takes a link (a note with the address, titled as the app names it). A service for pictures was tried and dropped: neither Safari nor Preview offers pictures to Services. A picture copied in any app goes into the quick entry panel with ⌘V instead (rule 6: the panel takes pasted pictures and files as it takes dropped ones), or becomes a note with New Note from Clipboard (rule 5). For text it also asks for the web archive that WebKit apps such as Safari make of a selection; the address of its main resource, if `http` or `https`, becomes the note's URL. New Note from Clipboard reads the clipboard the same way, so text copied in Safari keeps its page too. Chrome and Firefox send text only; for them, and for a page's title, the `schnipsle://new` bookmarklet (rule 8) is the way. In the Finder the service is listed in the files' context menu with the other apps' services, not under Quick Actions.
  - Rule 1: text without a title whose first line is longer than 60 characters gets a short title, written as `# Title` above the whole text: its first sentence, if that fits and has at least two words, else its first words and "…". A first line that is a heading stays the title. A text file given to the app on its own whose first line is that long is titled after the file (rule 3).
- 2026-12-14, when the link (rule 8) was built:
  - The link is taken without `tauri-plugin-deep-link`. On the Mac the scheme `schnipsle` is declared with `CFBundleURLTypes` in `Info.macos.plist`, and the app gets the link in `RunEvent::Opened`, as it gets files given to it (rule 3); tao hands links over the same way on the iPhone. On Apple platforms the plugin does nothing more than that, so it would only add a dependency; Linux and Windows, which pass a link on the command line, may need it later.
  - The panel has a line for the link's address, under the title, shown only when it holds one; Save passes it to `Vault::capture` as the URL (rule 1). The panel's draft keeps it with the rest.
  - macOS brings an app to the front when it opens a link to it, before the link arrives, so Schnipsle's main window would stay in front after Save. When Schnipsle became active within three seconds of a link, closing the panel hands the front back to the app that was active before (`schnipsle_apple::give_front_back`, which follows the active app through `NSWorkspace`'s notifications and uses `yieldActivationToApplication:`), as the panel does when its shortcut opens it (rule 6).
  - The iPhone's form comes later, with New Note from Clipboard on the iPhone (rule 5); until then the link works on the Mac only.
  - The manual gives a bookmarklet that opens the link with the page's title, its address and the selected text.
- 2026-12-19, when the iPhone's form was built:
  - The sheet (rule 8) lies over the app's main page, as no app can open a window over others on the iPhone and iPad. Its form is the Mac panel's, with the same code for the draft, the files and Save. It also opens from New's menu, as **Quick Entry…**, because closing it keeps what it holds, as on the Mac (rule 6), and that needs a way back to it without a link.
  - The scheme is declared with `CFBundleURLTypes` in `Info.ios.plist` and taken in `RunEvent::Opened`, as on the Mac, without the deep-link plugin. A link that starts the app waits until the vault is open. On both, a link waits until the form has kept what it brought, or refused it, so a page loaded anew in between does not lose it; a sheet that was open then opens again.
  - After Save the sheet closes and the app stays in front: iOS lets no app hand the front back. Its own button at the top left of the screen leads back to the app the link came from.
- 2026-12-20, when the share extension (rule 9) was built, first for the iPhone and iPad, then for the Mac:
  - **The form.** The share sheet opens a small form with the title, the text, the files' names and a field for tags (decided by the owner; saving at once without a form was the alternative). Only its Save leaves an entry. The vault's inbox tag is not in the field, as the extension cannot read the vault; the app adds it when it files the entry. The form refuses a word that is not a tag. If one arrives all the same, the app keeps it in the note's text, so that the entry does not wait forever.
  - **Several files** shared on their own become a note each (rule 3). Shared with a title, a text or a web address, also one typed in the form, they go into one note with them. Save in the form is the user's agreement to more than ten files.
  - **The entry** is a folder `shared/<time in ms>-<id>/` in the app group `group.cc.kraml.schnipsle`: `capture.json` (`version` 1, `title`, `text`, `url`, `tags` as typed, `files` as paths in the folder) and the files, with their dates. It is written as `.tmp-<id>` and renamed when complete. `schnipsle_core::shared` reads it. An entry of another version, or a damaged one, stays.
  - **Filing.** The app files entries when a vault opens and when it comes to the front. The open note stays, and the list shows the new notes. Of an entry with several files, each is taken off it once its note is written; an entry that is done is renamed before it is removed. So an interruption makes at worst one note twice, and loses nothing. Temporary folders older than a day are removed.
  - **An entry that cannot be filed** is named in a banner above the list, with why, as the iPhone's list shows no status line.
  - **From Safari** the form gets the page's title, its address and the selected text, through a script that only reads the page (`SharePage.js`).
  - **On the iPhone and iPad** the extension is the target `SchnipsleShare` (`cc.kraml.schnipsle.share`) of the Xcode project, in Swift.
  - **On the Mac** it is made from the same Swift files, with a view controller of its own (`src-tauri/macos/SchnipsleShare`). The Tauri bundler makes the Mac app without Xcode, so `scripts/mac-share.sh` compiles the extension with `swiftc` and signs it; Tauri runs it before it bundles (`beforeBundleCommand`) and copies the result into `Contents/PlugIns` (`bundle.macOS.files`). An Xcode project only for the Mac's extension was rejected: one more generated project to keep, for a handful of files.
  - **The Mac's app group** is `F44LJ6Y4F9.cc.kraml.schnipsle`. A group named after the team needs no provisioning profile in an app signed with Developer ID, as one named `group.…` does. The extension runs in the sandbox, which macOS requires; the app stays outside it (ADR-0056).
  - An app signed without the group, as `pnpm tauri dev` makes it, leaves the folder alone, as macOS would otherwise ask the user whether it may read another app's data.
