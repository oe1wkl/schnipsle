// SPDX-License-Identifier: Apache-2.0
// Development playground for the window and its columns (ui/dev/window.html,
// ADR-0068), without Tauri: the app's page and its main module, with a
// stand-in for Tauri's IPC that keeps made-up notes in memory. Parameters:
// `?notes=2000` for that many notes (300 without it), `?ios` as on the iPhone
// and iPad. A menu command comes from the console: `menu("toggle-sidebar")`.
// The View menu's text is shown in the page title.
import type { NoteEntry, SearchHit, TrashedNote } from "../types";

const params = new URLSearchParams(location.search);
const TAGS = ["radio", "garden", "recipes", "travel", "house", "music", "books", "papers"];
const WORDS =
  "the antenna needs a longer mast before winter so measure the garden and ask about the permit first";

interface Made extends NoteEntry {
  text: string;
  tag: string | null;
}
const day = 86_400_000;
/** A long note with headings, for the outline: "Note 1". */
const LONG = Array.from({ length: 12 }, (_, n) =>
  [
    `## Part ${String(n + 1)}: *${WORDS.split(" ")[n + 1] ?? ""}* and [more](more.md)`,
    WORDS,
    `### Details of part ${String(n + 1)}`,
    ...Array.from({ length: 4 }, () => WORDS),
  ].join("\n\n"),
).join("\n\n");
const notes: Made[] = Array.from({ length: Number(params.get("notes") ?? "300") }, (_, n) => {
  const tag = n % 9 === 8 ? null : (TAGS[n % TAGS.length] ?? null);
  const words = WORDS.split(" ");
  const from = n % words.length;
  const text = [...words.slice(from), ...words.slice(0, from)].join(" ");
  const title =
    n % 7 === 3
      ? `A long title that needs a second line in the list ${String(n)}`
      : `Note ${String(n)}`;
  const excerpt = n % 11 === 5 ? "" : text;
  return {
    path: `note-${String(n)}.md`,
    title,
    modifiedMs: Date.now() - n * day * 0.4,
    createdMs: Date.now() - (n + ((n * 37) % 100) + 1) * day,
    available: n % 23 !== 22,
    pinned: n === 4,
    excerpt,
    tag,
    text: `# ${title}\n\n${excerpt}\n\n${n === 1 ? `${LONG}\n\n` : ""}${tag === null ? "" : `#${tag}`}\n`,
  };
});
/** Book notes, as Make a Book… writes them (ADR-0070). */
const bookNote = (path: string, title: string, text: string): Made => ({
  path,
  title,
  modifiedMs: Date.now(),
  createdMs: Date.now(),
  available: true,
  pinned: false,
  excerpt: "",
  tag: "book",
  text,
});
if (!params.has("nobooks"))
  notes.push(
    bookNote(
      "songbook.md",
      "Songbook",
      `# Songbook\n\n${Array.from(
        { length: 30 },
        (_, i) =>
          `${i % 12 === 9 ? `\n## Part ${String((i - 9) / 12 + 1)}\n\n` : ""}- [${i === 4 ? "A song with a title much longer than its row, to see where it is cut off" : `Note ${String(i)}`}](note-${String(i)}.md)\n`,
      ).join("")}\n#book\n`,
    ),
  );
const lacks = (args: Record<string, unknown>): NoteEntry[] => {
  const book = notes.find((n) => n.path === args["path"]);
  return (args["notes"] as NoteEntry[]).filter(
    (n) => n.path !== book?.path && book?.text.includes(`(${n.path})`) !== true,
  );
};
const folders = Array.from({ length: 6 }, (_, n) => ({
  id: `f${String(n)}`,
  name: `Smart folder ${String(n + 1)}`,
  query: TAGS[n] ?? "",
  parent: null,
  sort: n === 1 ? "created-desc" : "modified-desc",
  depth: 0,
}));
const trashed: TrashedNote[] = [
  { key: "old", title: "Old note", originalPath: "notes/old.md", deleted: "2026-12-01T10:00:00Z" },
];

