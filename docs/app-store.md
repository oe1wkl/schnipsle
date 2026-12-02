# App Store listing (draft)

Texts for the App Store Connect record of the iPhone and iPad app (ADR-0058). They are drafts for the owner to change. How to set up the record and upload builds: [`dev-setup.md`](dev-setup.md) §11.

## App information

| Field | Value |
| --- | --- |
| Name (30 characters) | Schnipsle |
| Subtitle (30) | Markdown notes, sorted by tags |
| Bundle ID | `cc.kraml.schnipsle` |
| SKU | `schnipsle` |
| Primary language | English (U.S.) |
| Category | Productivity (secondary: Music) |
| Content rights | No third-party content |
| Age rating | Answer "None" or "No" to every question, which gives 4+ |
| Price | Free |
| Privacy policy URL | <https://github.com/oe1wkl/schnipsle/blob/main/docs/privacy.md> |
| Support URL | <https://github.com/oe1wkl/schnipsle/issues> |
| Marketing URL | <https://github.com/oe1wkl/schnipsle> |
| Copyright | 2026 Willi Kraml |

If the name "Schnipsle" is taken in the store, use "Schnipsle Notes". The name under the icon stays "Schnipsle".

## App privacy

"Data Not Collected". The app has no account, no analytics and no tracking, and on the iPhone and iPad it makes no network connection. The privacy manifest in the app says the same (`PrivacyInfo.xcprivacy`).

## Promotional text (170)

Plain Markdown files, sorted by hashtags and saved searches instead of folders. With history, trash, music notation and export to PDF.

## Description (4000)

Schnipsle keeps every note as a plain Markdown file in a folder you choose, in iCloud Drive or on your device. Your notes stay readable without the app, and any sync service can sync them.

ORGANISED BY TAGS, NOT FOLDERS
Write #recipes in a note, and it shows in the "recipes" folder. Tags can be nested (#projects/garden), and a note can be in as many folders as it has tags. Save any search as a smart folder.

NOTHING GETS LOST
Every note keeps its earlier versions. Compare them and bring one back. Deleted notes stay in the trash, where you can still search them. Schnipsle never overwrites a note that was changed on another device in the meantime.

WRITE IN MARKDOWN
Headings, lists, checklists, tables, links and pictures, with formatting shown as you type.

MUSIC
Write scores in ABC notation and song sheets with chords. Schnipsle shows them as music, plays them, and transposes chords.

EXPORT
Export a note, or all notes of a tag, to PDF, HTML or OpenDocument, as separate files or as one book with a table of contents. Then share them or save them to Files.

PRIVATE
No account, no ads, no tracking. The app collects no data and makes no connection to the internet. The manual comes with the app, as notes you can try things on.

Also on the Mac. Open source (Apache 2.0).

## Keywords (100)

markdown,notes,tags,hashtags,plain text,notebook,journal,abc,chords,songbook,offline,icloud

## What's new

The version's section of `CHANGELOG.md`, shortened if needed (4000 characters).

## Screenshots

Needed: iPhone 6.9" (1320 × 2868 portrait) and iPad 13" (2064 × 2752 portrait), 3 to 10 each. Take them in the simulator, using only the manual's notes and the example notes (invented text, never a real vault):

1. The note list in the "Examples" tag folder.
2. A recipe note (Pancakes) open.
3. The Music note with a rendered score.
4. The tag tree with smart folders.
5. A note's history, comparing two versions.
6. The export dialog.

## Notes for App Review

> Schnipsle is a note editor that stores notes as Markdown files. No sign-in is needed.
>
> At the first start, the app creates a folder "Schnipsle" in iCloud Drive, or on the device if iCloud Drive is off, and puts the app's manual into it as notes. These notes show all features. Open "Getting started" in the list to begin.
>
> To try the folder picker, choose "Open Vault…" and pick any folder in Files.
>
> The app makes no network connections and collects no data.

## TestFlight

| Field | Value |
| --- | --- |
| Beta app description | Schnipsle beta: Markdown notes in plain files, sorted by hashtags. Please report problems with "Send Beta Feedback" or at github.com/oe1wkl/schnipsle/issues. |
| Feedback email | The owner's address (not in the repository) |
| What to test | "Everyday note-taking. Please check that no text is ever lost, especially when the same vault is open on two devices." |
