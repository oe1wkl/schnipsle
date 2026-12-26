// SPDX-License-Identifier: Apache-2.0
// Note editor: CodeMirror 6 with inline live preview and a plain-source mode (ADR-0007).
//
// The editor never rewrites Markdown on its own. Live preview only hides markers
// and draws widgets; the document stays exactly what the user typed. The only
// programmatic edit, `replaceFrontMatter`, takes in front matter the core wrote
// on save, and it is kept out of the undo history.

import { defaultKeymap, history, historyKeymap, redo, undo } from "@codemirror/commands";
import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { yamlFrontmatter } from "@codemirror/lang-yaml";
import { HighlightStyle, syntaxHighlighting, syntaxTree } from "@codemirror/language";
import {
  Annotation,
  Compartment,
  EditorState,
  type Extension,
  Facet,
  type Range,
  StateEffect,
  StateField,
  Transaction,
  type TransactionSpec,
} from "@codemirror/state";
import {
  Decoration,
  type DecorationSet,
  drawSelection,
  EditorView,
  keymap,
  placeholder,
  ViewPlugin,
  type ViewUpdate,
  WidgetType,
} from "@codemirror/view";
import type { SyntaxNode } from "@lezer/common";
import { tags as t } from "@lezer/highlight";
import { scorePreview } from "./score";
import { type PdfHost, pdfHostOf, pdfPreview, shownPdf } from "./pdf";
import { byControl } from "./by-control";
import { createFinder, showsMatch } from "./find";
import {
  type FoldCommand,
  goToHeading,
  headingFolding,
  type OutlineEntry,
  outlineOf,
  runFold,
} from "./folding";
import { straightInCode } from "./code-typing";
import { type TagSource, tagSuggestions } from "./tag-suggestions";
import { type WordCounter, wordCounting } from "./word-count";
import { t as strings } from "./strings";
import { forgetSongSheets, type SongHost, songHost, songPreview } from "./song";

export type EditorMode = "live" | "source";

export interface NoteEditor {
  /** The complete note text. */
  text(): string;
  /** Shows a note; starts a fresh undo history. */
  load(text: string): void;
  setEnabled(enabled: boolean): void;
  setMode(mode: EditorMode): void;
  focus(): void;
  cursorToEnd(): void;
  /** The editor's state, for menus that depend on where the cursor is. */
  state(): EditorState;
  /**
   * Applies `spec` as one edit made by a control (ADR-0066 rule 5); the
   * editor takes the focus if `focus`.
   */
  edit(spec: TransactionSpec, focus: boolean): void;
  /** Takes back the last edit, or makes it again, as ⌘Z and ⇧⌘Z do in the editor. */
  undo(): void;
  redo(): void;
  /** Opens the bar to find text in the note, with the fields to replace it if `replacing`. */
  find(replacing: boolean): void;
  /** Goes to the next or the previous match of what was searched for last. */
  findStep(forward: boolean): void;
  /** Folds or unfolds sections of the note; `false` if there was nothing to do. */
  fold(command: FoldCommand): boolean;
  /** The headings of the note. */
  outline(): OutlineEntry[];
  /** Goes to the heading the outline gave with `pos`; the editor takes the focus if `focus`. */
  goToHeading(pos: number, focus: boolean): void;
  /** Whether text is being typed into the find bar, so that Undo belongs to its field. */
  typingInFind(): boolean;
  /**
   * Inserts `text` as a user edit at `pos`, or in place of the selection if
   * `null`. Never into the front matter or above the title: a note only just
   * opened has its cursor there, and gets `text` below its title.
   */
  insert(text: string, pos: number | null): void;
  /**
   * Inserts `text` as [`insert`] does, as lines of their own: an empty line
   * before and after it where it would otherwise join text on the same line.
   */
  insertBlock(text: string, pos: number | null): void;
  /**
   * Replaces the front matter block `oldBlock` at the start of the note with
   * `newBlock`, outside the undo history; the selection moves with the text.
   * Returns false (and changes nothing) if the note no longer starts with
   * `oldBlock`, i.e. the user edited the block meanwhile.
   */
  replaceFrontMatter(oldBlock: string, newBlock: string): boolean;
}

/** Length of a closed front matter block at the start of `text`, 0 if none (format.md §4). */
export function frontMatterLength(text: string): number {
  const match = /^\uFEFF?---\r?\n(?:.*\r?\n)*?---[ \t]*(?:\r?\n|$)/.exec(text);
  return match ? match[0].length : 0;
}

/**
 * `true` if the front matter says `pinned: true` (format.md §4), read as the
 * core reads it: the first top-level `pinned` line, the value optionally
 * quoted, in any case.
 */