const entry = ({
  path,
  title,
  modifiedMs,
  createdMs,
  available,
  pinned,
  excerpt,
}: Made): NoteEntry => ({
  path,
  title,
  modifiedMs,
  createdMs,
  available,
  pinned,
  excerpt,
});
const byDate = (a: NoteEntry, b: NoteEntry, sort: unknown): number =>
  (String(sort).startsWith("created") ? b.createdMs - a.createdMs : b.modifiedMs - a.modifiedMs) *
  (String(sort).endsWith("-asc") ? -1 : 1);
const sorted = (found: Made[], sort: unknown): NoteEntry[] =>
  found
    .map(entry)
    .sort(
      (a, b) =>
        Number(b.pinned) - Number(a.pinned) ||
        (sort === "title" ? a.title.localeCompare(b.title) : byDate(a, b, sort)),
    );
/** In a smart folder's order (`FolderSort`), without the pinned notes first. */
const inOrder = (found: Made[], sort: unknown): Made[] =>
  [...found].sort((a, b) => {
    if (sort === "title-asc") return a.title.localeCompare(b.title);
    return byDate(a, b, sort);
  });
const hit = (note: Made, word: string): SearchHit => ({
  ...entry(note),
  snippet:
    word === ""
      ? []
      : [
          { text: "… before ", hit: false },
          { text: word, hit: true },
          { text: " and after …", hit: false },
        ],
  snippetFrom: null,
  snippetPage: null,
  snippetPagesFound: null,
  inTrash: false,
});
const withTag = (tag: string): Made[] => notes.filter((n) => n.tag === tag);

const ENTRY = /^- \[(.*)\]\(.*\)$/;
/** The entries and headings of a note, as `arrange::rows` gives them. */
function rowsOf(
  text: string,
): { kind: string; id?: number; level?: number; text: string; nested?: number }[] {
  let id = 0;
  return text.split("\n").flatMap((line): ReturnType<typeof rowsOf> => {
    const entry = ENTRY.exec(line);
    if (entry)
      return [{ kind: "entry", id: id++, text: entry[1] ?? "", nested: id % 7 === 0 ? 2 : 0 }];
    return line.startsWith("## ") ? [{ kind: "heading", level: 2, text: line.slice(3) }] : [];
  });
}

