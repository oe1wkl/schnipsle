// SPDX-License-Identifier: Apache-2.0
// Suggests the vault's tags while one is typed, on @codemirror/autocomplete.
//
// Nothing in the list is chosen until the user moves into it, so Return after
// a new tag starts a new line and never swaps the tag for a similar one. Tab
// takes the first tag. A tag picked is an edit made by a control (ADR-0066
// rule 5) and a step of its own to undo.

import {
  acceptCompletion,
  autocompletion,
  closeCompletion,
  type CompletionContext,
  type CompletionResult,
  completionStatus,
  currentCompletions,
  moveCompletionSelection,
  selectedCompletionIndex,
  setSelectedCompletion,
} from "@codemirror/autocomplete";
import { syntaxTree } from "@codemirror/language";
import { EditorState, type Extension, Prec } from "@codemirror/state";
import {
  type Command,
  EditorView,
  keymap,
  repositionTooltips,
  tooltips,
  ViewPlugin,
} from "@codemirror/view";
import { byControl } from "./by-control";
import { inCode } from "./code-typing";
import { t } from "./strings";
import type { TagSuggestion } from "./types";

/** The vault's tags matching what is typed so far (without `#`), the best first. */
export type TagSource = (typed: string) => Promise<TagSuggestion[]>;

/**
 * A `#` where a tag can start, and the tag typed so far (format.md §5.3). No
 * lookbehind, which Safari 16.0 does not know.
 */