export function isPinned(text: string): boolean {
  const block = text.slice(0, frontMatterLength(text));
  const match = /^pinned:[ \t]*(["']?)(.*?)\1[ \t]*\r?$/m.exec(block);
  return match?.[2]?.toLowerCase() === "true";
}

/** An ATX heading, such as the one that gives a note its title (format.md §5.2). */
const HEADING = /^ {0,3}#{1,6}(?:[ \t]|$)/;

/**
 * Where an insert at `from`–`to` goes if it would fall into the front matter
 * or before the title: below the title, or below the first paragraph or code
 * block if the note has no heading, as that line is its title (format.md
 * §5.2). `null` if it can go where it is. Text selected past the front matter
 * is replaced, the front matter never.
 */
function insteadOfTop(
  state: EditorState,
  from: number,
  to: number,
): { from: number; to: number; before: string; after: string } | null {
  const { doc } = state;
  const body = frontMatterLength(doc.toString());
  if (from < to && to > body) {
    return from < body ? { from: body, to, before: "", after: "" } : null;
  }
  const atTop = from === body && (body === 0 || HEADING.test(doc.lineAt(from).text));
  if (from >= body && !atTop) return null;

  const filled = (n: number): boolean => n <= doc.lines && doc.line(n).text.trim() !== "";
  let line = doc.lineAt(body);
  while (line.text.trim() === "" && line.number < doc.lines) line = doc.line(line.number + 1);
  // An empty note.
  if (line.text.trim() === "") return { from: body, to: body, before: "", after: "" };
  if (!HEADING.test(line.text)) {
    let block: SyntaxNode | null = syntaxTree(state).resolveInner(line.from, 1);
    while (block && block.name !== "FencedCode") block = block.parent;
    if (block) line = doc.lineAt(block.to);
    else while (filled(line.number + 1)) line = doc.line(line.number + 1);
  }
  const after = filled(line.number + 1) ? "\n" : "";
  return { from: line.to, to: line.to, before: "\n\n", after };
}

/** Marks transactions made by the app rather than the user. */
const programmatic = Annotation.define<boolean>();

// --- Language: Markdown (GFM), with YAML front matter only when it is closed ---

// No Markdown keymap: its Enter renumbers ordered lists, which rewrites text the
// user did not touch (ADR-0007).
const markdownSupport = markdown({ base: markdownLanguage, addKeymap: false });
const withFrontMatter = yamlFrontmatter({ content: markdownSupport });
const language = new Compartment();

// yamlFrontmatter would take a lone `---` at the start (a horizontal rule) as an
// unclosed front matter swallowing the whole note; the core treats that as body.
const FRONT_MATTER_PROBE = 8192;
const startsWithFrontMatter = (start: string): boolean =>
  frontMatterLength(start.slice(0, FRONT_MATTER_PROBE)) > 0;

const switchLanguage = EditorState.transactionExtender.of((tr) => {
  if (!tr.docChanged) return null;
  const before = startsWithFrontMatter(tr.startState.doc.sliceString(0, FRONT_MATTER_PROBE));
  const after = startsWithFrontMatter(tr.newDoc.sliceString(0, FRONT_MATTER_PROBE));
  return before === after
    ? null
    : { effects: language.reconfigure(after ? withFrontMatter : markdownSupport) };
});

// --- Live preview ---

class CheckboxWidget extends WidgetType {
  constructor(private readonly checked: boolean) {
    super();
  }
  override eq(other: CheckboxWidget): boolean {
    return other.checked === this.checked;
  }
  override toDOM(): HTMLElement {
    const box = document.createElement("input");
    box.type = "checkbox";
    box.checked = this.checked;
    box.className = "cm-task";
    box.setAttribute(
      "aria-label",
      this.checked ? strings.editor.taskDone : strings.editor.taskNotDone,
    );
    return box;
  }
  override ignoreEvent(): boolean {
    return false;
  }
}

/** Turns an image link as written in the note into a URL the page can show. */
export type ImageLoader = (url: string) => Promise<string>;
const imageLoader = Facet.define<ImageLoader, ImageLoader | null>({
  combine: (loaders) => loaders[0] ?? null,
});
/** Shows a picture of the note in Quick Look, by its link as written. */
export type QuickLook = (url: string) => void;
const imageQuickLook = Facet.define<QuickLook, QuickLook | null>({
  combine: (looks) => looks[0] ?? null,
});

/**
 * An image in live preview; shows its description if it cannot be loaded. A
 * button over its corner shows it in Quick Look, as a PDF's bar does.
 */
class ImageWidget extends WidgetType {
  constructor(
    private readonly url: string,
    private readonly alt: string,
    private readonly load: ImageLoader,
    private readonly look: QuickLook | null,
  ) {
    super();
  }
  override eq(other: ImageWidget): boolean {
    return other.url === this.url && other.alt === this.alt;
  }
  override toDOM(view: EditorView): HTMLElement {
    const wrap = document.createElement("span");
    wrap.className = "cm-image";
    const img = document.createElement("img");
    img.alt = this.alt;
    img.addEventListener("load", () => {
      view.requestMeasure();
    });
    wrap.append(img);
    const look = this.look;
    if (look) {
      const button = document.createElement("button");
      button.type = "button";
      button.className = "cm-image-look";
      button.textContent = strings.editor.quickLook;
      button.title = strings.editor.quickLookImage(this.alt || this.url);
      // The cursor stays where it is: the Markdown does not open under the click.
      button.addEventListener("mousedown", (event) => {
        event.preventDefault();
      });
      button.addEventListener("click", (event) => {
        event.preventDefault();
        look(this.url);
      });
      wrap.append(button);
    }
    this.load(this.url).then(
      (src) => {
        img.src = src;
      },
      () => {
        wrap.className = "cm-image-missing";
        wrap.textContent = strings.editor.imageMissing(this.alt || this.url);
      },
    );
    return wrap;
  }
  override ignoreEvent(event: Event): boolean {
    // A click puts the cursor there, which shows the Markdown; one on the
    // Quick Look button is the button's own.
    return event.target instanceof Element && event.target.closest(".cm-image-look") !== null;
  }
}

const hide = Decoration.replace({});
const muted = Decoration.mark({ class: "cm-md-mark" });

/** macOS and iOS open links with ⌘-click, other systems with Ctrl-click. */
const isApple = /Mac|iPhone|iPad/.test(navigator.userAgent);
const linkHint = Decoration.mark({
  attributes: { title: strings.editor.clickToOpen(isApple) },
});
/** A web address that is a link of its own, bare or in `<…>` (format.md §5.1). */
const webLink = Decoration.mark({
  class: "cm-md-link",
  attributes: { title: strings.editor.clickToOpen(isApple) },
});

/**
 * The destination of the link at `pos` as written: of `[text](url)`,
 * `<url>` or a bare web address; `null` if there is none.
 */
function linkAt(state: EditorState, pos: number): string | null {
  let node: SyntaxNode | null = syntaxTree(state).resolveInner(pos, 1);
  for (; node; node = node.parent) {
    if (node.name === "Link" || node.name === "Autolink") {
      const url = node.getChild("URL");
      return url ? state.sliceDoc(url.from, url.to) : null;
    }
    if (node.name === "URL" && node.parent?.name !== "Image") {
      return state.sliceDoc(node.from, node.to); // a bare web address
    }
  }
  return null;
}

/** How far (px) and how long (ms) a touch may move and last and still be a tap. */
const TAP_SLOP = 10;
const TAP_TIME = 500;

/**
 * A tap on a link opens it, on touch screens, which have no ⌘-click: in live
 * preview, on a line that is not being edited, so a link is changed by
 * tapping beside it first. Any other touch edits as before.
 */
function tapToOpen(open: () => ((link: string) => void) | undefined, live: () => boolean) {
  let tap: { link: string; x: number; y: number; time: number } | null = null;
  return {
    touchstart: (event: TouchEvent, view: EditorView): boolean => {
      tap = null;
      const touch = event.touches[0];
      if (event.touches.length !== 1 || !touch || !open() || !live()) return false;
      const pos = view.posAtCoords({ x: touch.clientX, y: touch.clientY });
      if (pos === null) return false;
      const line = view.state.doc.lineAt(pos);
      if (editedLines(view)(line.from, line.to)) return false;
      const link = linkAt(view.state, pos);
      if (link !== null) {
        tap = { link, x: touch.clientX, y: touch.clientY, time: event.timeStamp };
      }
      return false;
    },
    touchmove: (event: TouchEvent): boolean => {
      const touch = event.touches[0];
      if (
        tap &&
        (!touch ||
          Math.abs(touch.clientX - tap.x) > TAP_SLOP ||
          Math.abs(touch.clientY - tap.y) > TAP_SLOP)
      ) {
        tap = null;
      }
      return false;
    },
    touchend: (event: TouchEvent): boolean => {
      const found = tap;
      tap = null;
      const openLink = open();
      if (!found || !openLink || event.timeStamp - found.time > TAP_TIME) return false;
      // No caret, no keyboard: the tap only follows the link.
      event.preventDefault();
      openLink(found.link);
      return true;
    },
    touchcancel: (): boolean => {
      tap = null;
      return false;
    },
  };
}

/**
 * Lines the user is editing: those touched by a selection, while focused; also
 * those of the match the find bar shows, which may be in hidden Markdown.
 */
function editedLines(view: EditorView): (from: number, to: number) => boolean {
  if (!view.hasFocus && !showsMatch(view.state)) return () => false;
  const { doc } = view.state;
  const spans = view.state.selection.ranges.map((r) => [
    doc.lineAt(r.from).from,
    doc.lineAt(r.to).to,
  ]);
  return (from, to) => spans.some(([start = 0, end = 0]) => from <= end && to >= start);
}

function previewDecorations(view: EditorView): DecorationSet {
  const { state } = view;
  const edited = editedLines(view);
  const load = state.facet(imageLoader);
  const found: Range<Decoration>[] = [];
  for (const { from, to } of view.visibleRanges) {
    syntaxTree(state).iterate({
      from,
      to,
      enter: (node) => {
        const isEdited = edited(node.from, node.to);
        if (node.name === "Image") {
          // A PDF shows as a block below its line (pdf.ts), or in place of a
          // line it has to itself; beside other text its Markdown hides.
          const pdf = shownPdf(state, node.node);
          if (pdf) {
            if (!pdf.alone && !isEdited) found.push(hide.range(node.from, node.to));
            return false;
          }
          // `![alt](url)` shows the image in place of the Markdown. On the line
          // being edited the Markdown shows too, with the image right after it,
          // so the image does not vanish under the cursor. A plugin may not
          // replace line breaks, so an image spread over lines only gets that.
          const url = node.node.getChild("URL");
          const altEnd = node.node.getChildren("LinkMark")[1]?.from;
          if (load === null || !url || altEnd === undefined) return;
          const widget = new ImageWidget(
            state.doc.sliceString(url.from, url.to),
            state.doc.sliceString(node.from + 2, altEnd),
            load,
            state.facet(imageQuickLook),
          );
          const oneLine = state.doc.lineAt(node.from).to >= node.to;
          found.push(
            isEdited || !oneLine
              ? Decoration.widget({ widget, side: 1 }).range(node.to)
              : Decoration.replace({ widget }).range(node.from, node.to),
          );
          return false;
        }
        switch (node.name) {
          case "HeaderMark": {
            if (isEdited) break;
            const after = state.doc.sliceString(node.to, node.to + 1);
            found.push(hide.range(node.from, after === " " ? node.to + 1 : node.to));
            break;
          }
          case "EmphasisMark":
          case "StrikethroughMark":
            if (!isEdited) found.push(hide.range(node.from, node.to));
            break;
          case "CodeMark":
            if (!isEdited && node.node.parent?.name === "InlineCode") {
              found.push(hide.range(node.from, node.to));
            }
            break;
          case "Link": {
            // `[text](url "title")` shows as `text`: hide `[` and everything from `]`.
            if (isEdited) break;
            const marks = node.node.getChildren("LinkMark");
            const [open, close] = marks;
            if (open && close) {
              found.push(hide.range(open.from, open.to));
              if (open.to < close.from) found.push(linkHint.range(open.to, close.from));
              found.push(hide.range(close.from, node.to));
            }
            break;
          }
          case "Autolink":
            // `<https://…>` shows as the address: hide `<` and `>`.
            if (!isEdited) {
              for (const mark of node.node.getChildren("LinkMark")) {
                found.push(hide.range(mark.from, mark.to));
              }
            }
            break;
          case "URL": {
            // A bare address, or one in `<…>`, looks like the link it is;
            // the address of `[text](url)` hides, and an image's shows.
            const parent = node.node.parent?.name;
            if (parent !== "Link" && parent !== "Image") {
              found.push(webLink.range(node.from, node.to));
            }
            break;
          }
          case "TaskMarker":
            if (!isEdited) {
              const checked = /x/i.test(state.doc.sliceString(node.from + 1, node.to - 1));
              found.push(
                Decoration.replace({ widget: new CheckboxWidget(checked) }).range(
                  node.from,
                  node.to,
                ),
              );
            }
            break;
          case "ListMark":
          case "QuoteMark":
            found.push(muted.range(node.from, node.to));
            break;
        }
      },
    });
  }
  return Decoration.set(found, true);
}

/** Toggles the task at the checkbox the user clicked: `[ ]` ↔ `[x]`. */
function toggleTask(view: EditorView, target: HTMLElement): boolean {
  if (view.state.readOnly) return true; // a version in the history, or a read-only vault
  const pos = view.posAtDOM(target);
  const marker = view.state.doc.sliceString(pos, pos + 3);
  if (!/^\[[ xX]\]$/.test(marker)) return false;
  view.dispatch({
    changes: { from: pos + 1, to: pos + 2, insert: marker[1] === " " ? "x" : " " },
    userEvent: "input.toggle",
    annotations: byControl.of(true),
  });
  return true;
}

const livePreview = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = previewDecorations(view);
    }
    update(update: ViewUpdate): void {
      if (
        update.docChanged ||
        update.viewportChanged ||
        update.selectionSet ||
        update.focusChanged ||
        showsMatch(update.startState) !== showsMatch(update.state)
      ) {
        this.decorations = previewDecorations(update.view);
      } else if (syntaxTree(update.startState) !== syntaxTree(update.state)) {
        this.decorations = previewDecorations(update.view); // the parser caught up
      }
    }
  },
  {
    decorations: (plugin) => plugin.decorations,
    eventHandlers: {
      mousedown(event, view) {
        const target = event.target;
        if (target instanceof HTMLElement && target.classList.contains("cm-task")) {
          event.preventDefault();
          return toggleTask(view, target);
        }
        return false;
      },
    },
  },
);