function answer(cmd: string, args: Record<string, unknown> = {}): unknown {
  switch (cmd) {
    case "exports_are_shared":
      return params.has("ios");
    case "restore_vault":
      return { kind: "vault", name: "Playground", path: "/vault", place: null, readOnly: null };
    case "list_notes":
      return sorted(notes, args["sort"]);
    case "notes_in_tags": {
      const [key] = args["keys"] as string[];
      return sorted(
        key === undefined ? notes.filter((n) => n.tag === null) : withTag(key),
        args["sort"],
      );
    }
    case "tag_folders":
      return (args["keys"] as string[]).length > 0
        ? []
        : TAGS.map((name) => ({ keys: [name], name, kind: "tag", count: withTag(name).length }));
    case "suggest_tags":
      return TAGS.filter((name) => name.startsWith((args["typed"] as string).toLowerCase())).map(
        (name) => ({ name, count: withTag(name).length }),
      );
    case "untagged_count":
      return notes.filter((n) => n.tag === null).length;
    case "list_smart_folders":
      // Copies, as they are over the bridge.
      return { folders: folders.map((f) => ({ ...f })), readOnly: null };
    case "smart_folder_counts":
      return (args["queries"] as string[]).map((q) => withTag(q).length);
    case "smart_folder_notes":
      return inOrder(withTag(args["query"] as string), args["sort"]).map((n) => hit(n, ""));
    case "sort_smart_folder": {
      const folder = folders.find((f) => f.id === args["id"]);
      if (!folder) throw new Error("no such folder");
      // One folder that cannot be changed, to see a failure.
      if (folder.id === "f5") throw new Error("the file is read-only");
      folder.sort = args["sort"] as string;
      return null;
    }
    case "make_book": {
      const { title, notes: chosen } = args as { title: string; notes: NoteEntry[] };
      const links = chosen.map((n) => `- [${n.title}](${n.path})\n`).join("");
      const text = `# ${title}\n\n${links}\n#book\n`;
      notes.unshift(bookNote(`book-${String(notes.length)}.md`, title, text));
      return { path: notes[0]?.path, saved: { text, hash: "h" } };
    }
    case "missing_in_book":
      return lacks(args).length;
    case "add_to_book": {
      const book = notes.find((n) => n.path === args["path"]);
      const missing = lacks(args);
      const links = missing.map((n) => `- [${n.title}](${n.path})\n`).join("");
      if (book) book.text = book.text.replace("\n#book", `${links}\n#book`);
      return missing.length;
    }
    // Arrange…, for notes with simple lists: one line for each entry.
    case "count_book_entries":
      return rowsOf(args["text"] as string).filter((r) => r.kind === "entry").length;
    case "book_entries":
      return rowsOf(args["text"] as string);
    case "arrange_book_entries": {
      const { text, sections } = args as { text: string; sections: number[][] };
      const lines = text.split("\n").filter((l) => ENTRY.test(l));
      let section = 0;
      const put = (): string[] => (sections[section++] ?? []).map((id) => lines[id] ?? "");
      const [title = "", ...rest] = text.replace(/^- \[.*\n/gm, "").split(/^(?=## |#book)/m);
      return [title, ...rest]
        .map((part) =>
          part.startsWith("#book") ? part : `${part.trim()}\n\n${put().join("\n")}\n\n`,
        )
        .join("");
    }
    case "search_notes": {
      const word = args["query"] as string;
      const found = notes.filter((n) => n.text.includes(word));
      const sort = args["sort"] ?? null;
      return (sort === null ? found.slice(0, 200) : inOrder(found, sort)).map((n) => hit(n, word));
    }
    case "read_note": {
      const note = notes.find((n) => n.path === args["path"]);
      if (!note) throw new Error("no such note");
      // Not on this device until asked for, and then after three seconds.
      if (!note.available)
        // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the core's errors come
        throw {
          kind: "notDownloaded",
          message: `Not downloaded yet: ${note.path}`,
          name: note.path,
        };
      const { path, title, text } = note;
      return { path, title, text, hash: "h", conflicts: [], conflictsError: null };
    }
    case "download_note": {
      const note = notes.find((n) => n.path === args["path"]);
      window.setTimeout(() => {
        if (note) note.available = true;
      }, 3000);
      return null;
    }
    case "rename_after_edit":
      return args["path"];
    case "save_note":
      return { text: args["text"], hash: "h" };
    case "count_words": {
      // Roughly as the core does it (word_count.rs).
      const [from, to] = (args["selected"] as [number, number] | null) ?? [0, undefined];
      const text = (args["text"] as string).slice(from, to).replace(/\n#\w+\n$/, "");
      const words = text.split(/\s+/).filter((word) => /[\p{L}\p{N}]/u.test(word)).length;
      return { words, minutes: words === 0 ? 0 : Math.max(1, Math.round(words / 200)) };
    }
    case "extract_tags":
      return [...(args["markdown"] as string).matchAll(/#(\w+)/g)].map((m) => ({
        name: m[1],
        key: m[1],
      }));
    case "list_trash":
      return trashed;
    case "read_trashed_note":
      return "# Old note\n\nIt was here before.\n";
    case "stray_notes":
      return { items: [], notes: 0, notDownloaded: [] };
    case "capture_shared":
    case "capture_served":
    case "capture_given_files":
      return new Promise(() => undefined); // nothing given: never answered
    case "sidebar_shown":
      document.title = args["shown"] === true ? "Hide Sidebar" : "Show Sidebar";
      return null;
    default:
      return null;
  }
}

// Events: `listen` hands over a callback's number, `menu` calls it.
const callbacks = new Map<number, (event: unknown) => void>();
const listeners = new Map<string, number>();
let next = 1;
Object.assign(window, {
  menu: (payload: string) => {
    callbacks.get(listeners.get("menu") ?? 0)?.({ event: "menu", id: 0, payload });
  },
  __TAURI_INTERNALS__: {
    transformCallback: (callback: (event: unknown) => void) => {
      callbacks.set(next, callback);
      return next++;
    },
    invoke: (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "plugin:event|listen")
        listeners.set(args?.["event"] as string, args?.["handler"] as number);
      return new Promise((resolve) => {
        resolve(answer(cmd, args));
      });
    },
  },
});

const page = new DOMParser().parseFromString(
  await (await fetch("/index.html")).text(),
  "text/html",
);
document.body.replaceChildren(...page.body.childNodes);
await import("../main");
