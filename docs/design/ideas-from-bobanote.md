# Ideas from Bobanote

- Date: 2026-12-17
- Status: ideas, not planned. The small ones are in `docs/roadmap.md` under "Small additions" (taken by the owner on 2026-12-17); the others wait for the owner's decisions, listed in §4
- Source: Bobanote's website, <https://bobanote.de/>, read on 2026-12-17 (version 1.6.0.1)
- Related: F-12, ADR-0004, ADR-0007, ADR-0008, ADR-0011, ADR-0017, ADR-0039, ADR-0040, ADR-0055, ADR-0058, ADR-0061, ADR-0063, ADR-0064; `docs/design/next-features.md`

Bobanote is a closed-source note app that lives in the Mac menu bar (macOS 14 or later, in German and English; free for up to 10 notes, Pro €19.95 once). It has a formatted block editor that takes Markdown as typed, reminders, encrypted notes, writing statistics and Apple Intelligence features. Its site does not say how notes are stored; Markdown export is a Pro feature, so they are probably not plain Markdown files.

This note lists what Schnipsle might take from it, and what it leaves out on purpose. Sizes as in `next-features.md`: S takes days, M about a week, L more than a week.

## 1. Taken into the roadmap

Small, no format change, no ADR (roadmap, "Small additions"):

- Find and replace in a note (S)
- Tag suggestions while typing (S)
- Folding headings (S)
- An outline of the open note (S–M)
- Word count and reading time (S)

## 2. Ideas that need decisions

| §   | Idea                                                                              | Size                                    | What needs deciding                                     |
| --- | --------------------------------------------------------------------------------- | --------------------------------------- | ------------------------------------------------------- |
| 2.1 | Select several notes: add or remove a tag, trash, export or archive them together | S–M                                     | Removing tag text on the user's command (question 4)    |
| 2.2 | Notice boxes as GitHub alerts                                                     | M                                       | A format change; which forms (question 3)               |
| 2.3 | Note links (F-12) sooner                                                          | M                                       | Moving F-12 forward; an ADR for renamed notes           |
| 2.4 | Keep a version, and save a version now                                            | S–M                                     | A format change; an ADR extending ADR-0011 and ADR-0017 |
| 2.5 | Reminders                                                                         | M                                       | Apple Reminders or a key in the note (question 6)       |
| 2.6 | A menu bar item on the Mac                                                        | S (M with a mode without the Dock icon) | An amendment of ADR-0064 rule 6 (question 5)            |
| 2.7 | A scheduled archive that keeps the last N                                         | M                                       | A short ADR; a password for archives (question 2)       |
| 2.8 | Table commands and an insert menu                                                 | M                                       | A short ADR for a `/` key                               |
| 2.9 | Audio and video in notes, later voice memos                                       | M (L with recording)                    | A format change and an ADR                              |

### 2.1 Select several notes (S–M)

Quick capture fills `#inbox`, and sorting it note by note is slow. Notes selected in the list would take a tag, lose a tag (`#inbox` once sorted), go to the trash, or be exported or archived together. Bobanote lets you select several notes.

Changes to tags go the way of ADR-0040: a report of what changes first, a version of each note in the history, and undo. An added tag goes on the final tag line, as imports put it (ADR-0043). Removing a tag removes text the user wrote, which ADR-0040 turned down for merges: question 4.

### 2.2 Notice boxes as GitHub alerts (M)

Bobanote has info, tip and warning boxes; the manual would use them too. GitHub's alert syntax is plain Markdown, `> [!TIP]` on the first line of a quote: GitHub draws a box, other programs a quote. comrak 1.4.0 has an `alerts` option. Five fixed kinds (note, tip, important, warning, caution), coloured by the theme.

A format change: format.md §5.1, an ADR, fixtures, a widget in the live preview, and every export (CSS for HTML and PDF, a style for ODT and the DOCX reference file of ADR-0055). Whether Pandoc reads GFM alerts is still to check. Question 3 asks whether Obsidian's folding form (`> [!NOTE]-`) belongs too.