// --- Tables ---
//
// A table spans several lines, which only a state field may replace (with a
// block widget). It shows as a table unless the cursor is in it while the
// editor has focus; then its Markdown shows, like any other line being edited.

const setFocused = StateEffect.define<boolean>();
const focused = StateField.define<boolean>({
  create: () => false,
  update(value, tr) {
    for (const effect of tr.effects) if (effect.is(setFocused)) value = effect.value;
    return value;
  },
});
/**
 * Whether tables, scores, song sheets and PDFs show their Markdown where the
 * selection is: while the editor has focus, or the find bar shows a match.
 */
const openAtSelection = StateField.define<boolean>({
  create: () => false,
  update: (_value, tr) => tr.state.field(focused) || showsMatch(tr.state),
});
const trackFocus = [
  focused,
  openAtSelection,
  EditorView.focusChangeEffect.of((_state, focusing) => setFocused.of(focusing)),
];

type Align = "left" | "center" | "right" | null;

/** The cells of a table row: outer pipes dropped, split at unescaped `|`. */
function tableCells(line: string): string[] {
  let row = line.trim();
  if (row.startsWith("|")) row = row.slice(1);
  if (row.endsWith("|") && !row.endsWith("\\|")) row = row.slice(0, -1);
  // No regex lookbehind: Safari 16.0–16.3 (our minimum, ADR-0002) lacks it.
  const cells: string[] = [];
  let cell = "";
  for (let i = 0; i < row.length; i++) {
    const c = row.charAt(i);
    if (c === "\\" && row.charAt(i + 1) === "|") {
      cell += "|";
      i++;
    } else if (c === "|") {
      cells.push(cell.trim());
      cell = "";
    } else {
      cell += c;
    }
  }
  cells.push(cell.trim());
  return cells;
}

