// SPDX-License-Identifier: Apache-2.0
// The English text of the UI (ADR-0041): every word the app shows, by view.
// A text with values is a function; counts go through `count` and `forms`,
// which follow `Intl.PluralRules`, so another language brings its own forms.
// Another language is a file like this one, typed as `Strings`. This file
// has no imports, so scripts/check-strings.mjs can load it in Node.

const rules = new Intl.PluralRules("en");
/** The form of a word for `n`: `forms(1, "is", "are")` is "is". */
const forms = (n: number, one: string, other: string): string =>
  rules.select(n) === "one" ? one : other;
/** `n` and the noun for it: `count(3, "note", "notes")` is "3 notes". */
const count = (n: number, one: string, other: string): string =>
  `${String(n)} ${forms(n, one, other)}`;
/** A quoted name. */
const q = (name: string): string => `“${name}”`;
/** A size in bytes, as Finder shows it (1 kB = 1000 bytes). */
const size = (bytes: number): string =>
  bytes < 1_000_000
    ? `${String(Math.max(1, Math.round(bytes / 1000)))} KB`
    : bytes < 1_000_000_000
      ? `${(bytes / 1_000_000).toFixed(1)} MB`
      : `${(bytes / 1_000_000_000).toFixed(2)} GB`;

export const en = {
  common: {
    cancel: "Cancel",
    close: "Close",
    delete: "Delete",
    done: "Done",
    export: "Export",
    keep: "Keep",
    notNow: "Not now",
    save: "Save",
    undo: "Undo",
    restore: "Restore",
    inICloudOnly: (name: string) => `${name} (in iCloud only)`,
    notDownloaded: "Not downloaded yet – try again shortly.",
    readOnly: "This vault is read-only.",
  },

  /** Errors the core reports by kind, with the path or name they are about. */
  errors: {
    noVault: () => "No vault folder is open",
    noIndex: () => "The search index is not available",
    notADirectory: (path: string) => `Not a folder: ${path}`,
    notAVault: (path: string) => `Not a Schnipsle vault yet: ${path}`,
    insideVault: (path: string) => `This folder is inside the vault ${path}; open that one instead`,
    invalidPath: (path: string) => `Invalid note path: ${path}`,
    notDownloaded: (path: string) => `Not downloaded yet: ${path}`,
    conflict: (path: string) => `Changed elsewhere since it was opened: ${path}`,
    alreadyExists: (path: string) => `A note with this name already exists: ${path}`,
    invalidId: (id: string) => `The note's id is not valid: ${id}`,
    emptyTag: () => "Enter a name for the tag",
    notATag: (name: string) =>
      `#${name} is not a tag: use letters, digits, _, - and / between levels`,
    tagIntoItself: () => "A tag cannot be moved into one of its own subtags",
    emptyClipboard: () => "The clipboard holds nothing a note can be made of",
    nothingToSave: () => "Enter a title or text, or add a file",
    notAShortcut: () => "These keys cannot be a shortcut",
    shortcutNeedsModifier: () =>
      "Use Control (⌃) or Option (⌥) in the shortcut, with any of Shift (⇧) and Command (⌘)",
    shortcutTaken: () => "Another app or the system uses this shortcut already",
    updateCheck: (detail: string) => `Could not look for updates: ${detail}`,
    updateInstall: (detail: string) => `The update could not be installed: ${detail}`,
    /** The files an archive waited for in vain, one per line (ADR-0061). */
    archiveNotDownloaded: (paths: string) => {
      const names = paths.split("\n");
      const one = names.length === 1;
      return (
        `The archive was not written: ${one ? "this file is" : "these files are"} still only ` +
        `in iCloud: ${names.join(", ")}. Try again once iCloud has downloaded ` +
        `${one ? "it" : "them"}.`
      );
    },
  },

  app: {
    back: "Back to notes",
    newNote: "New",
    /** New's menu on the iPhone and iPad, which have no menu bar (ADR-0064 rule 5). */
    newMenu: "New",
    newNoteItem: "New Note",
    fromClipboard: "New Note from Clipboard",
    quickEntry: "Quick Entry…",
    openVault: "Open Vault…",
    openVaultTitle: "Open another vault, or make a folder a new one",
    settings: "Settings",
    /** Where the vault is, in the words of the Files app on the iPhone and iPad and of Finder. */
    place: {
      iCloudDrive: "iCloud Drive",
      onDevice: (iPad: boolean) => (iPad ? "On My iPad" : "On My iPhone"),
      /** Between the root and the folders, as Files and Finder show a path. */
      separator: " › ",
    },
  },

  setup: {
    create: "Make it a vault",
    createAndMove: "Move into “notes” and open",
    details: "What will be moved",
    moves: (folder: string, notes: number, items: number) =>
      `${q(folder)} is not a Schnipsle vault yet. To open it, Schnipsle moves everything in it ` +
      `(${count(notes, "note", "notes")} in ${count(items, "item", "items")}) into a new folder ` +
      `“notes” inside it. Nothing is changed or deleted, but other apps will find these files ` +
      `in “notes” from now on.`,
    adds: (folder: string) =>
      `${q(folder)} is not a Schnipsle vault yet. Make it one? Schnipsle adds the folders ` +
      `“notes” and “.notesapp” to it.`,
    downloading: (items: number) =>
      ` ${count(items, "item is", "items are")} still in iCloud only and being downloaded; ` +
      `try again when they are here.`,
    cancelled: "Folder not opened; nothing was changed.",
    notOpened: (message: string) => `Not opened: ${message}`,
  },

  /** The default vault at the first start (ADR-0048, ADR-0050). */
  firstStart: {
    waiting: "Waiting for iCloud…",
    offline:
      "Schnipsle cannot reach iCloud to look for your notes, so it has not made a vault yet. " +
      "It keeps trying; or use a folder on this device, or choose one.",
    useLocal: "Use a folder on this device",
    choose: "Choose a folder…",
    arrived: (name: string) => `iCloud can be reached now, and the vault ${q(name)} is there.`,
    openICloud: "Open it",
    made: (name: string) => `Made the vault ${q(name)}.`,
    opened: (name: string) => `Opened the vault ${q(name)}.`,
    inICloud: " It is in iCloud Drive, where your other devices find it.",
    iCloudOff: " iCloud Drive is off for Schnipsle, so it is on this device only.",
    noICloudFolder:
      " It is in Documents on this Mac: the iPhone app does not see it until you move it to " +
      "iCloud Drive.",
    chosen: " It is on this device only.",
    noICloud: " It is in your Documents folder.",
    notMade: (message: string) => `No vault made: ${message}`,
  },

  manual: {
    title: "Manual",
    hint: "The manual is a set of notes in your vault, tagged #schnipsle_manual.",
    open: "Open the manual",
    offer:
      "This vault has no manual. Add its notes to the folder “schnipsle-manual”? Your own notes " +
      "stay as they are.",
    add: "Add the manual",
    added: (notes: number) => `Added ${count(notes, "note", "notes")} of the manual.`,
    noneMissing: "The manual's notes are here already, or in the trash.",
    notAdded: (message: string) => `The manual was not added: ${message}`,
    // Help › Update the Manual (ADR-0048 rule 8).
    update: "Update the manual",
    showNotes: "Show the notes",
    newVersion: "This version of Schnipsle comes with a newer manual.",
    askUpdate: "Update the manual's notes in this vault?",
    willReplace: (notes: number) =>
      `${count(notes, "note is", "notes are")} replaced; the old text stays in ` +
      `${forms(notes, "its", "their")} history.`,
    willAdd: (notes: number) => `${count(notes, "note is", "notes are")} added.`,
    willOffer: (notes: number) =>
      `${count(notes, "note", "notes")} you changed ${forms(notes, "stays", "stay")} as ` +
      `${forms(notes, "it is", "they are")} and ${forms(notes, "gets", "get")} the new text as ` +
      "another version to choose from.",
    upToDate: "The manual in this vault is up to date.",
    updated: "The manual is updated.",
    doneReplaced: (notes: number) => `${count(notes, "note", "notes")} replaced.`,
    doneAdded: (notes: number) => `${count(notes, "note", "notes")} added.`,
    doneOffered: (notes: number) =>
      `${count(notes, "note", "notes")} you changed got the new text as another version; open ` +
      `${forms(notes, "it", "them")} to choose.`,
    waiting: (notes: number) =>
      `${count(notes, "note", "notes")} you changed ${forms(notes, "has", "have")} the new ` +
      "text waiting as another version.",
    kept: (notes: number) =>
      `${count(notes, "note", "notes")} you changed ${forms(notes, "stays", "stay")} as ` +
      `${forms(notes, "it is", "they are")}: the manual has no new text for ` +
      `${forms(notes, "it", "them")}.`,
    inTrash: (notes: number) =>
      `${count(notes, "note is", "notes are")} in the trash and ${forms(notes, "stays", "stay")} ` +
      "there.",
    notDownloaded: (notes: number) =>
      `${count(notes, "note is", "notes are")} not downloaded yet; update again once ` +
      `${forms(notes, "it is", "they are")}.`,
    changedMeanwhile: (notes: number) =>
      `${count(notes, "note", "notes")} changed meanwhile and ${forms(notes, "was", "were")} ` +
      `left as ${forms(notes, "it was", "they were")}; update again.`,
    item: {
      replaced: (path: string) => `Replaced: ${path}`,
      added: (path: string) => `Added: ${path}`,
      offered: (path: string) => `New version to choose: ${path}`,
      waiting: (path: string) => `New version waiting: ${path}`,
      kept: (path: string) => `Kept: ${path}`,
      notDownloaded: (path: string) => `Not downloaded: ${path}`,
      changedMeanwhile: (path: string) => `Changed meanwhile: ${path}`,
    },
    notUpdated: (message: string) => `The manual was not updated: ${message}`,
  },

  strays: {
    move: "Move into “notes”",
    show: "Show them",
    text: (notes: number) =>
      `${count(notes, "note is", "notes are")} outside the “notes” folder of this vault, so ` +
      `${forms(notes, "it is", "they are")} not listed. An older version of Schnipsle on another ` +
      `device may have saved ${forms(notes, "it", "them")} there.`,
    someInICloud: " Some are still in iCloud only; they are moved once they are downloaded.",
    moved: (items: number) => `Moved ${count(items, "item", "items")} into “notes”.`,
    relinked: (items: number) => ` Updated the links in ${String(items)} of them.`,
    skipped: (names: string) => ` Not moved: ${names} (name taken or not downloaded yet).`,
    notMoved: (message: string) => `Not moved: ${message}`,
  },

  conflict: {
    text: "This note was changed on another device while you were editing.",
    useOther: "Use other version",
    keepMine: "Keep mine",
    deletedElsewhere: "The note was deleted elsewhere.",
    choose: "Conflict – choose a version.",
    keptMine: "Saved your version. The other one is in the note's history.",
    notKept: (message: string) =>
      `Your version was not saved and the other one is unchanged: ${message}`,
    usedOther: "Showing the other version. Your text is in the note's history.",
    mineInTrash: (title: string) =>
      `The note was deleted elsewhere. Your text is in the trash as ${q(title)}; restore it from there.`,
    notUsed: (message: string) => `Nothing changed, your text is still here: ${message}`,
    /** Why a note with a conflict cannot be left or quit. */
    unresolved: "choose a version in the banner first",
  },

  quit: {
    title: "Quit without saving?",
    text: (title: string, why: string) => `Your changes to ${q(title)} could not be saved: ${why}.`,
    anyway: "Quit Without Saving",
  },

  syncConflict: {
    keepThis: "Keep this version",
    keepBoth: "Keep both as separate notes",
    show: "Show the other version",
    anotherDevice: "Another device",
    savedOn: (device: string, when: string, more: string) =>
      `${device} saved a different version at ${when}${more}.`,
    copy: (path: string, when: string, more: string) =>
      `${q(path)} is a copy of this note with different text (saved ${when})${more}.`,
    oneOf: (n: number) => ` (1 of ${String(n)})`,
    resolved: "Conflict resolved – the other version is kept in the note's history.",
    notResolved: (message: string) => `Not resolved: ${message}`,
    keptBoth: (path: string) => `Kept both: ${q(path)} is now a separate note.`,
    notChanged: (message: string) => `Not changed: ${message}`,
  },

  /** The folders beside the note list, and the borders of the columns (ADR-0068). */
  sidebar: {
    label: "Folders",
    allNotes: "All notes",
    hide: "Hide sidebar",
    show: "Show sidebar",
    border: "Width of the sidebar",
  },

  list: {
    label: "Notes",
    border: "Width of the note list",
    search: "Search",
    searchLabel: "Search notes",
    saveSearchTitle: "Keep this search as a smart folder",
    sortLabel: "Sort notes",
    sortRelevance: "Relevance",
    /** In the tooltip of a note in the list, below its path. */
    dates: (created: string, changed: string) => `Created ${created}\nChanged ${changed}`,
    trash: "Trash",
    notes: "Notes",
    showAll: "Show all",
    noVault:
      "Open a vault to start: pick its folder, or an empty folder for a new vault. On iPhone, " +
      "pick a folder in iCloud Drive.",
    indexing: "The index is being built; try again in a moment.",
    reading: "Reading the notes…",
    nothingFound: "Nothing found.",
    noNotesYet: "No notes in this folder yet. Tap New.",
    noNotesHere: "No notes here.",
    untagged: "Untagged notes",
    searchFor: (query: string) => `Search: ${query}`,
    inICloud: "Stored in iCloud only – tap to download",
    downloading: "Downloading from iCloud…",
    inTrash: "In the trash – restore it from the Trash view",
    inTrashStatus: (title: string) =>
      `${q(title)} is in the trash. Restore it from the Trash view to open it.`,
    pinned: "Pinned",
    /**
     * Above a snippet from a document's text; `name` is its link's text, if any,
     * and `more` says that the page follows.
     */
    inDocument: (name: string, more: boolean) =>
      (name ? `In ${name}` : "In a document") + (more ? "," : ""),
    /** After `inDocument` for a document of several pages, on its line or the next. */
    onPage: (page: number) => `page ${String(page)}`,
    /** After `onPage` when more than one page of the document has a hit. */
    foundOnPages: (pages: number) => ` · found on ${String(pages)} pages`,
  },

  /** Folding the sections of the open note. */
  fold: {
    fold: "Fold this section",
    unfold: "Unfold this section",
    /** Read out by the screen reader, with whether it is open; `name` is the heading. */
    section: (name: string) => `Section ${q(name)}`,
    folded: (name: string) => `Folded ${q(name)}`,
    unfolded: (name: string) => `Unfolded ${q(name)}`,
    allFolded: "All sections folded",
    allUnfolded: "All sections unfolded",
    nothingToFold: "There is no section to fold at the cursor.",
    nothingToUnfold: "There is no folded section at the cursor.",
    noSections: "This note has no section to fold.",
    noneFolded: "No section of this note is folded.",
  },

  /** The headings of the open note, as a menu to go to one. */
  outline: {
    outline: "Outline",
    openTitle: "Show the headings of this note, to go to one",
    label: "Headings of this note",
    empty: "This note has no headings.",
    /** A heading without text. */
    unnamed: "(empty heading)",
    foldAll: "Fold All",
    unfoldAll: "Unfold All",
  },

  /** The bar to find and replace text in the open note. */
  find: {
    label: "Find in note",
    find: "Find",
    replaceWith: "Replace with",
    previous: "Previous match",
    next: "Next match",
    matchCase: "Match upper and lower case",
    wholeWord: "Whole words only",
    replace: "Replace",
    /** The button that shows the fields to replace. */
    replaceMore: "Replace…",
    showReplace: "Show or hide the fields to replace text",
    replaceTitle: "Replace this match and go to the next",
    replaceAll: "Replace All",
    replaceAllTitle: "Replace every match in this note",
    done: "Done",
    close: "Close the find bar",
    /** The button under the note on the iPhone and iPad. */
    openTitle: "Find and replace text in this note",
    /** `at` is the match shown, from 1; 0 if none is. */
    count: (at: number, count: number, more: boolean) => {
      if (count === 0) return "Not found";
      const all = `${String(count)}${more ? "+" : ""}`;
      return at === 0 ? `${all} found` : `${String(at)} of ${all}`;
    },
    replaced: (count: number) => `${String(count)} replaced`,
    /** Read out by the screen reader; `$` is the number. */
    currentMatch: "Match",
    onLine: "on line",
    replacedOnLine: "Replaced on line $",
    replacedMatches: "$ replaced",
  },

  trash: {
    readIt: "Read it; restore it to edit it",
    deleted: (when: string, path: string) => `Deleted ${when} · was ${path}`,
    empty: "The trash is empty.",
    cannotRead: (title: string, message: string) => `${q(title)} cannot be read: ${message}`,
    shown: (title: string) => `${q(title)} is in the trash. Restore it to edit it.`,
    restored: (title: string, path: string) => `Restored ${q(title)} to ${path}.`,
    notRestored: (message: string) => `Not restored: ${message}`,
    moved: (title: string) => `Moved ${q(title)} to the trash.`,
    notDeletedConflict: "Not deleted: resolve the conflict first, so no text is lost.",
    notDeleted: (message: string) => `Not deleted: ${message}`,
  },

  editor: {
    label: "Editor",
    editing: "Editing…",
    /** The text a new note starts with; its title is the first line. */
    newNoteTitle: "New note",
    selectNote: "Select a note",
    noteText: "Note text",
    /** The Undo in the bar under the note on touch screens (ADR-0066 rule 4). */
    undoControl: "Take back the last change made by a button, such as a removed tag",
    taskDone: "Done",
    taskNotDone: "Not done",
    imageMissing: (name: string) => `Image not available: ${name}`,
    /** The button over a picture in a note. */
    quickLook: "Quick Look",
    quickLookImage: (name: string) => `Show ${name} in Quick Look`,
    quickLookFailed: (message: string) => `Quick Look could not show the picture: ${message}`,
    clickToOpen: (apple: boolean) => `${apple ? "⌘" : "Ctrl"}-click to open`,
    /** A PDF shown in the note (format.md §5.5, ADR-0062). */
    pdf: {
      label: (name: string) => `PDF ${name}`,
      pages: (count: number) => (count === 1 ? "1 page" : `${String(count)} pages`),
      page: (page: number, count: number) => `Page ${String(page)} of ${String(count)}`,
      allPages: "All pages",
      firstPage: "First page only",
      quickLook: "Quick Look",
      quickLookTitle: "Show the PDF in Quick Look, with every page",
      download: "Download",
      loading: "Loading…",
      missing: (name: string) => `PDF not available: ${name}`,
      notDownloaded: (name: string) => `${name} is in iCloud only.`,
      downloading: (name: string) => `Downloading ${name} from iCloud…`,
      locked: (name: string) => `${name} is protected by a password; Quick Look asks for it.`,
      notPdf: (name: string) => `${name} cannot be shown: it is not a PDF this device can read.`,
      unsupported: (name: string) => `${name}: PDFs are not shown on this system yet.`,
      failed: (name: string, message: string) => `${name} cannot be shown: ${message}`,
    },
  },

  note: {
    // Under the note: its words, or those of the selected text (word_count.rs).
    wordCount: (words: number, minutes: number, selected: boolean) =>
      `${selected ? "Selected: " : ""}${words.toLocaleString("en")} ` +
      forms(words, "word", "words") +
      (minutes > 0 ? ` · ${minutes.toLocaleString("en")} min read` : ""),
    wordCountHint:
      "The words of the note, or of the selected text, and the time to read them. " +
      "The lines between --- at the top and the last line of tags are not counted.",
    pin: "Pin",
    unpin: "Unpin",
    // The open note's tags under it, each with its own remove control (ADR-0065 rule 6).
    tagsLabel: "Tags of this note",
    removeTag: (name: string) => `Remove #${name} from this note`,
    tagRemoved: (name: string, keys: boolean) =>
      `#${name} removed from this note. ${keys ? "⌘Z" : "Undo"} brings it back.`,
    insert: "Insert",
    insertTitle: "Insert pictures, PDFs or other files",
    music: "Music",
    source: "Source",
    preview: "Preview",
    opened: (path: string) => `Opened ${path}`,
    openedNoConflictCheck: (path: string, message: string) =>
      `Opened ${path}, but could not check for sync conflicts: ${message}`,
    downloading: (title: string) => `Downloading ${q(title)} from iCloud…`,
    downloaded: (title: string) => `${q(title)} is downloaded now. Pick it again to open it.`,
    renamed: (path: string) => `Renamed to ${path}`,
    notRenamed: (message: string) => `Not renamed: ${message}`,
    saved: (time: string) => `Saved ${time}`,
    notSaved: (message: string) => `Not saved: ${message}`,
    /** Why a note with text not saved yet cannot be left. */
    notSavedYet: "they are not saved yet",
    staysOpen: (why: string) => `The note stays open, so your changes are not lost: ${why}.`,
    pinnedFirst: "Pinned – listed first.",
    unpinned: "Unpinned.",
    notPinned: (message: string) => `Not pinned: ${message}`,
    notUnpinned: (message: string) => `Not unpinned: ${message}`,
    snapshotFailed: (message: string) => `Version not stored in the history: ${message}`,
    chordsUnsaved: "The note is not saved, so its chords were not rewritten.",
    chordsFailed: (message: string) => `Chords not rewritten: ${message}`,
    chordNamesLater: (message: string) =>
      `Song sheets show the new names when the note is opened again: ${message}`,
    deletedElsewhere: "This note was deleted or moved elsewhere.",
    updated: "Updated with changes from elsewhere.",
    openFirst: "Open a note first.",
    notAttached: (name: string, message: string) => `Not attached: ${name}: ${message}`,
    linkInvalid: (link: string) => `This link cannot be opened: ${link}`,
    linkFailed: (link: string, message: string) => `Cannot open ${link}: ${message}`,
  },

  music: {
    menu: "Music",
    majorKeys: "Major keys",
    minorKeys: "Minor keys",
    modes: "Modes",
    dorian: (key: string) => `${key} Dorian`,
    mixolydian: (key: string) => `${key} Mixolydian`,
    clef: {
      treble: "Treble",
      tenor: "Tenor (treble 8vb)",
      alto: "Alto",
      bass: "Bass",
    },
    template: {
      melody: "Melody with chords",
      twoVoices: "Two voices",
      choir: "Choir (SATB)",
    },
    newScore: "New score",
    metre: "Metre",
    addVoice: "Add a voice",
    lyricsLine: "Lyrics line",
    chordSymbol: "Chord symbol",
    cursorInNotes: "Put the cursor in the notes first",
    insert: "Insert",
    anotherTune: "Another tune",
    abcStandard: "ABC notation 2.1 ↗",
    voice: (n: number) => `Voice ${String(n)}`,
    tune: (n: number) => `Tune ${String(n)}`,
    playback: "Score playback",
    score: "Music score; click to edit its ABC source",
    scoreNamed: (titles: string) =>
      titles === ""
        ? "Music score; click to edit its ABC source"
        : `Music score: ${titles}; click to edit its ABC source`,
    loading: "Loading…",
    stop: "■ Stop",
    playTune: (title: string) => `▶ ${title}`,
    play: "▶ Play",
    stopTitle: (title: string) => `Stop ${title}`,
    playTitle: (title: string) => `Play ${title}`,
    noSound: {
      samples: "No sound: the piano sounds did not load. Press Play to try again.",
      slow: "No sound: getting the tune ready took too long. Press Play to try again.",
      clock: "No sound: the sound output did not start. Press Play to try again.",
      error: "No sound: the tune could not be played. Press Play to try again.",
    },
    speed: "Speed in percent of the tune's tempo",
    tempo: "Tempo",
    slower: "Slower",
    faster: "Faster",
    semitones: "Semitones the viewer adds",
    transpose: "Transpose",
    down: "Transpose down a semitone",
    up: "Transpose up a semitone",
    chords: "Chords",
    chordsTitle: "Play an accompaniment to the chord symbols",
    mute: (voice: string) => `Mute ${voice}`,
    solo: (voice: string) => `${voice} alone`,
    notEngraved: (message: string) => `Score not engraved: ${message}`,
    problems: (n: number) => `Score not engraved: ${count(n, "problem", "problems")} in the ABC`,
    at: (line: number, column: number, message: string) =>
      `Line ${String(line)}, column ${String(column)}: ${message}`,
  },

  song: {
    chorus: "Chorus",
    bridge: "Bridge",
    music: "Music:",
    words: "Words:",
    key: "Key",
    capo: "Capo",
    tempo: "Tempo",
    time: "Time",
    view: "Song sheet view",
    notShown: (message: string) => `Song sheet not shown: ${message}`,
    chordNames: "Chord names",
    chordNamesWritten: (german: boolean) =>
      `Chord names (written in ${german ? "German" : "English"})`,
    english: "B, B♭ (English)",
    german: "H, B (German)",
    lyricsOnly: " Lyrics only",
    apply: "Apply transposition",
    applyTitle: "Rewrite the chords in the note; the version before is kept in the history",
    changedMeanwhile: "The song changed meanwhile, so its chords were not rewritten.",
  },

  tags: {
    title: "Tags",
    rename: "Rename or merge",
    renameTag: (name: string) => `Rename #${name}`,
    open: (name: string) => `Open ${name}`,
    close: (name: string) => `Close ${name}`,
    indexing: "Tags appear once the index is built.",
    none: "No tags yet. Write #tag anywhere in a note.",
    untagged: "Untagged",
    combination: "Notes with all of these tags",
    /** The list shown while a tag is typed, for the screen reader. */
    suggestions: "Tag suggestions",
  },

  smart: {
    title: "Smart folders",
    new: "New smart folder",
    edit: "Edit smart folder",
    editFolder: (name: string) => `Edit ${name}`,
    moveFolder: (name: string) =>
      `Move ${name}: drag, or use the arrow keys (left and right change the level)`,
    noVault: "No vault is open",
    none: "No smart folders yet. Search, then Save, or tap New smart folder.",
    noneReadOnly: "No smart folders.",
    topLevel: "Top level",
    needName: "Give the folder a name.",
    needQuery: "Enter what the folder searches for.",
    confirmDelete: (name: string, below: number) =>
      `Delete ${q(name)}? No notes are deleted.` +
      (below > 0 ? ` Its ${forms(below, "subfolder moves", "subfolders move")} up a level.` : ""),
    sort: {
      "modified-desc": "Recently changed",
      "modified-asc": "Least recently changed",
      "created-desc": "Recently created",
      "created-asc": "Least recently created",
      "title-asc": "Title",
    },
    notChanged: (message: string) => `Smart folders not changed: ${message}`,
  },

  history: {
    title: "History",
    closeHistory: "Close history",
    compare: "Compare",
    compareWith: "Compare with",
    restore: "Restore this version",
    asNewNote: "As new note",
    versions: "Versions",
    selectVersion: "Select a version",
    notRestoredDirty: "Not restored: the note has unsaved changes or a conflict.",
    restored: (version: string) =>
      `Restored the version of ${version}; the text before is in the history.`,
    notRestored: (message: string) => `Not restored: ${message}`,
    copied: (version: string) => `Copied the version of ${version} as a new note.`,
    notCopied: (message: string) => `Not copied: ${message}`,
    notAvailable: (message: string) => `History not available: ${message}`,
    none: "No earlier versions yet. One is stored after a pause in typing and when you leave the note.",
    earlier: (n: number) => count(n, "earlier version", "earlier versions"),
    withNow: "with the note now",
    withVersion: (version: string) => `with ${version}`,
    cannotRead: (message: string) => `This version cannot be read: ${message}`,
    changesToNow: (from: string) => `Changes from ${from} to the note now`,
    changes: (from: string, to: string) => `Changes from ${from} to ${to}`,
    notCompared: (message: string) => `Not compared: ${message}`,
    removedLine: (text: string) => `Removed: ${text}`,
    addedLine: (text: string) => `Added: ${text}`,
    emptyLine: "empty line",
    unchanged: (n: number) => `… ${count(n, "unchanged line", "unchanged lines")}`,
    showThem: "Show them",
    added: "(added) ",
    removed: "(removed) ",
    same: "The two versions are the same.",
    onlyModified: "The text is the same; only the time of the last change differs.",
    onlyFrontMatter: "The text is the same; the front matter differs.",
    linesAdded: (n: number) => `${count(n, "line", "lines")} added`,
    linesRemoved: (n: number) => `${count(n, "line", "lines")} removed`,
    frontMatter: "Front matter",
    text: "Text",
  },

  folder: {
    title: "Smart folder",
    name: "Name",
    search: "Search",
    searchExample: "#radio modified:30d",
    inside: "Inside",
    order: "Order",
    delete: "Delete…",
  },

  retag: {
    newName: "New name",
    help:
      "Its subtags move along. To merge it into another tag, enter that tag. Every note changed " +
      "keeps its earlier version in its history.",
    start: "Rename",
    title: (name: string) => `Rename #${name}`,
    summary: (notes: number, tags: number) =>
      `${count(notes, "note changes", "notes change")} (${count(tags, "tag", "tags")}).`,
    folders: (n: number) => `${count(n, "smart folder changes", "smart folders change")}.`,
    captureTag: (old: string, name: string) => `Captured notes get #${name} instead of #${old}.`,
    merge: (old: string, name: string) => `#${old} is merged into #${name}, which exists already.`,
    nothing: "Nothing to change: no note has this tag spelled otherwise.",
    more: (n: number) => `and ${String(n)} more`,
    folder: (name: string, query: string, renamed: string) =>
      `Smart folder ${name}: ${query} → ${renamed}`,
    notRead: (title: string, reason: string) => `${title}: not read (${reason})`,
    renamedIn: (n: number) => `Renamed in ${count(n, "note", "notes")}.`,
    undoneIn: (n: number) => `Undone in ${count(n, "note", "notes")}.`,
    noneRenamed: "No note was renamed.",
    noneUndone: "No note was changed back.",
    foldersChanged: (n: number) => `${count(n, "smart folder", "smart folders")} changed.`,
    captureTagChanged: (name: string) => `Captured notes now get #${name}.`,
    leftAsIs: (n: number) =>
      `${count(n, "note was", "notes were")} left as ${forms(n, "it is", "they are")}:`,
    skipped: (title: string, reason: string) => `${title}: ${reason}`,
    foldersError: (message: string) => `Smart folders not changed: ${message}`,
    captureTagError: (message: string) => `Tag of captured notes not changed: ${message}`,
    undoLast: (old: string, name: string) => `Undo the rename of #${old} to #${name}`,
    renamed: (old: string, name: string) => `#${old} renamed to #${name}.`,
    undone: (old: string) => `Rename of #${old} undone.`,
    // Removing a tag from all notes (ADR-0065).
    removeAll: "Remove from all notes…",
    removeTitle: (name: string) => `Remove #${name} from all notes`,
    remove: "Remove",
    planning: "Looking through the notes…",
    removeSummary: (notes: number, tags: number) =>
      `${count(notes, "note changes", "notes change")}: ${count(tags, "tag goes", "tags go")}.`,
    words: (words: number, tags: number) =>
      words === tags
        ? `${forms(words, "It is", "They are")} part of the text, so ${forms(words, "its", "their")} ` +
          `word stays and only the # goes.`
        : `${String(words)} of them ${forms(words, "is", "are")} part of the text, so ` +
          `${forms(words, "its", "their")} word stays and only the # goes.`,
    nothingToRemove: (name: string) => `No note has #${name} itself.`,
    subtagsStay: (names: string[]) =>
      `${forms(names.length, "Its subtag stays", "Its subtags stay")}: ` +
      `${names.map((n) => `#${n}`).join(", ")}.`,
    foldersStay: (name: string, n: number) =>
      `${count(n, "smart folder searches", "smart folders search")} for #${name} and ` +
      `${forms(n, "stays as it is", "stay as they are")}.`,
    captureTagStays: (name: string) => `Captured notes will still get #${name}.`,
    folderStays: (name: string, query: string) => `Smart folder ${name}: ${query} stays`,
    removedIn: (n: number) => `Removed from ${count(n, "note", "notes")}.`,
    noneRemoved: "No note was changed.",
    undoRemoval: (name: string) => `Undo the removal of #${name}`,
    removed: (name: string) => `#${name} removed from all notes.`,
    removalUndone: (name: string) => `Removal of #${name} undone.`,
  },

  import: {
    title: "Import notes",
    from: "From",
    source: {
      appleNotes: "Apple Notes",
      simplenote: "Simplenote",
      html: "HTML files",
      markdown: "Markdown files",
      yojimbo: "Yojimbo",
      archive: "Schnipsle archive",
    },
    help: {
      appleNotes: "Two steps, because the export from Notes leaves out dates and folders:",
      appleNotesExport:
        "In Notes, open a folder, select its notes (⌘A) and choose File › Export as › Markdown. " +
        "Save them into a folder of their own inside one folder for the import, e.g. " +
        "“Schnipsle-Import”. Do this for each folder you want.",
      appleNotesChoose:
        "Choose that folder here. Schnipsle then reads the dates and folders of your notes from " +
        "Notes; macOS asks once whether it may. Nothing in Notes is changed.",
      simplenote:
        "In Simplenote, choose File › Export Notes (in the web app: Settings › Tools › Export " +
        "Notes). It saves a zip file; choose it here as it is, there is no need to unpack it.",
      simplenoteTags:
        "Tags become hashtags at the end of each note, unless the text has them already. Notes in " +
        "Simplenote’s trash go to the trash here.",
      html:
        "Choose a folder of HTML files (.html, .htm), such as web pages saved from a browser, or " +
        "a single file. Each file becomes a note, and its subfolders become tags.",
      htmlPictures:
        "Pictures saved with a page and pictures embedded in it are copied into the vault, as are " +
        "files the page links to in the folder. Pictures and links on the web stay links.",
      markdown:
        "Choose a folder of Markdown files (.md), such as notes from another editor, or a single " +
        "file. Each file becomes a note as it is, front matter included, and its subfolders " +
        "become tags. Hidden folders such as .obsidian are left out.",
      markdownPictures:
        "Pictures and files the notes link to in the folder are copied into the vault. Songs in " +
        "ChordPro (.cho, .crd, .chopro, .chordpro) become notes with their title and the song as " +
        "a chordpro block.",
      yojimbo:
        "Choose Yojimbo’s folder, the folder “Yojimbo” in your home folder. Schnipsle reads a " +
        "copy of the library, so Yojimbo may stay open, and changes nothing in it.",
      yojimboItems:
        "Each item becomes a note with its name, comments, tags and dates: PDFs and pictures " +
        "shown in the note, web archives kept and shown as a PDF made from them, bookmarks with " +
        "their address. Flagged items get #flagged. Serial numbers, encrypted items and " +
        "Yojimbo’s trash are left out.",
      archive:
        "Choose a Schnipsle archive: the zip file that Export › Schnipsle archive writes, or the " +
        "folder unpacked from it. Notes come in as they are, with their dates, their attachments " +
        "and, if the archive has it, their history.",
      archiveMatch:
        "A note this vault has already is recognised: it is updated only if the version here is " +
        "an earlier one of the archive’s, and if both changed, the archive’s version goes beside " +
        "it as a copy. Nothing here is lost; the dry run shows what happens to each note.",
    },
    yojimbo: {
      kinds: "Import",
      pdfs: "PDFs",
      images: "Pictures",
      notes: "Notes",
      webArchives: "Web archives",
      bookmarks: "Bookmarks",
      prefixLabel: "Years go below",
      prefixHelp:
        "Yojimbo tags made only of digits, such as 2019, are no tags here; they become " +
        "#year/2019 with “year”. Leave it empty to leave them out.",
    },
    readingYojimbo:
      "Reading the Yojimbo library… Each web archive is made into a PDF, which takes a moment.",
    tagsLabel: "Add tags",
    tagsExample: "#import/2026-11",
    tagsHelp:
      "Optional: tags for every imported note, separated by spaces. They go on the tag line at " +
      "the end of each note, unless the text has them already.",
    tagsAdded: (tags: string) => `Every note gets ${tags}.`,
    chooseFolder: "Choose folder…",
    chooseFile: "Choose file…",
    chooseUnpacked: "Choose unpacked folder…",
    readMetadata: "Read dates and folders from Notes",
    column: {
      note: "Note",
      import: "Import",
      where: "Where, or why not",
    },
    start: "Import",
    action: {
      add: "New",
      update: "Update",
      copy: "Copy beside",
      skip: "Skipped",
    },
    pick: {
      "apple-notes": "Choose folder…",
      simplenote: "Choose zip file…",
      html: "Choose folder…",
      markdown: "Choose folder…",
      yojimbo: "Choose Yojimbo folder…",
      "schnipsle-archive": "Choose zip file…",
    },
    reason: {
      duplicate: "In the export twice; imported once",
      changedHere: "Changed here since the last import, so kept as it is",
      notNewer: "Not changed in the source since the last import",
      noModifiedTime: "Imported before; without a modification time it is not updated",
      missing: "Imported before and deleted here since",
      inTrash: "Imported before and in the trash here",
      changedMeanwhile: "Changed here during the import, so kept as it is",
      failed: "Could not be written",
      same: "The same note is here already",
      newerHere: "Changed here since; the archive has an earlier version",
      importedBefore: "Imported from an archive before and still here",
    },
    /** An archive's note whose id only the trash here has (format.md §13.3 rule 2.3). */
    inTrashHere: "In the trash here; restore it to import it again",
    noVault: "Open a vault first: the notes are imported into it.",
    reading: "Reading the export…",
    metadataFound:
      "Dates and folders come from apple-notes-metadata.json in this folder. If you changed " +
      "notes since, read them again.",
    readAgain: "Read again from Notes",
    metadataMissing:
      "Dates and folders are still missing: without them every note gets the time of the " +
      "export, and importing again later with them would add the notes a second time.",
    readingNotes:
      "Reading your notes from Notes… This takes about half a minute for a few hundred notes.",
    readingFailed: "Reading from Notes did not work.",
    importing: "Importing…",
    importingList: "Importing… The notes not yet written are the ones listed below.",
    progress: (done: number, total: number) =>
      `${String(done)} of ${count(total, "note", "notes")}`,
    failed: (message: string) =>
      `${message}. Notes written up to then are in the vault and in its import log.`,
    added: (n: number) => `${String(n)} new`,
    intoTrash: (n: number) => `${String(n)} of them into the trash`,
    updated: (n: number) => `${String(n)} updated`,
    copies: (n: number) =>
      `${String(n)} ${forms(n, "copy beside the note here", "copies beside the notes here")}`,
    skipped: (n: number) => `${String(n)} skipped`,
    imported: (parts: string) => `Imported: ${parts}.`,
    nothing: (n: number) =>
      `Nothing to import: ${forms(n, "the note is", `all ${String(n)} notes are`)} skipped.`,
    plan: (n: number, input: string, parts: string) =>
      `${count(n, "note", "notes")} in ${input}: ${parts}. Nothing is written until you choose ` +
      `Import.`,
    newIntoTrash: "New, into the trash",
    archiveFrom: (vault: string | null, date: string) =>
      vault === null ? `Archived on ${date}.` : `From the vault ${q(vault)}, archived on ${date}.`,
    archiveAlso: (parts: string) => `It also brings ${parts}.`,
    archiveCopied: (parts: string) => `Also added: ${parts}.`,
    archiveVersions: (n: number) =>
      `${String(n)} ${forms(n, "version in the history", "versions in the history")}`,
    archiveAttachments: (n: number) => count(n, "attachment", "attachments"),
    archiveSmartFolders: (names: string[]) =>
      `the smart ${forms(names.length, "folder", "folders")} ${names.map(q).join(", ")}`,
    archiveLeftOut: (names: string[]) =>
      `Not imported, as an archive brings only notes, attachments and history: ${names.join(", ")}.`,
    archiveMismatched: (names: string[]) =>
      `Not copied, as their content does not match their name: ${names.join(", ")}.`,
    archiveTrashKnown: (n: number) =>
      `${count(n, "note", "notes")} from the archive’s trash ${forms(n, "is", "are")} known ` +
      `here and ${forms(n, "stays as it is", "stay as they are")}.`,
  },

  imports: {
    title: "Imports",
    column: {
      when: "When",
      notes: "Notes",
    },
    all: "All imports",
    undo: "Undo import",
    source: {
      "apple-notes": "Apple Notes",
      simplenote: "Simplenote",
      html: "HTML",
      markdown: "Markdown",
      yojimbo: "Yojimbo",
      "schnipsle-archive": "Schnipsle archive",
    },
    action: {
      trash: "Into the trash",
      restore: "Previous version back",
      keep: "Stays",
      missing: "Gone already",
      inTrash: "In the trash already",
    },
    openFirst: "Open a vault first.",
    noVault: "Open a vault first: its imports are listed here.",
    reading: "Reading the import logs…",
    none: "Nothing has been imported into this vault yet.",
    explain:
      "Undoing an import moves its notes to the trash, or gives notes it updated their previous " +
      "version back. Notes changed here since stay as they are.",
    added: (n: number) => `${String(n)} new`,
    updated: (n: number) => `${String(n)} updated`,
    undoneAt: (when: string) => `Undone ${when}`,
    undoButton: "Undo…",
    looking: "Looking at the notes of this import…",
    intoTrash: (n: number) => `${count(n, "note", "notes")} into the trash`,
    restored: (n: number) =>
      `${count(n, "note gets its", "notes get their")} previous version back`,
    stay: (n: number) => count(n, "note stays", "notes stay"),
    alreadyInTrash: (n: number) => `${count(n, "note is", "notes are")} in the trash already`,
    gone: (n: number) => `${count(n, "note is", "notes are")} gone already`,
    theSource: "the source",
    withTags: (from: string, tags: string) => `${from}, with ${tags}`,
    what: (input: string, source: string, when: string) =>
      `the import from ${input} (${source === "" ? "" : `${source}, `}${when})`,
    undone: (what: string, parts: string) => `Undone ${what}: ${parts}.`,
    nothing: (what: string, parts: string) => `Undoing ${what} would change nothing: ${parts}.`,
    plan: (what: string, parts: string) =>
      `Undo ${what}: ${parts}. Nothing changes until you choose Undo import.`,
    untitled: "(untitled)",
    openNote: "Open this note",
    undoing: "Undoing the import…",
  },

  /** Make a Book… (ADR-0070): links to the notes in the list, in a book note. */
  book: {
    button: "Book…",
    buttonTitle: "Make a book of the notes in the list",
    heading: "Make a book",
    about: (n: number) =>
      `A book is a note with links to other notes, in the order they are exported in. ` +
      (n === 1
        ? "A link to the one note in the list goes into it; the note itself is not changed."
        : `Links to the ${String(n)} notes in the list go into it; the notes are not changed.`),
    where: "Where the links go",
    newBook: "A new book",
    addTo: "Add to a book (a note with the tag #book)",
    title: "Title",
    book: "Book",
    make: "Make Book",
    add: "Add",
    counting: "Looking at what the book has…",
    adds: (missing: number, all: number) =>
      all === 0
        ? "The list shows no note but the book itself."
        : missing === 0
          ? `The book has ${all === 1 ? "this note" : `all ${String(all)} notes`} already.`
          : missing === all
            ? `Adds ${count(missing, "note", "notes")} at the end of the book’s list.`
            : `Adds ${count(missing, "note", "notes")} at the end of the book’s list; it has ` +
              `${String(all - missing)} already.`,
    made: (title: string, n: number) =>
      `Made the book ${q(title)} with ${count(n, "note", "notes")}.`,
    added: (title: string, n: number) =>
      `Added ${count(n, "note", "notes")} to the book ${q(title)}.`,
  },

  /** Putting the entries of a book note in order (ADR-0070). */
  arrange: {
    button: "Arrange…",
    buttonTitle: "Put the links in this note’s lists in another order",
    heading: "Arrange",
    about: "Drag the links by ≡ into the order you want, also under another heading.",
    list: "Links in this note",
    done: "Done",
    move: (name: string) => `Move ${name}: drag, or use the up and down arrow keys`,
    unnamedHeading: "(empty heading)",
    /** What is nested under an entry. */
    nested: (n: number) => `with ${String(n)} nested`,
    /** Said after a move by key. */
    moved: (place: number, all: number, heading: string | null) =>
      `${String(place)} of ${String(all)}` + (heading === null ? "" : `, under ${heading}`),
    arranged: (key: boolean) =>
      key ? "Arranged. ⌘Z takes it back." : "Arranged. Undo takes it back.",
    changed: "The note was changed meanwhile, so nothing was moved. This is its list now.",
    nothingLeft: "The note was changed meanwhile: it has no links to arrange any more.",
    impossible:
      "The links cannot be put in this order, so nothing was changed. " +
      "Is a code block left open in the note?",
    tooFew: "Arrange needs a note with at least two links to notes in a list.",
    readOnly: "This note cannot be changed here.",
  },

  export: {
    title: "Export notes",
    notes: "Notes",
    formatLabel: "Format",
    noPandoc: "Word and EPUB appear here once Pandoc is installed.",
    files: "Files",
    paper: "Page size",
    paperA4: "A4",
    paperLetter: "Letter",
    contents: "Start with a table of contents",
    pageNumbers: "Page numbers",
    attachedPages: "Pages of attached PDFs",
    keepTags: "Keep the line of tags at the end of a note",
    abcSource: "Add the ABC source under each score",
    differentColumn: "What is different in the export",
    share: "Share…",
    start: "Export…",
    startHere: "Export",
    formats: {
      html: "HTML",
      pdf: "PDF",
      odt: "OpenDocument text (ODT)",
      docx: "Word (DOCX)",
      epub: "EPUB",
    },
    throughPandoc: (format: string, version: string) => `${format}, through Pandoc ${version}`,
    problem: {
      noteNotRead: () =>
        "Could not be read, perhaps not downloaded yet, so it is not in the export",
      pictureMissing: (target: string) =>
        `Picture not found, its description is shown instead: ${target}`,
      webPictureAsLink: (target: string) => `Picture on the web, shown as a link: ${target}`,
      pictureNotConverted: (target: string) =>
        `Picture left as it is, which many programs cannot show: ${target}`,
      attachmentNotIncluded: (target: string) =>
        `Attachment not included, only the text of its link: ${target}`,
      pdfFirstPageOnly: (target: string) => `PDF with only its first page: ${target}`,
      pdfNotDownloaded: (target: string) =>
        `PDF not in the export, as iCloud has not downloaded it yet: ${target}`,
      pdfNeedsPassword: (target: string) =>
        `PDF without its pages, as it needs a password: ${target}`,
      pdfProtected: (target: string) =>
        `Only the first page of this PDF, as its protection does not allow more: ${target}`,
      pdfDamaged: (target: string) =>
        `PDF whose pages could not be added, as it could not be read: ${target}`,
      pdfTooLarge: (target: string) =>
        `Only the first page of this PDF, as the attached PDFs are too large together: ${target}`,
      noteNotExported: (target: string) =>
        `Link to a note not in this export; only its text stays: ${target}`,
      noteInOtherFile: (target: string) =>
        `Link to a note in another file; only its text stays: ${target}`,
      scoreNotEngraved: (target: string) =>
        `Score shown as its ABC source, as it could not be engraved: ${target}`,
      bookNoteInTrash: (target: string) =>
        `Link to a note in the trash, left out of the book; only its text stays: ${target}`,
      bookNoteNotThere: (target: string) =>
        `Link to a note that is not there, left out of the book: ${target}`,
      bookTitleNotUnique: (target: string) =>
        `Link to a title several notes have, left out of the book: ${target}`,
    },
    numbered: (n: number, shown: string, more: number) =>
      `${count(n, "file", "files")} got a number, as ${forms(n, "its name was", "their names were")} ` +
      `already taken: ${shown}${more > 0 ? ` and ${String(more)} more` : ""}.`,
    thisNote: (title: string) => `This note: ${title}`,
    asBook: (title: string, n: number) =>
      `This note as a book: ${title}, then the ${count(n, "note", "notes")} it links to`,
    bookContents: "Start with a table of contents (a book always has one)",
    noNote: "This note (none is open)",
    listIsTrash: "The notes in the list (it shows the trash now)",
    allNotes: (n: number) => `All notes in the list (${count(n, "note", "notes")})`,
    listNotes: (label: string, n: number, inTrash: number) =>
      `${label} (${count(n, "note", "notes")}${inTrash > 0 ? `, without ${String(inTrash)} in the trash` : ""})`,
    oneDocument: "One document",
    oneFile: "One file",
    perNoteFolderCopies: "One file per note, in a folder with copies of their attachments",
    perNoteFolder: "One file per note, in a folder",
    perNoteZipCopies: "One file per note, in a zip archive with copies of their attachments",
    perNoteZip: "One file per note, in a zip archive",
    folderCopies: "In a folder, with copies of its attachments",
    zipCopies: "In a zip archive, with copies of its attachments",
    unsaved: (title: string) =>
      `${q(title)} has changes that are not saved. The export holds the version last saved.`,
    noVault: "Open a vault first: the notes are exported from it.",
    pandocMissing: "Word and EPUB appear here once Pandoc is installed.",
    pandocFails: (problem: string) =>
      `Word and EPUB need Pandoc. ${problem}. Choose another one in Settings.`,
    notesGone: "These notes are no longer there.",
    engraving: (done: number, total: number) =>
      `Engraving scores: ${String(done)} of ${String(total)}…`,
    exporting: (n: number) => `Exporting ${count(n, "note", "notes")}…`,
    failed: (message: string) => `${message}. Files written up to then stay where they are.`,
    nothing: "Nothing was exported.",
    sharedOne: (name: string) =>
      `Exported ${q(name)}. Share it to save it in Files, send it or print it.`,
    sharedFolder: (n: number, name: string) =>
      `Exported ${count(n, "file", "files")} into the folder ${q(name)}. Share it to save it ` +
      `in Files or send it.`,
    sharedZip: (n: number, name: string) =>
      `Exported ${count(n, "file", "files")} into the zip archive ${q(name)}. Share it to save ` +
      `it in Files or send it.`,
    toShareOne: (name: string) => `Exported ${q(name)} to share.`,
    toShareFolder: (n: number, name: string) =>
      `Exported ${count(n, "file", "files")} into the folder ${q(name)} to share.`,
    toShareZip: (n: number, name: string) =>
      `Exported ${count(n, "file", "files")} into the zip archive ${q(name)} to share.`,
    intoZip: (n: number, to: string) => `Exported ${count(n, "file", "files")} into ${to}.`,
    toOne: (to: string) => `Exported to ${to}.`,
    toFolder: (n: number, to: string) => `Exported ${count(n, "file", "files")} to ${to}.`,
    different: (n: number) => ` ${count(n, "thing is", "things are")} different from the notes:`,
    warning: {
      linksMissed: (title: string, n: number) =>
        `${title}: ${count(n, "link", "links")} could not be put back`,
      linksFailed: (title: string, error: string) => `${title}: links could not be added: ${error}`,
      pageNumbersFailed: (title: string, error: string) =>
        `${title}: page numbers could not be added: ${error}`,
      attachedPagesAtEnd: (title: string, n: number) =>
        `${title}: the pages of ${count(n, "attached PDF", "attached PDFs")} are at the end of ` +
        `the document, as the end of the note was not found`,
      attachedPagesFailed: (title: string, error: string) =>
        `${title}: the pages of the attached PDFs could not be added: ${error}`,
      svgOnly: (title: string, description: string | null) =>
        `${title}: ${description === null ? "An SVG drawing" : `The SVG drawing ${q(description)}`} ` +
        `is in the document as SVG only, which Word before 2016 and some other programs do not ` +
        `show. With rsvg-convert installed (on a Mac: brew install librsvg), a PNG copy is added ` +
        `for them.`,
      converter: (title: string, message: string) => `${title}: ${message}`,
    },
    showInFinder: "Show in Finder",
    showInFolder: "Show in folder",
    // Print (ADR-0059): the same dialog, making one PDF for the print panel.
    printTitle: "Print notes",
    print: "Print…",
    printInstead: "Print…",
    preparing: (n: number) => `Preparing ${count(n, "note", "notes")} for printing…`,
    printed: "Printed.",
    notPrinted: "Not printed.",
    printUnavailable: "Printing is not available on this computer yet.",
    // The Schnipsle archive (ADR-0061): the vault's own files in a zip.
    archiveFormat: "Schnipsle archive (to move or back up notes)",
    archiveAbout:
      "An archive holds the notes as they are, with their attachments, in a zip file. " +
      "Unpacked, it is a vault Schnipsle can open.",
    archiveHistory: "With the history (the earlier versions of the notes)",
    archiveTrash: "With the trash",
    wholeVault: (name: string) => `The whole vault ${q(name)}, as a backup`,
    downloading: (n: number) => `Waiting for ${count(n, "file", "files")} from iCloud…`,
    archiving: (done: number, total: number) =>
      `Writing the archive: ${size(done)} of ${size(total)}…`,
    archived: (n: number, bytes: number, to: string) =>
      `Archived ${count(n, "note", "notes")} into ${to} (${size(bytes)}).`,
    archivedShared: (n: number, bytes: number, name: string) =>
      `Archived ${count(n, "note", "notes")} into ${q(name)} (${size(bytes)}). Share it to ` +
      `save it in Files or send it.`,
    archivedToShare: (n: number, bytes: number, name: string) =>
      `Archived ${count(n, "note", "notes")} into ${q(name)} (${size(bytes)}) to share.`,
    leftOut: (path: string) =>
      `Not in the archive, as it is no ordinary file (such as a symbolic link): ${path}`,
    archiveFailed: (message: string) => `${message}. The archive was not written.`,
    preparingArchive: "Looking at what goes into the archive…",
    archiveLinks: (n: number) =>
      ` ${count(n, "link leads", "links lead")} to what the archive does not hold, ` +
      `${forms(n, "which stays", "which stay")} as written:`,
    archiveProblem: {
      noteNotExported: (target: string) => `Link to a note not in the archive: ${target}`,
      attachmentNotIncluded: (target: string) =>
        `Link to a file that is no attachment, not in the archive: ${target}`,
    },
  },

  /** Files put into a note whose text could go in as text (Insert, a drop, a paste). */
  insert: {
    title: (names: string[]) =>
      names.length === 1
        ? `Insert the text of ${q(names[0] ?? "")}?`
        : `Insert the text of ${String(names.length)} files?`,
    text: (n: number) =>
      `${n === 1 ? "It is" : "They are"} plain text. Insert Text puts the text into the note; ` +
      `Attach as Link keeps the ${n === 1 ? "file" : "files"} beside the note and links ` +
      `${n === 1 ? "it" : "them"}.`,
    asText: "Insert Text",
    asLink: "Attach as Link",
  },

  /** Quick capture (ADR-0064): notes from the clipboard and from files. */
  capture: {
    /** The title of a note made only of pictures from the clipboard. */
    untitled: (when: Date) =>
      `Clipboard ${when.toLocaleString("en-GB", { dateStyle: "medium", timeStyle: "short" })}`,
    /** The name of a picture from the clipboard, before its extension. */
    picture: "Picture",
    making: "Making notes…",
    manyTitle: (n: number) => `Make ${String(n)} notes?`,
    manyText: (n: number) =>
      `Each of the ${String(n)} files becomes a note of its own, with the tag of captured notes.`,
    makeThem: "Make Notes",
    made: (title: string) => `Made the note ${q(title)}.`,
    madeMany: (n: number) => `Made ${count(n, "note", "notes")}.`,
    alsoIn: (titles: string[]) => `Its file is already in ${titles.map(q).join(", ")}.`,
    someKnown: (n: number) =>
      `${count(n, "of them has a file", "of them have files")} the vault had already.`,
    folders: (names: string[]) => `Folders are not taken: ${names.join(", ")}.`,
    failed: (list: string) => `Not made into notes: ${list}.`,
    failure: (name: string, message: string) => `${name} (${message})`,
    noneMade: "No notes made.",
    /** Above the list, as the iPhone shows no status line there. */
    sharedWaiting: (list: string) =>
      `Shared to Schnipsle, but not yet made into notes: ${list}. ` +
      "Nothing is lost: Schnipsle tries again each time you open it.",
    noVault: "Open a vault first; the files are kept until then.",
    servedNoVault: "Open a vault first; what Services sent is kept until then.",
  },

  /** The quick entry panel (ADR-0064 rule 6), and what the main window says about it. */
  quickEntry: {
    /** The sheet on the iPhone and iPad; the Mac's panel has a window title. */
    sheetTitle: "Quick Entry",
    close: "Close",
    linkWaits: "A link brought a new entry. It opens once a vault is open.",
    titleLabel: "Title",
    titlePlaceholder: "Title",
    textLabel: "Text",
    textPlaceholder: "Text",
    urlLabel: "Link",
    tags: "Tags",
    files: "Files",
    drop: "Drop files here, or",
    addFiles: "Add Files…",
    remove: (name: string) => `Remove ${q(name)}`,
    discard: "Discard",
    discardAsk: "Discard the title, text and files?",
    discardYes: "Discard",
    discardNo: "Keep",
    save: "Save",
    saveTitle: "Save as a note (⌘Return)",
    into: (vault: string) => `Saved as a note in ${q(vault)}.`,
    noVault: "Open a vault in Schnipsle to save; this entry is kept until then.",
    readOnly: (why: string) => `The vault is open read-only. ${why}`,
    notSaved: (message: string) => `Not saved: ${message}`,
    notKept: (message: string) => `This entry could not be kept for later: ${message}`,
    notAdded: (name: string, message: string) => `${q(name)} was not added: ${message}`,
    folders: (names: string[]) => `Folders are not taken: ${names.join(", ")}.`,
    saved: (title: string) => `Saved ${q(title)} from Quick Entry.`,
    linkNotTaken:
      "A link brought a new entry, but this one is not saved yet. " +
      "Save or discard it, then open the link again.",
  },

  settings: {
    vault: "This vault",
    retention: "Earlier versions of a note",
    keepAllBefore: "Keep every version for",
    keepAllAfter: "days,",
    keepDailyBefore: "then one a day until",
    keepDailyAfter: "days, then one a week.",
    removeThem: "Remove them",
    keepThem: "Keep them",
    chords: "Chord names in song sheets",
    chordsEnglish: "English: B and B♭",
    chordsGerman: "German: H and B",
    captureTag: "Tag of captured notes",
    captureTagHint:
      "Notes made from the clipboard or from files get this tag, so they can be sorted later. " +
      "Leave it empty for none.",
    device: "This Mac",
    deviceHint: "Saved on this Mac only.",
    pandoc: "Pandoc, for Word and EPUB",
    pandocPick: "Choose Program…",
    pandocFind: "Find It Automatically",
    updates: "Check for updates once a day",
    updatesHint:
      "Schnipsle then asks GitHub whether a newer version exists. It sends nothing else.",
    quickEntry: "Quick Entry",
    shortcut: "Shortcut",
    shortcutNone: "None",
    shortcutTyping: "Type the shortcut",
    shortcutClear: "Remove",
    shortcutHint:
      "Opens the quick entry panel from any app. Click the field and type the keys: Control " +
      "or Option, with any of Shift and Command.",
    shortcutProblem: (problem: string) => `It does not open the panel now: ${problem}`,
    invalid: (written: string, name: string, valid: string) =>
      `The vault's settings file has ${q(written)} for ${name}, which is not ${valid}; the ` +
      `default applies.`,
    keepingAll: "keeping every version",
    keepingDaily: "keeping one a day",
    wholeDays: "a whole number of days",
    chordNames: "the chord names",
    chordValues: "“english” or “german”",
    captureTagName: "the tag of captured notes",
    captureTagValues: "a tag or nothing",
    extended: (days: number) =>
      `One a day is kept until ${count(days, "day", "days")}, as every version is kept that long.`,
    defaults: (all: number, daily: number) =>
      `Defaults: every version for ${count(all, "day", "days")}, one a day until ` +
      `${count(daily, "day", "days")}.`,
    pandocFails: (path: string, problem: string) =>
      `${path} does not run: ${problem}. Word and EPUB are not offered.`,
    pandocMissing: "Not found. Install Pandoc (for example with Homebrew) or choose the program.",
    pandocFound: (version: string, path: string) => `Pandoc ${version}, found at ${path}`,
    pandocChosen: (version: string, path: string) => `Pandoc ${version}, chosen at ${path}`,
    noVault: "Open a vault to see its settings.",
    readOnly: (why: string) =>
      `The vault is open read-only, so its settings cannot be changed. ${why}`,
    inVault: "Saved in the vault, so they apply on every device that opens it.",
    vaultUnreadable: (message: string) => `The vault's settings cannot be read: ${message}`,
    deviceUnreadable: (message: string) => `This Mac's settings cannot be read: ${message}`,
    notSaved: (message: string) => `Not saved: ${message}`,
    needDays: "Enter a whole number of days.",
    removes: (versions: number, notes: number) =>
      `This removes ${count(versions, "earlier version", "earlier versions")} of ` +
      `${count(notes, "note", "notes")} for good, on every device.`,
  },

  // Settings › Licences, Help › Third-Party Licences (ADR-0054).
  licences: {
    title: "Licences",
    hint:
      "Schnipsle is open source, under the Apache License 2.0. It is built with the work of " +
      "others, under their own licences.",
    open: "Show the licences",
    dialogTitle: "Third-party licences",
  },

  /** Updates of the Mac app (ADR-0036): the banner after a check, and the dialog. */
  updates: {
    available: (version: string) => `Schnipsle ${version} is available.`,
    show: "Show",
    title: (version: string) => `Schnipsle ${version}`,
    youHave: (current: string) =>
      `You have version ${current}. Install the new version? Schnipsle restarts only when you ` +
      `say so.`,
    notes: "What’s new",
    noNotes: "This version came without notes.",
    install: "Install",
    later: "Later",
    downloading: "Downloading…",
    installed: (version: string) =>
      `Version ${version} is installed and runs after a restart. The open note is saved first.`,
    restart: "Restart Now",
    checking: "Looking for updates…",
    upToDateTitle: "No update",
    upToDate: (current: string) => `Schnipsle ${current} is the newest version.`,
    failedTitle: "Updates",
    ok: "OK",
  },

  diagnostics: {
    title: "Diagnostics",
    hint:
      "How long this app's steps took since it started, how much memory it uses, and how " +
      "scores played. Kept in memory only: nothing is saved or sent.",
    refresh: "Refresh",
    copy: "Copy",
    copied: "Copied.",
    notCopied: "Not copied. Select the text below and copy it.",
    nothing: "Nothing measured yet.",
    unreadable: (message: string) => `The measurements cannot be read: ${message}`,
    app: (version: string, device: string | null, system: string) =>
      `Schnipsle ${version}${device === null ? "" : ` on ${device}`}, ${system}`,
    memory: (now: string, peak: string | null) =>
      peak === null ? `Memory: ${now}` : `Memory: ${now}, at most ${peak}`,
    noMemory: (why: string) => `Memory not measured: ${why}`,
    megabytes: (mb: string) => `${mb} MB`,
    ms: (ms: string) => `${ms} ms`,
    summary: (n: number, median: string, slowest: string) =>
      `${count(n, "time", "times")}; median of the last ones ${median}, slowest ${slowest}`,
    kind: {
      start: "Start, until the note list shows",
      openVault: "Opening the vault",
      indexSync: "Index sync",
      allNotes: "All notes",
      allNotesUi: "All notes, until shown",
      tagFolders: "Tag folders",
      notesInTags: "Notes of a tag folder",
      notesInTagsUi: "Notes of a tag folder, until shown",
      smartFolder: "Notes of a smart folder",
      smartFolderUi: "Notes of a smart folder, until shown",
      search: "Search",
      searchUi: "Search, until shown",
      readNote: "Reading a note",
      readNoteUi: "Opening a note, until shown",
      export: "Export",
    } as Record<string, string>,
    detail: {
      notes: (n: number) => count(n, "note", "notes"),
      folders: (n: number) => count(n, "folder", "folders"),
      query: (query: string) => `for ${q(query)}`,
      kilobytes: (kb: number) => `${String(kb)} KB`,
      read: (n: number) => `${String(n)} read`,
      removed: (n: number) => `${String(n)} removed`,
      format: (format: string) => format.toUpperCase(),
    },
    sound: {
      title: "Playing scores",
      nothing: "No score played since the app started.",
      outcome: {
        played: "Played",
        retried: "Played after loading the sounds again",
        restarted: "Played after starting the sound output again",
        stopped: "Stopped before it sounded",
        samples: "No sound: the sounds did not load",
        slow: "No sound: not ready in time",
        clock: "No sound: the sound output did not start",
        error: "No sound: an error",
      } as Record<string, string>,
      line: (time: string, outcome: string, ms: string) => `${time}: ${outcome}, after ${ms}`,
      context: (state: string, rate: number, detail: string) =>
        `audio ${state}, ${String(rate)} Hz; ${detail}`,
    },
  },
};

export type Strings = typeof en;