### 2.3 Note links sooner (F-12, M)

Bobanote's `[[` links, its subpages and "move a section into a subpage" show how much everyday work rests on links; in Schnipsle, F-12 is under "Later". Proposed: `[[` suggests titles, `[[Title]]` opens the note, a backlinks panel, and "Move the selection to a new note", which leaves a `[[link]]` behind. A tree of subpages is not proposed (§3).

format.md §5.4 already defines wiki links, so opening them changes no format; book notes (ADR-0049) build on links. F-12 needs an ADR, among other things for renamed notes, since §5.4 forbids rewriting a link without the user's confirmation.

### 2.4 Keep a version, and save a version now (S–M)

By default, after 7 days the history keeps one version per day, and after 90 days one per week (ADR-0017). A version that matters can be thinned away: one sent to someone, or the one before a big rewrite. In Bobanote, ⌥⌘S saves a version at once, kept until deleted.

The mark would live in the vault: beside the snapshot, or as a list in the note's history folder. Retention passes over marked versions, and archives keep the mark. A format change (format.md §7) with fixtures, and an ADR extending ADR-0011 and ADR-0017; no conflict, as §7 says snapshots are removed only by the retention policy or by the user.

### 2.5 Reminders (M)

Bobanote's headline feature. Notes about deadlines need them: bills and tax papers, which is what the Yojimbo documents will be. Two ways (question 6):

- **Through Apple Reminders** (recommended): "Remind me…" makes a reminder in Apple Reminders (EventKit) with the note's title and a link back, `schnipsle://open?id=<ULID>`. Reminders syncs it and rings on every device, even with Schnipsle not running, and the vault does not change. Apple only, which is acceptable as platform glue. A link that only opens a note needs an amendment of ADR-0064 rule 8 or an ADR of its own. A Reminders usage text, `docs/privacy.md` and the store's privacy answers change; the Mac app probably needs the calendars entitlement.
- **A `remind:` key in the front matter**: a format change, works on any platform, but every device rings at once, and only once the app has run there.

### 2.6 A menu bar item on the Mac (S)

The menu bar is what Bobanote is. A Schnipsle icon there would offer Quick Entry, New Note from Clipboard, the number of `#inbox` notes, and pinned and recent notes, even with the main window closed, and nobody would need to remember a shortcut. Tauri 2's tray icon does it (MIT or Apache-2.0).

ADR-0064 rule 6 lists the ways the panel opens, so one more is an amendment. A mode without the Dock icon goes further (question 5): it loses the Dock icon's drop target and menu (ADR-0064 rules 3 and 6).

### 2.7 A scheduled archive that keeps the last N (M)

An archive is a backup only if it is made regularly. Bobanote keeps 2 to 30 backups and moves older ones to the Trash. ADR-0061's follow-ups and `next-features.md` §3 already name a reminder of the last backup and a scheduled archive into a chosen folder.

On the Mac: every N days, a whole-vault archive into a chosen folder outside the vault; only the last N are kept, older ones go to the system Trash, never deleted outright. On the iPhone, a reminder only, as apps get little time in the background. A short ADR; question 2 asks about a password.

### 2.8 Table commands and an insert menu (M)

Markdown tables are tedious to type, on the iPhone most of all. Bobanote has table editing and a slash menu.

- Table commands: insert a table, add, delete or move a row or column, set the alignment. They write plain GFM, and only when the user asks: ADR-0007 does not let the editor rewrite Markdown by itself, so tables are never re-aligned on their own.
- An insert menu beside Insert and Music: heading, task, table, code block, notice box (§2.2), date, score template. It could also open with `/` at the start of an empty line, never in code; that key needs a short ADR.

### 2.9 Audio and video in notes, later voice memos (M, L)

Bobanote plays audio and video in notes, and records voice memos it can turn into text. The decisions of 2026-12-04 (`next-features.md`, decision 2) already keep the image syntax for audio and video; the web view's `<audio>` and `<video>` play files of the vault offline (M).