function alignOf(delimiter: string): Align {
  const left = delimiter.startsWith(":");
  const right = delimiter.endsWith(":");
  if (left && right) return "center";
  if (right) return "right";
  return left ? "left" : null;
}

/** Inline elements of a table cell and what shows them; others show their text. */
const CELL_ELEMENTS: Record<string, keyof HTMLElementTagNameMap> = {
  InlineCode: "code",
  Emphasis: "em",
  StrongEmphasis: "strong",
  Strikethrough: "s",
  Link: "span",
};
/** Markers a cell does not show. */
const CELL_MARKS = new Set(["CodeMark", "EmphasisMark", "StrikethroughMark", "LinkMark"]);

/**
 * A table cell's text with its inline Markdown shown: code, emphasis,
 * strikethrough, escapes, and links as their text. Like the live preview,
 * nothing is rewritten; the cell only looks formatted.
 */
function cellContent(text: string): DocumentFragment {
  // A cell holds inline text only: the leading "." keeps `# a` or `- a` from
  // being parsed as a heading or a list, and still lets `_a_` open emphasis.
  const source = "." + text;
  const tree = markdownLanguage.parser.parse(source);
  const out = document.createDocumentFragment();
  const addText = (parent: Node, from: number, to: number): void => {
    const start = Math.max(from, 1); // never the "."
    if (to > start) parent.appendChild(document.createTextNode(source.slice(start, to)));
  };
  const addChildren = (parent: Node, node: SyntaxNode, from: number, to: number): void => {
    let pos = from;
    for (let child = node.firstChild; child; child = child.nextSibling) {
      if (child.to <= from || child.from >= to) continue; // a link's URL
      addText(parent, pos, child.from);
      add(parent, child);
      pos = child.to;
    }
    addText(parent, pos, to);
  };
  const add = (parent: Node, node: SyntaxNode): void => {
    if (CELL_MARKS.has(node.name)) return;
    if (node.name === "Escape") {
      addText(parent, node.from + 1, node.to);
      return;
    }
    const tag = CELL_ELEMENTS[node.name];
    if (!tag) {
      addChildren(parent, node, node.from, node.to);
      return;
    }
    const element = document.createElement(tag);
    if (node.name === "Link") {
      // `[text](url)`: only the text, between the first two marks.
      const [open, close] = node.getChildren("LinkMark");
      element.className = "cm-cell-link";
      addChildren(element, node, open?.to ?? node.from, close?.from ?? node.to);
    } else {
      addChildren(element, node, node.from, node.to);
    }
    parent.appendChild(element);
  };
  addChildren(out, tree.topNode, 1, source.length);
  return out;
}

