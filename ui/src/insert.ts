// SPDX-License-Identifier: Apache-2.0
// Files put into a note (Insert, a drop, a paste): pictures and PDFs are
// stored as attachments and shown, other files linked (format.md §5.5, §6).
// A file of plain text, such as a `.txt`, `.md` or a program's source, can
// instead go into the note as its text: Schnipsle asks which. Prose and
// Markdown go in as they are; other text goes into a code block named after
// its language, so that `#include` or `*` stay what they are.
import { el } from "./dom";
import { t } from "./strings";

/** Files shown in the note, never offered as text (the core's `SHOWN_EXTENSIONS`). */
const SHOWN = new Set(["avif", "gif", "heic", "jpeg", "jpg", "pdf", "png", "svg", "webp"]);
/** Text that goes into the note as it is. */
const PROSE = new Set(["md", "markdown", "txt", "text"]);
/** Larger text is only linked: a note of megabytes is hard to edit. */
const MAX_TEXT_BYTES = 1_000_000;
/** The name of a code block's language, where it differs from the extension. */
const LANGUAGE: Record<string, string> = {
  cc: "cpp",
  cxx: "cpp",
  h: "c",
  hpp: "cpp",
  js: "javascript",
  mjs: "javascript",
  py: "python",
  rb: "ruby",
  rs: "rust",
  sh: "bash",
  ts: "typescript",
  yml: "yaml",
  zsh: "bash",
};

/** A file's extension in lower case, without the dot; "" if it has none. */
function extensionOf(name: string): string {
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
}

/** The file's text if it is plain text Schnipsle may insert: UTF-8, no NUL, not too large. */
export async function plainText(file: File, name: string): Promise<string | null> {
  if (SHOWN.has(extensionOf(name)) || file.size > MAX_TEXT_BYTES) return null;
  const bytes = new Uint8Array(await file.arrayBuffer());
  if (bytes.includes(0)) return null;
  try {
    return new TextDecoder("utf-8", { fatal: true, ignoreBOM: false }).decode(bytes);
  } catch {
    return null;
  }
}

/** The Markdown that puts `text`, from the file `name`, into a note. */
export function asMarkdown(name: string, text: string): string {
  const body = text.replace(/\r\n?/g, "\n").replace(/\n+$/, "");
  const ext = extensionOf(name);
  if (PROSE.has(ext)) return body;
  // A fence longer than any run of backticks in the text.
  const longest = Math.max(2, ...Array.from(body.matchAll(/`+/g), (m) => m[0].length));
  const fence = "`".repeat(longest + 1);
  const language = LANGUAGE[ext] ?? ext;
  return `${fence}${language}\n${body}\n${fence}`;
}

const dialog = el("insert-dialog") as HTMLDialogElement;
const dialogTitle = el("insert-title");
const dialogText = el("insert-text");
const asText = el("insert-as-text") as HTMLButtonElement;
const asLink = el("insert-as-link") as HTMLButtonElement;

/** Asks whether the text files `names` go in as text or as links; `null` cancels. */
export function textOrLink(names: string[]): Promise<"text" | "link" | null> {
  dialogTitle.textContent = t.insert.title(names);
  dialogText.textContent = t.insert.text(names.length);
  return new Promise((resolve) => {
    let answer: "text" | "link" | null = null;
    const onText = (): void => {
      answer = "text";
      dialog.close();
    };
    const onLink = (): void => {
      answer = "link";
      dialog.close();
    };
    asText.addEventListener("click", onText);
    asLink.addEventListener("click", onLink);
    dialog.addEventListener(
      "close",
      () => {
        asText.removeEventListener("click", onText);
        asLink.removeEventListener("click", onLink);
        resolve(answer);
      },
      { once: true },
    );
    dialog.showModal();
  });
}