const TYPED = /(?:^|[^\p{L}\p{M}\p{N}_&/#\\])#((?:[\p{L}\p{M}\p{N}_-]+\/)*[\p{L}\p{M}\p{N}_-]*)$/u;
const TAG_CHARACTER = /^[\p{L}\p{M}\p{N}_/-]/u;
/** The start of a link's address, which is no link yet while it is typed. */
const ADDRESS = /\]\([^)\s]*$/;

/** Where a `#` is no tag, besides code (format.md §5.3 rule 3). */
const NO_TAGS = new Set([
  "HTMLBlock",
  "HTMLTag",
  "Comment",
  "CommentBlock",
  "ProcessingInstruction",
  "ProcessingInstructionBlock",
  "Image",
  "URL",
  "LinkTitle",
  "LinkReference",
  "Escape",
]);

/** The tag being typed at `pos` and where its name starts; `null` if there is none. */
export function typedTag(state: EditorState, pos: number): { from: number; typed: string } | null {
  const line = state.doc.lineAt(pos);
  const before = line.text.slice(0, pos - line.from);
  const typed = TYPED.exec(before)?.[1];
  if (typed === undefined || ADDRESS.test(before)) return null;
  // Inside a word, or a `#` put before one: picking a tag would leave or eat the rest.
  if (TAG_CHARACTER.test(line.text.slice(pos - line.from, pos - line.from + 2))) return null;
  const from = pos - typed.length;
  if (inCode(state, from)) return null;
  for (let node = syntaxTree(state).resolveInner(from, -1); ;) {
    if (NO_TAGS.has(node.name)) return null;
    const { parent } = node;
    if (!parent) break;
    // A `#` alone at the start of a line is about to be a heading.
    if (node.name === "HeaderMark" && typed === "" && parent.from === node.from) return null;
    node = parent;
  }
  return { from, typed };
}

/** Suggests tags from `source` while one is typed. */
export function tagSuggestions(source: TagSource): Extension {
  const suggest = async (context: CompletionContext): Promise<CompletionResult | null> => {
    const tag = typedTag(context.state, context.pos);
    if (!tag) return null;
    // Without the index there is nothing to suggest, and no reason to disturb the typing.
    const found = await source(tag.typed).catch(() => []);
    if (found.length === 0) return null;
    return {
      from: tag.from,
      filter: false, // the core matched and sorted them
      options: found.map(({ name, count }) => ({ label: name, detail: String(count) })),
    };
  };
  return [
    autocompletion({
      override: [suggest],
      selectOnOpen: false,
      icons: false,
      // Its own keys: the package's would also take ⌥I and ⌃Space.
      defaultKeymap: false,
    }),
    Prec.highest(
      keymap.of([
        { key: "ArrowDown", run: moveCompletionSelection(true) },
        { key: "ArrowUp", run: chosen(moveCompletionSelection(false)) },
        { key: "Enter", run: acceptCompletion },
        { key: "Tab", run: takeFirst },
        { key: "Escape", run: closeList },
      ]),
    ),
    tooltips({ tooltipSpace: visibleSpace }),
    followKeyboard,
    EditorState.transactionExtender.of((tr) =>
      tr.isUserEvent("input.complete") ? { annotations: byControl.of(true) } : null,
    ),
    EditorState.phrases.of({ Completions: t.tags.suggestions }),
    theme,
  ];
}

/** `command` once a tag in the list is chosen; before, the key moves the cursor as ever. */
const chosen =
  (command: Command): Command =>
  (view) =>
    selectedCompletionIndex(view.state) !== null && command(view);

const isOpen = (state: EditorState): boolean => currentCompletions(state).length > 0;

/** Picks the chosen tag, or the first one. */
const takeFirst: Command = (view) => {
  if (!isOpen(view.state)) return false;
  if (selectedCompletionIndex(view.state) === null) {
    view.dispatch({ effects: setSelectedCompletion(0) });
  }
  acceptCompletion(view);
  return true; // never out of the editor while the list is there
};

/** Closes the list; Esc does its other work if there is none to see. */
const closeList: Command = (view) => {
  const open = isOpen(view.state);
  if (completionStatus(view.state) !== null) closeCompletion(view);
  return open;
};

/** Room kept between the list and the sides of the window, in pixels. */
const EDGE = 8;

/**
 * The part of the window that the on-screen keyboard leaves free, in the
 * coordinates of `getBoundingClientRect`. With the keyboard open iOS moves the
 * page up, and in the app those coordinates move with it, so
 * `visualViewport.offsetTop` alone would count the move twice.
 */
function visibleSpace(view: EditorView): {
  top: number;
  left: number;
  bottom: number;
  right: number;
} {
  const page = view.dom.ownerDocument.documentElement;
  const seen = window.visualViewport;
  const top = Math.max(0, (seen?.pageTop ?? 0) + page.getBoundingClientRect().top);
  return {
    top,
    left: EDGE,
    bottom: Math.min(page.clientHeight, top + (seen?.height ?? page.clientHeight)),
    right: page.clientWidth - EDGE,
  };
}

/** Places the list again when the on-screen keyboard comes, goes or moves the page. */
const followKeyboard = ViewPlugin.define((view) => {
  const seen = window.visualViewport;
  const place = (): void => {
    repositionTooltips(view);
  };
  seen?.addEventListener("resize", place);
  seen?.addEventListener("scroll", place);
  return {
    destroy() {
      seen?.removeEventListener("resize", place);
      seen?.removeEventListener("scroll", place);
    },
  };
});

const theme = EditorView.theme({
  ".cm-tooltip.cm-tooltip-autocomplete": {
    border: "1px solid var(--line)",
    borderRadius: "8px",
    backgroundColor: "var(--panel)",
    color: "var(--fg)",
    boxShadow: "0 4px 16px rgb(0 0 0 / 18%)",
    overflow: "hidden",
    // Where there is little room the list is made lower, and scrolls.
    display: "flex",
    flexDirection: "column",
  },
  ".cm-tooltip.cm-tooltip-autocomplete > ul": {
    minHeight: "0",
    fontFamily: "inherit",
    fontSize: "0.95rem",
    maxHeight: "13.5em",
    minWidth: "11rem",
    maxWidth: "min(24rem, 90vw)",
    padding: "4px",
  },
  ".cm-tooltip.cm-tooltip-autocomplete > ul > li": {
    display: "flex",
    alignItems: "baseline",
    gap: "1rem",
    padding: "3px 8px",
    borderRadius: "5px",
    lineHeight: "1.4",
  },
  ".cm-tooltip-autocomplete .cm-completionLabel": {
    flex: "1",
    overflow: "hidden",
    textOverflow: "ellipsis",
  },
  ".cm-tooltip-autocomplete .cm-completionDetail": {
    marginLeft: "0",
    fontStyle: "normal",
    fontSize: "0.85em",
    color: "var(--muted)",
  },
  ".cm-tooltip.cm-tooltip-autocomplete > ul > li[aria-selected]": {
    backgroundColor: "var(--accent)",
    color: "var(--bg)",
  },
  ".cm-tooltip-autocomplete li[aria-selected] .cm-completionDetail": { color: "inherit" },
  "@media (pointer: coarse)": {
    ".cm-tooltip.cm-tooltip-autocomplete > ul": { maxHeight: "11.5rem" },
    ".cm-tooltip.cm-tooltip-autocomplete > ul > li": { padding: "10px 12px" },
  },
});