/** A GFM table, shown as a table, its cells with their inline formatting. */
class TableWidget extends WidgetType {
  constructor(private readonly source: string) {
    super();
  }
  override eq(other: TableWidget): boolean {
    return other.source === this.source;
  }
  override toDOM(): HTMLElement {
    const [head = "", delimiter = "", ...body] = this.source.split("\n");
    const aligns = tableCells(delimiter).map(alignOf);
    const row = (line: string, tag: "th" | "td"): HTMLTableRowElement => {
      const tr = document.createElement("tr");
      tableCells(line).forEach((text, i) => {
        const cell = document.createElement(tag);
        cell.append(cellContent(text));
        const align = aligns[i];
        if (align) cell.style.textAlign = align;
        tr.append(cell);
      });
      return tr;
    };
    const table = document.createElement("table");
    const thead = document.createElement("thead");
    thead.append(row(head, "th"));
    const tbody = document.createElement("tbody");
    tbody.append(...body.filter((line) => line.trim() !== "").map((line) => row(line, "td")));
    table.append(thead, tbody);
    const wrap = document.createElement("div");
    wrap.className = "cm-table"; // scrolls sideways instead of widening the page
    wrap.append(table);
    return wrap;
  }
  override ignoreEvent(): boolean {
    return false; // a click puts the cursor into the table, which shows its Markdown
  }
}

