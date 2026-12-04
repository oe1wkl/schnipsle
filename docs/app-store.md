# App Store listing (draft)

Texts for the App Store Connect record of the iPhone and iPad app (ADR-0058). They are drafts for the owner to change. How to set up the record and upload builds: [`dev-setup.md`](dev-setup.md) §11.

The sections follow the pages of App Store Connect. The pages under "General" (App Information, Pricing and Availability, App Privacy) and "TestFlight" are needed for the betas. The version page is needed only for the store, from 1.0.0 on (ADR-0056).

## New app

Asked once, when the app is added under Apps.

| Field | Value |
| --- | --- |
| Platform | iOS |
| Name | Schnipsle |
| Primary language | English (U.S.) |
| Bundle ID | `cc.kraml.schnipsle` |
| SKU | `schnipsle` |
| User access | Full access |

If the name "Schnipsle" is taken in the store, use "Schnipsle Notes". The name under the icon stays "Schnipsle".

## General › App Information

| Field | Value |
| --- | --- |
| Name (30 characters) | Schnipsle |
| Subtitle (30) | Markdown notes, sorted by tags |
| Category | Productivity (secondary: Music) |
| Content rights | No third-party content |
| Age rating | Answer "None" or "No" to every question, which gives 4+ |

## General › Pricing and Availability

| Field | Value |
| --- | --- |
| Price | Free (USD 0.00) |
| Availability | All countries or regions |

## General › App Privacy

| Field | Value |
| --- | --- |
| Privacy policy URL | <https://github.com/oe1wkl/schnipsle/blob/main/docs/privacy.md> |
| Data collection | "No, we do not collect data from this app", which shows as "Data Not Collected" |

The app has no account, no analytics and no tracking, and on the iPhone and iPad it makes no network connection. The privacy manifest in the app says the same (`PrivacyInfo.xcprivacy`).

## iOS App › the version page

The page of the version to submit, such as "1.0 Prepare for Submission". Save works without a build or screenshots; submitting needs both.

| Field | Value |
| --- | --- |
| Version | The release's version, `X.Y.Z` |
| Support URL | <https://github.com/oe1wkl/schnipsle/issues> |
| Marketing URL | <https://github.com/oe1wkl/schnipsle> |
| Copyright | 2026 Willi Kraml (the store adds the ©) |
| Build | The TestFlight build of the same version |
| Release | Manually release this version |

### Promotional text (170)

Plain Markdown files, sorted by hashtags and saved searches instead of folders. With history, trash, music notation and export to PDF.

### Description (4000)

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

### Keywords (100)

markdown,notes,tags,hashtags,plain text,notebook,journal,abc,chords,songbook,offline,icloud

### What's New in This Version

The version's section of `CHANGELOG.md`, shortened if needed (4000 characters). The first version in the store has no such field.

### Screenshots

Needed: iPhone 6.9" (1320 × 2868 portrait) and iPad 13" (2064 × 2752 portrait), 3 to 10 each. The simulators "iPhone 17 Pro Max" and "iPad Pro 13-inch (M5)" give exactly these sizes. Use only the manual's notes, never a real vault.

Before the shots:

1. Remove Schnipsle from the simulator if it was installed before, so the first start makes a new vault "Schnipsle" with the manual.
2. Set the simulator's language to English (Settings › General › Language & Region). Otherwise the iPad's status bar shows the date in another language.
3. Set the status bar: `xcrun simctl status_bar booted override --time 9:41 --batteryState charged --batteryLevel 100 --cellularBars 4 --wifiBars 3`.
4. Add a few smart folders with **New smart folder**. Suggestions: "Recipes and travel" (`#schnipsle_manual/recipes OR #schnipsle_manual/travel`), "Open tasks" (`has:task`) and "Changed this week" (`modified:7d`).
5. Make two small edits to "Example: Pancakes" so its history has versions to compare: "eight" to "ten" pancakes, then "20 minutes" to "30 minutes".
6. The header shows the vault's full path under its name, and in the simulator that path contains the Mac's user name. Until the header shows a short place instead, hide the line for the shots: add `#vault-hint { display: none; }` to `ui/src/styles.css` and do not commit it.

Take each shot with `xcrun simctl io booted screenshot <file>.png` (or ⌘S in Simulator). Check the size with `sips -g pixelWidth -g pixelHeight <file>.png`.

iPhone:

1. The note list (all notes, scrolled to the top).
2. "Example: Pancakes" open.
3. The Music note, scrolled to the engraved score "Kuckuck" with Play and Transpose.
4. The tag tree: the smart folders, then `#schnipsle_manual` opened to show its subtags.
5. Pancakes' History, the 20 → 30 version selected, **Compare** with the note now.
6. The export dialog of Pancakes.

iPad, where the list and the note show side by side:

1. The smart folder "Recipes and travel" selected, `#schnipsle_manual` opened, Pancakes in the note pane.
2. The Music note at the score.
3. Pancakes' History, comparing as on the iPhone.
4. The export dialog.

If `pnpm tauri ios dev` stops with "Xcode Simulator SDK … is not installed" because no simulator runtime matches the Xcode version, leave it running, since it serves the UI. Then build in Xcode, or with `xcodebuild -project src-tauri/gen/apple/schnipsle.xcodeproj -scheme schnipsle_iOS -configuration debug -destination 'id=<simulator id>' build`, against an installed runtime.

### App Review Information

Sign-in required: no. Contact: the owner's name, phone and email (not in the repository). Notes:

> Schnipsle is a note editor that stores notes as Markdown files. No sign-in is needed.
>
> At the first start, the app creates a folder "Schnipsle" in iCloud Drive, or on the device if iCloud Drive is off, and puts the app's manual into it as notes. These notes show all features. Open "Getting started" in the list to begin.
>
> To try the folder picker, choose "Open Vault…" and pick any folder in Files.
>
> The app makes no network connections and collects no data.

## TestFlight › Test Information

| Field | Value |
| --- | --- |
| Beta app description | Schnipsle beta: Markdown notes in plain files, sorted by hashtags. Please report problems with "Send Beta Feedback" or at github.com/oe1wkl/schnipsle/issues. |
| Feedback email | The owner's address (not in the repository) |
| Marketing URL | <https://github.com/oe1wkl/schnipsle> |
| Privacy policy URL | <https://github.com/oe1wkl/schnipsle/blob/main/docs/privacy.md> |
| Beta App Review information | The contact and the notes of "App Review Information" above |

"What to Test" belongs to each build. For the first one: "Everyday note-taking. Please check that no text is ever lost, especially when the same vault is open on two devices."
