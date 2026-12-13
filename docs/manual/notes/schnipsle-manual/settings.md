---
id: 01M8EAJZW0JJPMEYKV1014546V
created: 2026-11-27T23:00:00+01:00
modified: 2026-12-12T18:00:00+01:00
---

# Settings

**Settings…** (⌘,) in the Schnipsle menu on the Mac, or ⚙︎ at the top on the iPhone, opens the settings. Schnipsle needs few of them: most of what you see is decided by what you write.

## This vault

These settings are kept in the vault, so they apply on every device that opens it, and each vault has its own.

**Earlier versions of a note.** How long the [history](history-and-trash.md) keeps versions: every version for 7 days, then one a day until 90 days, then one a week. Change the two numbers to keep more or fewer. If the new numbers would remove versions, Schnipsle says how many, of how many notes, and asks: **Remove them** removes them at once, on every device; **Keep them** leaves the numbers as they were.

**Chord names in song sheets.** **English: B and B♭** or **German: H and B**, for the chord names in [song sheets](music.md). A song sheet can still say otherwise for itself.

**Tag of captured notes.** The tag that notes made from the clipboard or from files get, `inbox` unless you type another, with or without its `#` ([Quick capture](quick-capture.md)). Leave it empty for none.

A vault that is open read-only shows its settings but cannot change them.

## This Mac

These settings are saved on this Mac only.

**Pandoc, for Word and EPUB.** Shows the Pandoc that [Export](export.md) uses for Word and EPUB, and its version, or that none was found. **Choose Program…** picks another one, for example a newer version you installed elsewhere; **Find It Automatically** goes back to looking for it. A Pandoc that does not run is named, and Word and EPUB are then not offered.

**Check for updates once a day.** When this is on, Schnipsle asks GitHub, a little after it starts and at most once a day, whether a newer version exists, and sends nothing else. If there is one, a bar at the top says so; **Show** tells you what is new. **Check for Updates…** in the Schnipsle menu asks at once, whether this is on or not. Schnipsle installs a new version only when you click **Install**, checks that it was signed by the project, and restarts only when you click **Restart Now**, after saving the open note. Without an internet connection, the check says nothing.

**Quick Entry shortcut.** A shortcut that opens the [quick entry panel](quick-capture.md) from any app while Schnipsle runs. Click the field and type the keys: Control (⌃) or Option (⌥), with any of Shift (⇧) and Command (⌘), and one more key, for example ⌃⌥Space. **Esc** leaves the shortcut as it was, and **Remove** takes it away. A shortcut that another app or the system uses already is refused. There is none until you choose one.

## Manual

**Open the manual** opens the title page of this manual, [Schnipsle manual](schnipsle-manual.md), as **Help › Manual** does on the Mac. In a vault without the manual, Schnipsle offers to add it: its notes go into the folder `schnipsle-manual`, and your own notes stay as they are. Notes of the manual you deleted are in the trash and are not added again.

**Update the manual**, or **Help › Update the Manual…** on the Mac, brings the manual's notes in this vault up to the version that came with this Schnipsle. When a new version of Schnipsle has a newer manual, it offers this once. Before it changes anything, it says what it will do:

- A note of the manual you have not changed is replaced. Its old text stays in its [history](history-and-trash.md).
- A note you changed stays as it is. The new text is put beside it as another version: the list shows the note twice, under the same title. Open either of the two, and Schnipsle shows the other one as another version, as it does for a copy made by iCloud ([Sync with iCloud](sync-with-icloud.md)): **Keep this version** keeps the text you see, **Use other version** takes the other one. The note stays in its own file, which links lead to, and the text you did not choose goes into its history. **Keep both as separate notes** keeps both; the new text is then a note of its own, which later updates leave alone. If the manual's text for the note has not changed since the version you changed, nothing is put beside it.
- Notes that are missing are added. Notes in the trash stay there.

Afterwards Schnipsle lists what it did; **Show the notes** names each one. A pinned note stays pinned.

## Diagnostics

How long Schnipsle's steps took since it started, such as opening the vault, a search or opening a note, and how much memory it uses. It helps when Schnipsle seems slow. **Playing scores** lists each time a score was played, and why one gave no sound, if it did not. The numbers are kept in memory only: nothing is saved or sent. **Copy** copies them as text, for example to send them with a question about Schnipsle.

## In the vault's file

The vault's settings are in `.notesapp/settings.yaml`, a text file you can also edit by hand:

```yaml
history_keep_all_days: 7
history_keep_daily_days: 90
chord_notation: german
capture_tag: Eingang
```

Schnipsle changes only the lines it sets, so comments and lines it does not know stay. A value it cannot read counts as the default, and Settings says so.

#schnipsle_manual