function tableDecorations(state: EditorState): DecorationSet {
  const open = state.field(openAtSelection, false) ?? false;
  const found: Range<Decoration>[] = [];
  syntaxTree(state).iterate({
    enter: (node) => {
      if (node.name !== "Table") return;
      const from = state.doc.lineAt(node.from).from;
      const to = state.doc.lineAt(node.to).to;
      const edited = open && state.selection.ranges.some((r) => r.from <= to && r.to >= from);
      if (!edited) {
        const widget = new TableWidget(state.doc.sliceString(from, to));
        found.push(Decoration.replace({ widget, block: true }).range(from, to));
      }
      return false;
    },
  });
  return Decoration.set(found);
}

const tablePreview = StateField.define<DecorationSet>({
  create: tableDecorations,
  update(decorations, tr) {
    const changed =
      tr.docChanged ||
      tr.selection !== undefined ||
      tr.startState.field(openAtSelection) !== tr.state.field(openAtSelection) ||
      syntaxTree(tr.startState) !== syntaxTree(tr.state); // the parser caught up
    return changed ? tableDecorations(tr.state) : decorations;
  },
  provide: (field) => EditorView.decorations.from(field),
});

/** Front matter lines in muted colour, in both modes: it is metadata, not the note. */
const frontMatterLine = Decoration.line({ class: "cm-frontmatter" });
function frontMatterDecorations(state: EditorState): DecorationSet {
  const end = frontMatterLength(state.doc.sliceString(0, FRONT_MATTER_PROBE));
  if (end === 0) return Decoration.none;
  const lines: Range<Decoration>[] = [];
  for (let pos = 0; pos < end;) {
    const line = state.doc.lineAt(pos);
    lines.push(frontMatterLine.range(line.from));
    pos = line.to + 1;
  }
  return Decoration.set(lines);
}
const mutedFrontMatter = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = frontMatterDecorations(view.state);
    }
    update(update: ViewUpdate): void {
      if (update.docChanged) this.decorations = frontMatterDecorations(update.state);
    }
  },
  { decorations: (plugin) => plugin.decorations },
);

// --- Styles ---

const MONO = 'ui-monospace, "SF Mono", Menlo, monospace';

const shared = [
  { tag: t.emphasis, fontStyle: "italic" },
  { tag: t.strong, fontWeight: "700" },
  { tag: t.strikethrough, textDecoration: "line-through" },
  { tag: t.link, color: "var(--accent)" },
  { tag: t.url, color: "var(--muted)" },
  { tag: t.quote, color: "var(--muted)" },
  { tag: [t.processingInstruction, t.contentSeparator, t.meta], color: "var(--muted)" },
  // YAML front matter
  {
    tag: [t.propertyName, t.definition(t.propertyName), t.string, t.number, t.bool],
    color: "var(--muted)",
  },
];

const liveStyle = HighlightStyle.define([
  ...shared,
  { tag: t.heading1, fontSize: "1.6em", fontWeight: "700" },
  { tag: t.heading2, fontSize: "1.35em", fontWeight: "700" },
  { tag: t.heading3, fontSize: "1.15em", fontWeight: "700" },
  { tag: [t.heading4, t.heading5, t.heading6], fontWeight: "700" },
  { tag: t.link, color: "var(--accent)", textDecoration: "underline" },
  { tag: t.monospace, fontFamily: MONO, fontSize: "0.9em" },
]);

const sourceStyle = HighlightStyle.define([
  ...shared,
  {
    tag: [t.heading1, t.heading2, t.heading3, t.heading4, t.heading5, t.heading6],
    fontWeight: "700",
  },
]);

