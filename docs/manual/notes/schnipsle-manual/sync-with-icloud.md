---
id: 01M8EAJZW027ZQ93MNEXYW1HE9
created: 2026-11-27T23:00:00+01:00
modified: 2026-12-22T19:00:00+01:00
---

# Sync with iCloud

Schnipsle has no server and no account of its own. To have your notes on the Mac and the iPhone, keep the vault in iCloud Drive: iCloud copies the files between your devices, and Schnipsle shows what arrives.

## The shared vault

At its first start, Schnipsle made the vault "Schnipsle" in its folder in iCloud Drive, or opened the one your other device had made there already ([Getting started](getting-started.md)). In Finder and in the Files app it is under **iCloud Drive › Schnipsle**. Nothing else needs setting up: a note written on the Mac is on the iPhone moments later, and the other way round.

A vault you picked yourself syncs the same way if its folder is in iCloud Drive. Open the same folder with **Open Vault…** on each device.

Your vault is on one device only if:

- iCloud Drive is off for Schnipsle, or you are not signed in to iCloud, on the iPhone: the vault is under **On My iPhone › Schnipsle**;
- the Mac started Schnipsle before any iPhone did: the vault is in **Documents** on the Mac, and Schnipsle said so when it made it.

To share such a vault later, move its folder into iCloud Drive in Finder (on the Mac) or Files (on the iPhone), and open it there with **Open Vault…** on each device.

## Changes from other devices

Notes changed on another device, or by another app, show up by themselves: in the list, in the tag folders and in the search, and in the open note if you are not typing in it. You do not need to reload anything.

Without a connection you go on writing as usual. iCloud sends your changes when the device is online again.

## Notes not downloaded yet

iCloud may keep a note only in the cloud until it is needed, for example on a new device or when space is short. Such a note is listed with a cloud. Pick it, and Schnipsle asks iCloud for it ("Downloading … from iCloud…") and opens it when it is here. Without a connection it cannot be opened until you are online.

A note that was never on this device is missing from the tag folders, the smart folders and the search, as Schnipsle cannot read it yet. So when you open a vault, Schnipsle asks iCloud for the text of all such notes, and the numbers beside the folders grow as they arrive. PDFs, pictures and other files are downloaded only when needed, as they take the most space.

## A large vault

With many notes or many PDFs and pictures, for example after an import, two things help.

**Give iCloud time.** The first sync of a large vault to another device can take hours. How fast it goes is up to iCloud and your connection; Schnipsle cannot speed it up. Keep the device on power and Wi-Fi meanwhile. On the Mac, Finder shows how far iCloud Drive is.

**Keep the vault on the device.** Otherwise PDFs and pictures come only when they are needed, and iCloud may remove notes and files again when space is short. You then wait for them each time, and cannot open them without a connection. To have everything there at all times:

- on the iPhone and iPad, open **Files**, go to **iCloud Drive**, touch and hold the vault's folder and choose **Keep Downloaded** (in German, **Laden und behalten** in **Dateien**);
- on the Mac, Control-click the vault's folder in Finder and choose **Keep Downloaded**.

Do this on each device. It needs iOS 18, iPadOS 18 or macOS 15, or later, and room for the whole vault, with its PDFs and pictures. Choosing it again turns it off.

## When two versions meet

If a note is changed in two places before iCloud has passed on either change, there are two versions. Schnipsle never picks one silently: it shows a banner above the note, and the version you do not choose is kept in the note's history, where you can read or restore it later ([History and trash](history-and-trash.md)).

**While you are writing.** If the note changes on another device while you edit it, the banner says "This note was changed on another device while you were editing.":

- **Keep mine** saves your text over the other one;
- **Use other version** shows the other text instead of yours.

If the note was deleted on the other device, **Use other version** puts your text into the trash, from where you can restore it.

**After syncing.** If iCloud finds that two devices saved different versions, the banner names the other device and when it saved:

- **Keep this version** keeps the text you see;
- **Use other version** takes the other device's text;
- **Show the other version** lets you read it first.

**Copies.** Sometimes iCloud keeps both versions as two files, such as `shopping-list.md` and `shopping-list 2.md`. Schnipsle sees that they are one note (they have the same `id`) and says that the second is a copy with different text. Open either of the two and keep either version: the note stays in the file made first, `shopping-list.md`, which links lead to, and the other file goes. You can also **Keep both as separate notes**; the later one then gets an `id` of its own.

Until you choose, the note stays open, so nothing gets lost by going to another note. On the Mac, Schnipsle asks before it quits with a choice still open.

## Other ways to sync

The vault is a plain folder, so other services that sync folders can carry it too. Schnipsle is made and tried with iCloud Drive, and it recognises the copies iCloud makes; with another service, check after a conflict that both versions are there.

#schnipsle_manual