A voice memo recorded on the iPhone would be a capture (ADR-0064) with the recording attached. Its text, from Apple's speech recognition on the device, would be kept as a text file beside it, as ADR-0063 does for PDFs, so every device can search it (L). A format change (format.md §5.5, and §6 for the kinds of text files), an ADR and fixtures; the recording needs microphone and speech permissions.

### 2.10 Lower priority

- Tag suggestions by Apple Intelligence: on the device, but Apple only and needing macOS 26 or iOS 26, while Schnipsle supports iOS 16; they add little to the tag suggestions of §1.
- Reading comfort: a text width and a text size as settings of the device (ADR-0039), beside the reading-view fonts kept for later (S).
- A colour or symbol for smart folders and tags, as Bobanote's coloured categories: `smart-folders.yaml` keeps keys it does not know (format.md §9), tags would need a file in the vault (S, of little use).
- TextBundle export, for Bear or Ulysses (S; notes are Markdown already).

## 3. Left out on purpose

| Bobanote feature                                                              | Why not                                                                                                                                                                                                                                                                                                                                                        |
| ----------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Encrypted notes, a PIN or Touch ID, a locked app                              | Notes must stay readable without the app (ADR-0004, N-01). The search index (ADR-0009) and the history would hold the plain text or stop working. The key must reach every device, and a lost key loses the text. Encryption changes the export-compliance answer of ADR-0058. A lock in the app protects little while the files are plain on disk. Question 1 |
| Categories (folders) and trees of subpages                                    | ADR-0008 and the HLD sort by tags and smart folders, not folders; a tree of notes is a folder by another name. Book notes and links (§2.3) cover notes kept in an order                                                                                                                                                                                        |
| Underline, highlighter, own colours, picture size handles, fonts for headings | Markdown cannot write them; they would need raw HTML or syntax of Schnipsle's own (ADR-0004), and an editor that hides the Markdown (ADR-0007)                                                                                                                                                                                                                 |
| YouTube and Vimeo in notes                                                    | They load from other servers; the iPhone app makes no internet connection (`docs/privacy.md`), and N-02 asks for working offline. A link is fine                                                                                                                                                                                                               |
| Writing statistics, streaks, keystroke counts                                 | State to keep and sync for little use; a word count (§1) is enough                                                                                                                                                                                                                                                                                             |
| Summarise, translate, make pictures with AI                                   | Apple only, much work, and not about notes as files. The system's Writing Tools may already work in the editor (not checked)                                                                                                                                                                                                                                   |
| Pages online                                                                  | A hosted service, against the HLD's non-goals and N-02. HTML export and book notes already make pages that can go online                                                                                                                                                                                                                                       |
| A free tier, licence codes                                                    | Schnipsle is Apache-2.0 (ADR-0005) and free (`docs/app-store.md`)                                                                                                                                                                                                                                                                                              |
| Menu styles, colour themes, glass windows                                     | Looks only                                                                                                                                                                                                                                                                                                                                                     |
| RTF and TXT export                                                            | Notes are plain text already                                                                                                                                                                                                                                                                                                                                   |

## 4. Questions for the owner

1. **Encrypted notes:** wanted at all? If so, they need an ADR of their own against ADR-0004, perhaps as a separate encrypted vault rather than single notes, and a new export-compliance answer (ADR-0058).
2. **A password for archives (§2.7):** zip files can be encrypted with AES, but that is encryption too (ADR-0058). Wanted?
3. **Notice boxes (§2.2):** GitHub's five fixed alerts only, or Obsidian's folding form (`> [!NOTE]-`) too, which GitHub probably shows as a plain quote?
4. **Removing a tag from many notes (§2.1):** acceptable on the user's explicit command, with the history and undo, although ADR-0040 turned it down for merges?
5. **The Mac app without a Dock icon (§2.6):** a menu bar item only, or that mode as well?
6. **Reminders (§2.5):** through Apple Reminders (no format change, Apple only), or as a key in the note (a format change, any platform)?