const theme = EditorView.theme({
  "&": { flex: "1", minHeight: "0", color: "inherit", backgroundColor: "transparent" },
  "&.cm-focused": { outline: "none" },
  ".cm-scroller": { fontFamily: "inherit", lineHeight: "1.5", padding: "16px 0" },
  ".cm-content": { padding: "0 16px", caretColor: "var(--fg)", maxWidth: "48rem" },
  ".cm-cursor": { borderLeftColor: "var(--fg)" },
  ".cm-placeholder": { color: "var(--muted)" },
  ".cm-task": { margin: "0 0.35em 0 0", verticalAlign: "-0.1em", cursor: "pointer" },
  ".cm-md-mark": { color: "var(--muted)" },
  ".cm-md-link, .cm-md-link *": { color: "var(--accent)", textDecoration: "underline" },
  ".cm-frontmatter, .cm-frontmatter *": { color: "var(--muted)", fontSize: "0.9em" },
  ".cm-image img": { maxWidth: "100%", maxHeight: "24rem", verticalAlign: "bottom" },
  ".cm-image-missing": { color: "var(--muted)", fontStyle: "italic" },
  // Padding, not margin: CodeMirror measures a block widget by its border box.
  ".cm-table": { overflowX: "auto", padding: "4px 0" },
  ".cm-table table": { borderCollapse: "collapse", fontSize: "0.95em" },
  ".cm-table th, .cm-table td": {
    border: "1px solid var(--line)",
    padding: "4px 10px",
    textAlign: "left",
    verticalAlign: "top",
    // Whole words: a narrow screen scrolls the table sideways instead of
    // breaking "Term" into "Ter" and "m" (the editor's lines break anywhere).
    overflowWrap: "normal",
    wordBreak: "normal",
  },
  ".cm-table code": { fontFamily: MONO, fontSize: "0.9em" },
  ".cm-cell-link": { color: "var(--accent)", textDecoration: "underline" },
  ".cm-table th": { backgroundColor: "var(--panel)", fontWeight: "600" },
});

const sourceTheme = EditorView.theme({
  ".cm-scroller": { fontFamily: MONO, fontSize: "15px" },
});

const modes: Record<EditorMode, Extension> = {
  live: [
    livePreview,
    tablePreview,
    songPreview(openAtSelection),
    scorePreview(openAtSelection),
    pdfPreview(openAtSelection),
    syntaxHighlighting(liveStyle),
  ],
  source: [syntaxHighlighting(sourceStyle), sourceTheme],
};

// --- The editor ---

