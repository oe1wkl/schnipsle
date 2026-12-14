---
id: 01M8EAJZW0AYVW01SZ37N5QK5V
created: 2026-12-12T12:00:00+01:00
modified: 2026-12-13T23:00:00+01:00
---

# Quick capture

On the Mac, Schnipsle makes notes from the clipboard, from files, from a small panel that opens over any app, and from the Services menu, without going through a new note of your own. Each note made this way gets the tag `#inbox`, so you can find later what is left to sort: click the tag in the list of tags, or make a [smart folder](tags-and-smart-folders.md) for it.

## From the clipboard

Copy something in any app, then choose **File › New Note from Clipboard** (⌃⌘V) in Schnipsle:

- Files copied in the Finder become a note each, as below.
- Pictures become one note that shows them, with the text or web address copied with them.
- A web address copied in Safari becomes a note titled after the page, with the address as a link.
- Text becomes a note whose first line is its title. Text copied from a web page in Safari keeps the page's address as a link.

The new note opens, and the line under it says what was made.

A first line longer than about 60 characters is no good as a title, so such a note gets a short one above the text: the first sentence, or else the first words, ending in "…". This holds for text from every way in on this page; a text file whose first line is that long is titled after the file.

## From files

Drop files on Schnipsle's icon in the Dock or on the list of notes, or choose **Open With › Schnipsle** in the Finder. Each file becomes a note of its own:

- The note is titled after the file. It shows a PDF or a picture, as in [Notes and pictures](notes-and-pictures.md), and links to other files.
- Its date is the file's own, so an old scan sorts among the notes of its time.
- A Markdown or text file becomes a note with its text.
- Folders are not taken.

For more than ten files at once, Schnipsle asks first. If Schnipsle is not running, dropping files on its icon starts it, and the notes are made once the vault is open. A file that is already in the vault still gets a note of its own; the line under the note names the notes that have it.

To add a file to the note you are writing instead, drop it into the note.

## The quick entry panel

The quick entry panel is a small window over every other app, for writing something down without leaving what you are doing. Open it with **File › Quick Entry…**, from Schnipsle's icon in the Dock (click it with the right mouse button, then **Quick Entry…**), or with a shortcut of your own that works in every app while Schnipsle runs: choose it in [Settings](settings.md), under **This Mac**.

- Type a title and the text. Without a title, the first line of the text is the note's title, or a short title made from it. **Return** in the title goes on to the text.
- The tags field starts with `#inbox`. Remove it for this note, or add tags, separated by spaces.
- Drag text from another app into the title or the text. Drop files anywhere on the panel, paste a copied picture with ⌘V, or click **Add Files…**: the note shows a PDF or a picture and links to other files. Pictures show small in the list of files. Folders are not taken; **×** takes a file off again.
- **Save** (⌘Return) writes the note into the open vault and closes the panel. The main window stays as it is: the line under it says what was saved, and the note is in the list.

**Esc**, ⌘W or the close button close the panel without saving, and Schnipsle keeps what it holds, also when you quit: it is there when you open the panel again. Only **Discard** empties it. Files dropped on the panel are kept as copies until then, so it does not matter if you move the originals. If the note cannot be saved, for example because no vault is open, the panel says why and keeps everything.

The panel opens over the app you are working in, also when that app fills the screen, and that app stays in front: when the panel closes, you go on where you were.

## From the Services menu

Select text in any app, or click a link with the right mouse button, then choose **New Schnipsle Note** from the context menu, or from the app's menu under **Services**. In the Finder, select files, click them with the right mouse button, and choose **New Schnipsle Note** near the bottom of the menu, with the other apps' services; the Finder's own menu has it under **Finder › Services** too.

The note is made at once, without the panel:

- Text becomes a note, titled as above. Text from a web page in Safari keeps the page's address as a link; Chrome and Firefox do not send it.
- A link becomes a note with the address, titled as the app names the link.
- Each file becomes a note of its own, as above.

Schnipsle comes to the front with the new note open, and the line under it says what was made; the note you were writing is saved first. If Schnipsle is not running, choosing the item starts it, and the note is made once the vault is open.

To give the item a shortcut of its own, open the Mac's **System Settings › Keyboard › Keyboard Shortcuts › Services**: it is listed under **Text**, **Files and Folders** and **Internet**.

For a picture, copy it and paste it into the quick entry panel, or choose **File › New Note from Clipboard** in Schnipsle.

## The tag of captured notes

`#inbox` is the tag unless you choose another in [Settings](settings.md), under **This vault**, for example `Eingang`. Leave the field empty, and captured notes get no tag. The vault keeps the setting, so it is the same on all your devices.

#schnipsle_manual
