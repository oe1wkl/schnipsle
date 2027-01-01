# Checks by hand before 1.0

What is built but still has to be tried on real devices, as of 0.9.7 (2026-12-28), collected from the roadmap (M7, M8). Sorted so that each part can be done in one sitting. Note the date and the build beside each point; what fails goes into the roadmap.

"Test vault" means a vault without your own notes. Use one wherever it says so.

## 1. On the iPhone

- [ ] **PDFs in a note** (F-21). Open a note that shows a PDF. Expected: the first page with name and page count; **All pages** shows the rest while scrolling; **Quick Look** opens the PDF in the system's viewer.
- [ ] **A PDF that is only in iCloud** (F-21). In Files, touch and hold a PDF in the vault's `attachments` folder and choose **Remove Download** (if the vault is set to **Keep Downloaded**, turn that off first), then open its note. Expected: its name with **Download**, and the pages once it has arrived.
- [ ] **Search in PDFs** (F-21). Search for a word that is only in a PDF. Expected: the note is found, and the list names the PDF, the page and the words around the hit.
- [ ] **A new PDF** (F-21). Add a PDF with **Insert**, wait a moment, and search for a word in it. Expected: the note is found, on the Mac too after iCloud has synced.
- [ ] **PDFs in an export** (F-21, ADR-0071). Export a note that shows a PDF as **PDF**, then print it. Expected: the pages of the PDF follow the note, and the links to them work. Then the same with PDFs of 100 to 200 MB together, such as long scans. Expected: the export finishes; if the app closes instead, note the size, as the limit is then too high.
- [ ] **Archive of a few notes** (F-20). Export a tag folder as **Schnipsle archive** and save it to Files. On the Mac, import it into an empty test vault with **File › Import…**. Expected: all notes are there with their pictures.
- [ ] **Archive of the whole vault** (F-20). The same with **the whole vault**. With a large vault, make sure there is room, and note how long it takes.

## 2. On the iPad

- [ ] **Printing** (F-19). Open a note with a picture, choose **Print…** in the export dialog, and print it. Expected: the print panel opens, and the pages look like a PDF export.
- [ ] **Printing several notes** (F-19). The same with the notes in the list and a table of contents.

## 3. On the Mac

- [ ] **Undo of a Yojimbo import** (F-22). In a **test vault**, not in the vault with your notes: import the Yojimbo library, change one of the new notes, then **File › Imports…**, **Undo…**, **Undo import**. Expected: the first step says what will happen; then the imported notes are in the trash, the changed note stays, and Yojimbo's library is as before. Needs room for a second copy of the library's files.
- [ ] **Scores after sleep** (music without sound). Play a score, let the Mac sleep for some minutes, wake it, and press **Play**. Expected: it sounds, at most after a few seconds of "Loading…". If not: **Settings › Diagnostics › Copy** before quitting Schnipsle. Repeat over some days.
- [ ] **Update of the manual** (ADR-0053). In a test vault where a page of the manual shows twice: open it, settle it with **Keep this version** or **Use other version**, then choose **Help › Update the Manual…** again. Expected: no new copy of that page.

## 4. With two devices

Use a test vault in iCloud Drive that is open on both.

- [ ] **Both offline** (C8). Turn off the network on both, change the same note differently on each, and go online again. Expected: both texts are kept, as the note, in its history, in the banner about another version, or as a second note.
- [ ] **At the same time** (C7). Online, change the same note on both within a few seconds. Expected: as above.
- [ ] **One offline, one deletes.** Change a note on the offline device, delete it on the other, and go online. Expected: the changed text is still there, as a note, in the history or in the trash.

To be run once more with the release build of 1.0 (`data-safety.md`).

## 5. Speed

- [ ] **The large vault** (N-03), on the Mac and the iPhone. Set the vault to **Keep Downloaded** first. Quit Schnipsle and start it again, then: all notes by change and by title, three tag folders, a smart folder, five searches, five notes. Then **Settings › Diagnostics › Copy**. Note how many notes and how many GB the vault has.
- [ ] **The vault with 10,000 notes** (N-03), on the iPhone. The steps are in `performance.md`, "How to run it".

## 6. The first start

These need a device or a user account where Schnipsle has never been opened. **Do not delete Schnipsle from your own iPhone for them:** notes kept only on the device go with the app. A second user account on the Mac, a borrowed device or the simulator will do.

- [ ] **A second device** (ADR-0050), with the same Apple Account and the vault "Schnipsle" in iCloud. Expected: it opens that vault and does not make a second one.
- [ ] **Offline** (ADR-0050), on an iPhone or iPad. Expected: it offers **Use a folder on this device** and **Choose a folder…**, and offers the iCloud vault if it appears after going online.
- [ ] **iCloud Drive off** (ADR-0050), on an iPhone or iPad. Expected: a vault on the device, without waiting.
- [ ] **A Mac without the iCloud folder** (ADR-0050), such as a new user account without iCloud. Expected: a vault in `Documents/Schnipsle`, and a message that the iPhone app will not see it.

## 7. VoiceOver

- [ ] **The whole check list** in `accessibility.md`, by someone who uses VoiceOver every day (N-06; postponed for that reason on 2026-11-19).
- [ ] **A short try on the Mac** (⌘F5) in the meantime, for what is new since 0.9.6: the three columns, **Find**, the list of tags while typing, a folded heading, **Outline**. Expected: each can be reached, says what it is, and can be left again.