export function createEditor(
  parent: HTMLElement,
  events: {
    /** The note was edited; `control` if only by a control, not by typing (ADR-0066). */
    onChange: (control: boolean) => void;
    onBlur: () => void;
    /** Files pasted or dropped into the note; `pos` is where they were dropped. */
    onFiles: (files: File[], pos: number | null) => void;
    loadImage: ImageLoader;
    /** Shows a picture in Quick Look; without it pictures have no button for it. */
    quickLook?: QuickLook;
    /** A link ⌘-clicked (Ctrl-clicked) or tapped, as written in the note. */
    openLink?: (link: string) => void;
    /** Shown while the editor is empty; "Select a note" by default. */
    placeholderText?: string;
    /** Renders song sheets (format.md §5.7); without it they show as source. */
    songs?: SongHost;
    /** Draws PDFs shown in the note (format.md §5.5); without it they show as Markdown. */
    pdfs?: PdfHost;
    /** The tags to suggest while one is typed; without it none are. */
    suggestTags?: TagSource;
    /** Counts the words, and shows how many there are; without it none are counted. */
    words?: WordCounter;
  },
): NoteEditor {
  const mode = new Compartment();
  const enabled = new Compartment();
  let currentMode: EditorMode = "live";
  let isEnabled = false;
  const finder = createFinder((doc) => frontMatterLength(doc.sliceString(0, FRONT_MATTER_PROBE)));
  const enabledExtension = (on: boolean): Extension => [
    EditorView.editable.of(on),
    EditorState.readOnly.of(!on),
  ];

  const makeState = (doc: string): EditorState =>
    EditorState.create({
      doc,
      extensions: [
        history(),
        drawSelection(),
        EditorView.lineWrapping,
        keymap.of([...defaultKeymap, ...historyKeymap]),
        language.of(startsWithFrontMatter(doc) ? withFrontMatter : markdownSupport),
        switchLanguage,
        mutedFrontMatter,
        trackFocus,
        imageLoader.of(events.loadImage),
        events.quickLook ? imageQuickLook.of(events.quickLook) : [],
        events.songs ? songHost.of(events.songs) : [],
        events.pdfs ? pdfHostOf(events.pdfs) : [],
        mode.of(modes[currentMode]),
        enabled.of(enabledExtension(isEnabled)),
        placeholder(events.placeholderText ?? strings.editor.selectNote),
        theme,
        finder.extension,
        headingFolding(),
        events.suggestTags ? tagSuggestions(events.suggestTags) : [],
        events.words ? wordCounting(events.words) : [],
        // The system corrects prose (smart quotes); code keeps what was typed.
        straightInCode(),
        EditorView.contentAttributes.of({
          spellcheck: "true",
          autocorrect: "on",
          autocapitalize: "sentences",
          "aria-label": strings.editor.noteText,
        }),
        EditorView.updateListener.of((update) => {
          const byUser = update.transactions.filter(
            (tr) => tr.docChanged && tr.annotation(programmatic) !== true,
          );
          if (byUser.length > 0) {
            events.onChange(byUser.every((tr) => tr.annotation(byControl) === true));
          }
        }),
        EditorView.domEventHandlers({
          blur: () => {
            events.onBlur();
          },
          ...tapToOpen(
            () => events.openLink,
            () => currentMode === "live",
          ),
          mousedown: (event, view) => {
            const { openLink } = events;
            if (!openLink || !(isApple ? event.metaKey : event.ctrlKey)) return false;
            const pos = view.posAtCoords({ x: event.clientX, y: event.clientY });
            const link = pos === null ? null : linkAt(view.state, pos);
            if (link === null) return false;
            event.preventDefault();
            openLink(link);
            return true;
          },
          paste: (event) => {
            const files = Array.from(event.clipboardData?.files ?? []);
            if (files.length === 0) return false;
            event.preventDefault();
            events.onFiles(files, null);
            return true;
          },
          drop: (event, view) => {
            const files = Array.from(event.dataTransfer?.files ?? []);
            if (files.length === 0) return false;
            event.preventDefault();
            events.onFiles(files, view.posAtCoords({ x: event.clientX, y: event.clientY }));
            return true;
          },
        }),
      ],
    });

  const view = new EditorView({ state: makeState(""), parent });

  return {
    text: () => view.state.doc.toString(),
    load(text) {
      forgetSongSheets(); // the vault's default chord names may differ
      view.setState(makeState(text));
    },
    setEnabled(on) {
      isEnabled = on;
      view.dispatch({ effects: enabled.reconfigure(enabledExtension(on)) });
    },
    setMode(next) {
      currentMode = next;
      view.dispatch({ effects: mode.reconfigure(modes[next]) });
    },
    focus() {
      view.focus();
    },
    undo() {
      undo(view);
    },
    redo() {
      redo(view);
    },
    find(replacing) {
      finder.open(view, replacing);
    },
    findStep(forward) {
      finder.step(view, forward);
    },
    fold: (command) => runFold(view, command),
    outline: () => outlineOf(view),
    goToHeading(pos, focus) {
      goToHeading(view, pos);
      if (focus) view.focus();
    },
    typingInFind: () => finder.isTyping(),
    cursorToEnd() {
      view.dispatch({ selection: { anchor: view.state.doc.length }, scrollIntoView: true });
    },
    state: () => view.state,
    edit(spec, focus) {
      view.dispatch(spec, {
        userEvent: "input",
        annotations: byControl.of(true),
        scrollIntoView: true,
      });
      if (focus) view.focus();
    },
    insert(text, pos) {
      const { main } = view.state.selection;
      const place = insteadOfTop(view.state, pos ?? main.from, pos ?? main.to);
      let spec: TransactionSpec;
      if (place) {
        const { from, to, before, after } = place;
        spec = {
          changes: { from, to, insert: before + text + after },
          selection: { anchor: from + before.length + text.length },
        };
      } else if (pos === null) {
        spec = view.state.replaceSelection(text);
      } else {
        spec = { changes: { from: pos, insert: text }, selection: { anchor: pos + text.length } };
      }
      view.dispatch(spec, {
        userEvent: "input.paste",
        annotations: byControl.of(true),
        scrollIntoView: true,
      });
      view.focus();
    },
    insertBlock(text, pos) {
      const { state } = view;
      const { main } = state.selection;
      const place = insteadOfTop(state, pos ?? main.from, pos ?? main.to);
      const from = place?.from ?? pos ?? main.from;
      const to = place?.to ?? pos ?? main.to;
      const before = place?.before ?? (from > state.doc.lineAt(from).from ? "\n\n" : "");
      const after = place?.after ?? (to < state.doc.lineAt(to).to ? "\n\n" : "");
      const insert = `${before}${text}${after}`;
      view.dispatch(
        {
          changes: { from, to, insert },
          selection: { anchor: from + before.length + text.length },
        },
        { userEvent: "input.paste", annotations: byControl.of(true), scrollIntoView: true },
      );
      view.focus();
    },
    replaceFrontMatter(oldBlock, newBlock) {
      if (view.state.doc.sliceString(0, oldBlock.length) !== oldBlock) return false;
      view.dispatch({
        changes: { from: 0, to: oldBlock.length, insert: newBlock },
        annotations: [Transaction.addToHistory.of(false), programmatic.of(true)],
      });
      return true;
    },
  };
}
