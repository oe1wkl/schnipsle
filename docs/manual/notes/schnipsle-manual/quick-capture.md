---
id: 01M8EAJZW0AYVW01SZ37N5QK5V
created: 2026-12-12T12:00:00+01:00
modified: 2026-12-21T12:00:00+01:00
---

# Quick capture

On the Mac, Schnipsle makes notes from the clipboard, from files, from a small panel that opens over any app, from the Services menu, from what other apps share and from a bookmarklet in your browser, without going through a new note of your own. On the iPhone and iPad, it makes them from the clipboard, from a small form, from what other apps share and from a bookmarklet. Each note made this way gets the tag `#inbox`, so you can find later what is left to sort: click the tag in the list of tags, or make a [smart folder](tags-and-smart-folders.md) for it. Once a note is sorted, click the **×** next to `#inbox` under it, and the note leaves the inbox; to empty the inbox at once, choose ✎ next to the tag and **Remove from all notes…** ([Removing a tag](tags-and-smart-folders.md)).

## From the clipboard

Copy something in any app, then choose **File › New Note from Clipboard** (⌃⌘V) in Schnipsle. On the iPhone and iPad, tap **New**, then **New Note from Clipboard**:

- Files copied in the Finder become a note each, as below.
- Pictures become one note that shows them, with the text or web address copied with them.
- A web address copied in Safari becomes a note titled after the page, with the address as a link. If the app gives no title, as may happen on the iPhone, the note is titled after the address.
- Text becomes a note whose first line is its title. Text copied from a web page in Safari keeps the page's address as a link.

The new note opens, and the line under it says what was made.

On the iPhone and iPad, the system asks whether Schnipsle may paste from the app you copied in. Tap **Allow Paste**. To be asked no more, open the iPhone's **Settings › Apps › Schnipsle** and set **Paste from Other Apps** to **Allow**.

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
- When a bookmarklet or a link (see below) opened the panel, the page's address is on a line under the title; it goes into the note as a link.
- The tags field starts with `#inbox`. Remove it for this note, or add tags, separated by spaces.
- Drag text from another app into the title or the text. Drop files anywhere on the panel, paste a copied picture with ⌘V, or click **Add Files…**: the note shows a PDF or a picture and links to other files. Pictures show small in the list of files. Folders are not taken; **×** takes a file off again.
- **Save** (⌘Return) writes the note into the open vault and closes the panel. The main window stays as it is: the line under it says what was saved, and the note is in the list.

**Esc**, ⌘W or the close button close the panel without saving, and Schnipsle keeps what it holds, also when you quit: it is there when you open the panel again. Only **Discard** empties it. Files dropped on the panel are kept as copies until then, so it does not matter if you move the originals. If the note cannot be saved, for example because no vault is open, the panel says why and keeps everything.

The panel opens over the app you are working in, also when that app fills the screen, and that app stays in front: when the panel closes, you go on where you were.

## Quick entry on the iPhone and iPad

Tap **New**, then **Quick Entry…**: a form opens over the list, with the same fields as the Mac's panel.

- Type a title and the text. Without a title, the note is titled as above.
- The tags field starts with `#inbox`. Remove it for this note, or add tags, separated by spaces.
- **Add Files…** takes pictures from your photo library or the camera, and files from the Files app. The note shows a PDF or a picture and links to other files; **×** takes a file off again.
- **Save** writes the note into the open vault and closes the form.

**Close** keeps what the form holds, and so does leaving Schnipsle: it is there when you choose **Quick Entry…** again. Only **Discard** empties it.

## From other apps

On the iPhone and iPad, in Safari, Photos, Files or any other app that can share, tap the share button, then **Schnipsle**. If it is not among the apps shown, tap **More** at the end of their row and add it there.

On the Mac, click the share button in Safari, Photos, Preview or any other app that can share, or choose **Share** from the context menu of files in the Finder, then **Schnipsle**. If it is not in the menu, choose **Edit Extensions…** at the end of the menu and turn it on.

A small form shows what is shared. Change or add what you like, then choose **Save**:

- A page from Safari brings its title, its address and the text you selected. On the Mac, Safari adds the page as a PDF, named after the page.
- Text becomes the note's text, titled as above.
- A photo or file gives the note its name unless you type a title. Its date is the file's own.
- Several photos or files become a note each. Type a title or a text, and they go into one note.
- Tags you type are separated by spaces. The tag of captured notes is added to them.

**Cancel** keeps nothing. Folders are not taken. The shared things are copied, so it does not matter if you move or delete the originals afterwards.

The note is made when you next open Schnipsle, or switch to it: it is then in the list, and the note you had open stays open. If something cannot be made into a note yet, for example because the vault is read-only, a notice above the list says why. It is kept, and Schnipsle tries again each time you open it.

## From the Services menu

Select text in any app, or click a link with the right mouse button, then choose **New Schnipsle Note** from the context menu, or from the app's menu under **Services**. In the Finder, select files, click them with the right mouse button, and choose **New Schnipsle Note** near the bottom of the menu, with the other apps' services; the Finder's own menu has it under **Finder › Services** too.

The note is made at once, without the panel:

- Text becomes a note, titled as above. Text from a web page in Safari keeps the page's address as a link; Chrome and Firefox do not send it.
- A link becomes a note with the address, titled as the app names the link.
- Each file becomes a note of its own, as above.

Schnipsle comes to the front with the new note open, and the line under it says what was made; the note you were writing is saved first. If Schnipsle is not running, choosing the item starts it, and the note is made once the vault is open.

To give the item a shortcut of its own, open the Mac's **System Settings › Keyboard › Keyboard Shortcuts › Services**: it is listed under **Text**, **Files and Folders** and **Internet**.

For a picture, copy it and paste it into the quick entry panel, or choose **File › New Note from Clipboard** in Schnipsle.

## From a bookmarklet or a link

A bookmarklet is a bookmark that runs a small script. The one below opens the quick entry panel with the page you are reading: its title, its address, and the text you selected. Check them, add tags if you like, and click **Save** (⌘Return). It works in Safari, Chrome and Firefox, and always brings the page's title and address.

To add it, make a bookmark of any page, for example in the Favorites bar, name it "Schnipsle", and replace its address with this line:

```text
javascript:void(location.href='schnipsle://new?title='+encodeURIComponent(document.title)+'&url='+encodeURIComponent(location.href)+'&text='+encodeURIComponent(getSelection()))
```

In Safari, choose **Bookmarks › Edit Bookmarks**, click the bookmark with the right mouse button and choose **Edit Address**. In Chrome and Firefox, click it with the right mouse button and choose **Edit**. The first time you use it, the browser asks whether the page may open Schnipsle; allow it. A few sites do not let bookmarklets run.

On the iPhone and iPad, the bookmarklet opens the quick entry form. If Safari's bookmarks are in iCloud, the one you made on the Mac is there already; else add a bookmark of any page in Safari, then edit it and replace its address with the line above. Tap it while you read a page, and allow Safari to open Schnipsle. After **Save**, the button at the top left of the screen leads back to Safari.

The bookmarklet opens a link of this form, which Shortcuts, Alfred, Raycast or a script can open too:

```text
schnipsle://new?title=…&text=…&url=…&tags=…
```

Each part may be left out, and each value is written as in a web address: `%20` or `+` for a space, `%23` for `#`. `tags` takes tags separated by spaces or commas, with or without `#`; they join the tag of captured notes in the panel's tags field. For example, `schnipsle://new?title=Antenne&tags=radio,qrp` opens the panel with the title "Antenne" and the tags `#inbox #radio #qrp`.

Any web page could open such a link, so a link only fills in the panel, or the form on the iPhone and iPad: nothing is written until you choose **Save**. On the Mac, when the panel closes, you are back in the browser or app you came from. If the panel already holds something not saved yet, a link does not replace it: the panel says so, and keeps what it holds. Save or discard it, then open the link again.

## The tag of captured notes

`#inbox` is the tag unless you choose another in [Settings](settings.md), under **This vault**, for example `Eingang`. Leave the field empty, and captured notes get no tag. The vault keeps the setting, so it is the same on all your devices. If you [rename the tag](tags-and-smart-folders.md), the setting changes with it. If you remove it from all notes, the setting stays, and the next note you capture gets the tag again.

#schnipsle_manual
