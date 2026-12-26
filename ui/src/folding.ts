// SPDX-License-Identifier: Apache-2.0
// Folding headings: a heading hides its section, up to the next heading of the
// same level or higher, on @codemirror/language's folding. Only the view
// changes, never the note (ADR-0007), and folds are not remembered.
//
// Hidden text must not change or vanish unseen. A section opens again when the
// cursor or a match gets into it, when an edit reaches it, or when its line is
// no heading any more; and a key that deletes from the cursor only opens it.

import {
  codeFolding,
  foldedRanges,
  foldEffect,
  syntaxTree,
  unfoldEffect,
} from "@codemirror/language";
import {
  EditorSelection,
  EditorState,
  type Extension,
  Prec,
  type Range,
  type StateEffect,
  type Text,
  type Transaction,
} from "@codemirror/state";
import {
  Decoration,
  type DecorationSet,
  EditorView,
  keymap,
  ViewPlugin,
  type ViewUpdate,
  WidgetType,
} from "@codemirror/view";
import type { SyntaxNode } from "@lezer/common";
import { headingEnd, headingName, headingsOf, isTopLevel, levelOf, wholeTree } from "./headings";
import { t } from "./strings";

/** What a menu or a key does with the sections of the note. */
export type FoldCommand = "fold" | "unfold" | "fold-all" | "unfold-all";

interface Span {
  from: number;
  to: number;
}

const ATX = /^ {0,3}#{1,6}(?:[ \t]|$)/;
const UNDERLINE = /^ {0,3}(?:=+|-+)[ \t]*$/;
/** Whether the line that ends at `pos` is a heading, or is underlined as one. */
function endsHeading(doc: Text, pos: number): boolean {
  const line = doc.lineAt(pos);
  if (line.to !== pos) return false;
  if (ATX.test(line.text)) return true;
  return (
    line.text.trim() !== "" &&
    line.number < doc.lines &&
    UNDERLINE.test(doc.line(line.number + 1).text)
  );
}

/** Whether anything follows the heading before the next one of its level or higher. */
function hasSection(heading: SyntaxNode): boolean {
  const next = heading.nextSibling;
  if (!next) return false;
  const level = levelOf(next);
  return level === 0 || level > levelOf(heading);
}

/** What folding `heading` hides: its section without the empty lines at its end. */
function sectionOf(doc: Text, heading: SyntaxNode): Span | null {
  if (!hasSection(heading)) return null;
  const level = levelOf(heading);
  let next = heading.nextSibling;
  while (next && (levelOf(next) === 0 || levelOf(next) > level)) next = next.nextSibling;
  let last = next ? doc.lineAt(next.from).number - 1 : doc.lines;
  while (doc.line(last).text.trim() === "") last -= 1;
  const from = headingEnd(doc, heading);
  const { to } = doc.line(last);
  return to > from ? { from, to } : null;
}

function foldsOf(state: EditorState): Span[] {
  const found: Span[] = [];
  foldedRanges(state).between(0, state.doc.length, (from, to) => {
    found.push({ from, to });
  });
  return found;
}
/** The fold that starts at `pos`, if any. */
function foldFrom(state: EditorState, pos: number): Span | undefined {
  let found: Span | undefined;
  foldedRanges(state).between(pos, pos, (from, to) => {
    if (from === pos) found = { from, to };
  });
  return found;
}

/** The text of the heading that ends at `end`, for the screen reader. */
function nameAt(state: EditorState, end: number): string {
  let node: SyntaxNode | null = syntaxTree(state).resolveInner(end, -1);
  while (node && levelOf(node) === 0) node = node.parent;
  return node ? headingName(state.doc, node) : state.doc.lineAt(end).text.trim();
}

/** Hides `sections`; a cursor in one of them goes to the end of its heading. */
function hideSections(view: EditorView, sections: Span[], said: string, scroll: boolean): void {
  const { main } = view.state.selection;
  const around = sections
    .filter(({ from, to }) => main.to > from && main.from <= to)
    .sort((a, b) => a.from - b.from)[0];
  view.dispatch({
    effects: [...sections.map((section) => foldEffect.of(section)), EditorView.announce.of(said)],
    ...(around ? { selection: { anchor: around.from } } : {}),
    scrollIntoView: scroll,
  });
}

function showSections(view: EditorView, sections: Span[], said: string): void {
  view.dispatch({
    effects: [...sections.map((section) => unfoldEffect.of(section)), EditorView.announce.of(said)],
  });
}

/** Folds or unfolds the section whose heading ends at `pos`. */
function toggle(view: EditorView, pos: number): void {
  const { state } = view;
  const name = nameAt(state, pos);
  const fold = foldFrom(state, pos);
  if (fold) {
    showSections(view, [fold], t.fold.unfolded(name));
    return;
  }
  const tree = wholeTree(state);
  const heading = tree && headingsOf(tree).find((node) => headingEnd(state.doc, node) === pos);
  const section = heading ? sectionOf(state.doc, heading) : null;
  if (section) hideSections(view, [section], t.fold.folded(name), false);
}

/** Folds the innermost open section around the cursor; again, the one around that. */
function foldAtCursor(view: EditorView): boolean {
  const { state } = view;
  const tree = wholeTree(state);
  if (!tree) return false;
  const line = state.doc.lineAt(state.selection.main.head);
  const around: SyntaxNode[] = [];
  for (const heading of headingsOf(tree)) {
    if (heading.from > line.to) break;
    while (around.length > 0 && levelOf(around[around.length - 1]) >= levelOf(heading)) {
      around.pop();
    }
    around.push(heading);
  }
  for (const heading of around.reverse()) {
    const section = sectionOf(state.doc, heading);
    if (!section || foldFrom(state, section.from)) continue;
    hideSections(view, [section], t.fold.folded(nameAt(state, section.from)), true);
    return true;
  }
  return false;
}

function unfoldAtCursor(view: EditorView): boolean {
  const { doc, selection } = view.state;
  const fold = foldFrom(view.state, doc.lineAt(selection.main.head).to);
  if (!fold) return false;
  showSections(view, [fold], t.fold.unfolded(nameAt(view.state, fold.from)));
  return true;
}

/** Folds every section but the title's, which would hide the whole note. */
function foldAll(view: EditorView): boolean {
  const { state } = view;
  const tree = wholeTree(state);
  if (!tree) return false;
  const sections = headingsOf(tree)
    .filter((heading) => heading.prevSibling !== null)
    .map((heading) => sectionOf(state.doc, heading))
    .filter((section): section is Span => section !== null && !foldFrom(state, section.from));
  if (sections.length === 0) return false;
  hideSections(view, sections, t.fold.allFolded, true);
  return true;
}

function unfoldAll(view: EditorView): boolean {
  const folds = foldsOf(view.state);
  if (folds.length === 0) return false;
  showSections(view, folds, t.fold.allUnfolded);
  return true;
}

/** Runs a command of the View menu; `false` if there was nothing to do. */
export function runFold(view: EditorView, command: FoldCommand): boolean {
  switch (command) {
    case "fold":
      return foldAtCursor(view);
    case "unfold":
      return unfoldAtCursor(view);
    case "fold-all":
      return foldAll(view);
    case "unfold-all":
      return unfoldAll(view);
  }
}

// --- The outline ---

/** A heading of the note, for the outline. */
export interface OutlineEntry {
  name: string;
  /** 1 for the highest level in the note. */
  level: number;
  /** The end of the heading's text. */
  pos: number;
  /** The reader is in its section, before the next heading. */
  current: boolean;
}

/** The headings of the note, in order. */
export function outlineOf(view: EditorView): OutlineEntry[] {
  const { state } = view;
  const tree = wholeTree(state);
  const headings = tree ? headingsOf(tree) : [];
  const highest = Math.min(...headings.map(levelOf));
  // Where the cursor is if it is in view, or else what is at the top.
  const { scrollTop, clientHeight } = view.scrollDOM;
  const cursor = view.lineBlockAt(state.selection.main.head);
  const seen = cursor.bottom > scrollTop && cursor.top < scrollTop + clientHeight;
  const place = seen ? cursor.from : view.lineBlockAtHeight(scrollTop + TOP_MARGIN * 2).from;
  const at = headings.filter(({ from }) => from <= place).length - 1;
  return headings.map((heading, index) => ({
    name: headingName(state.doc, heading),
    level: levelOf(heading) - highest + 1,
    pos: headingEnd(state.doc, heading),
    current: index === at,
  }));
}

/** Room above a heading that the outline went to (px). */
const TOP_MARGIN = 8;

/** Goes to the heading that ends at `pos`, at the top of the view, and opens its section. */
export function goToHeading(view: EditorView, pos: number): void {
  const fold = foldFrom(view.state, pos);
  view.dispatch({
    selection: { anchor: pos },
    effects: [
      ...(fold ? [unfoldEffect.of(fold)] : []),
      EditorView.scrollIntoView(view.state.doc.lineAt(pos).from, {
        y: "start",
        yMargin: TOP_MARGIN,
      }),
    ],
    userEvent: "select",
  });
}

// --- What opens a section again ---

/** The places `tr` changes, in the text before it. */
function changedIn(tr: Transaction): Span[] {
  const found: Span[] = [];
  tr.changes.iterChangedRanges((from, to) => {
    found.push({ from, to });
  });
  return found;
}

/** The folds `tr` must open: hidden text it changes or selects into, or a heading it ends. */
function opened(tr: Transaction): StateEffect<Span>[] {
  if (!tr.docChanged && !tr.selection) return [];
  const effects: StateEffect<Span>[] = [];
  for (const fold of foldsOf(tr.startState)) {
    // As CodeMirror moves the fold itself.
    const from = tr.changes.mapPos(fold.from, 1);
    const to = tr.changes.mapPos(fold.to, -1);
    if (from >= to) continue; // gone with its text
    let open =
      (tr.docChanged && !endsHeading(tr.newDoc, from)) ||
      changedIn(tr).some((change) => change.to > fold.from && change.from <= fold.to);
    if (tr.selection) {
      const inside = (pos: number): boolean => pos > from && pos < to;
      open ||= tr.selection.ranges.some(
        (r) => inside(r.from) || inside(r.to) || (tr.docChanged && r.empty && r.from === to),
      );
    }
    if (open) effects.push(unfoldEffect.of({ from, to }));
  }
  return effects;
}

const openWhenReached = EditorState.transactionExtender.of((tr) => {
  const effects = opened(tr);
  return effects.length > 0 ? { effects } : null;
});

/**
 * Deleting from the cursor (⌃K, Delete, ⇧⌘K) takes a line as it is on screen,
 * and so the hidden section with it. It only opens the section; what is
 * selected across a folded section is deleted as anywhere else.
 */
const keepHiddenText = EditorState.transactionFilter.of((tr) => {
  if (!tr.isUserEvent("delete") || !tr.docChanged) return tr;
  const selected = tr.startState.selection.ranges;
  const reached = foldsOf(tr.startState).filter((fold) => {
    if (selected.some((r) => r.from <= fold.from && r.to >= fold.to)) return false;
    return changedIn(tr).some(({ from, to }) => to > fold.from && from < fold.to);
  });
  if (reached.length === 0) return tr;
  // Sections folded inside the one that opens stay folded.
  const outer = reached.filter(
    (fold) => !reached.some((other) => other.from < fold.from && other.to >= fold.to),
  );
  return { effects: outer.map((fold) => unfoldEffect.of(fold)) };
});

/**
 * The cursor stays before the "…" of a folded heading, where typing goes into
 * the heading: behind it, it would go to the end of the hidden text.
 */
const cursorAtHeading = EditorState.transactionFilter.of((tr) => {
  const main = tr.selection?.main;
  if (tr.docChanged || !main?.empty || tr.newSelection.ranges.length > 1) return tr;
  if (tr.effects.some((effect) => effect.is(unfoldEffect))) return tr;
  const fold = foldsOf(tr.startState)
    .filter(({ to }) => to === main.head)
    .sort((a, b) => a.from - b.from)[0];
  return fold ? [tr, { selection: EditorSelection.cursor(fold.from) }] : tr;
});

/** → at the end of a folded heading goes on below its section. */
function stepOver(view: EditorView): boolean {
  const { main } = view.state.selection;
  const fold = main.empty ? foldFrom(view.state, main.head) : undefined;
  if (!fold) return false;
  if (fold.to < view.state.doc.length) {
    view.dispatch({
      selection: { anchor: fold.to + 1 },
      scrollIntoView: true,
      userEvent: "select",
    });
  }
  return true;
}

// --- The arrow after a heading ---

function arrow(view: EditorView, folded: boolean, name: string): HTMLElement {
  const button = document.createElement("button");
  button.type = "button";
  button.className = folded ? "cm-fold cm-folded" : "cm-fold";
  button.tabIndex = -1; // the keys do it; Tab does not stop at every heading
  button.title = folded ? t.fold.unfold : t.fold.fold;
  button.setAttribute("aria-label", t.fold.section(name));
  button.setAttribute("aria-expanded", String(!folded));
  const sign = document.createElement("span");
  sign.className = "cm-fold-sign";
  sign.textContent = "›";
  button.append(sign);
  if (folded) button.append("…");
  // The cursor stays where it is, and on the iPhone the keyboard does not come up.
  button.addEventListener("mousedown", (event) => {
    event.preventDefault();
  });
  button.addEventListener("click", (event) => {
    event.preventDefault();
    toggle(view, view.posAtDOM(button));
  });
  return button;
}

class OpenArrow extends WidgetType {
  constructor(private readonly name: string) {
    super();
  }
  override eq(other: OpenArrow): boolean {
    return other.name === this.name;
  }
  override toDOM(view: EditorView): HTMLElement {
    return arrow(view, false, this.name);
  }
  override ignoreEvent(): boolean {
    return true;
  }
}

function openArrows(view: EditorView): DecorationSet {
  const { state } = view;
  const found: Range<Decoration>[] = [];
  for (const { from, to } of view.visibleRanges) {
    syntaxTree(state).iterate({
      from,
      to,
      enter: ({ node }) => {
        if (levelOf(node) === 0) return;
        const end = headingEnd(state.doc, node);
        if (end >= from && end <= to && isTopLevel(node) && hasSection(node)) {
          if (!foldFrom(state, end)) {
            const widget = new OpenArrow(nameAt(state, end));
            found.push(Decoration.widget({ widget, side: 1 }).range(end));
          }
        }
        return false;
      },
    });
  }
  return Decoration.set(found, true);
}

const arrows = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = openArrows(view);
    }
    update(update: ViewUpdate): void {
      if (
        update.docChanged ||
        update.viewportChanged ||
        foldedRanges(update.startState) !== foldedRanges(update.state) ||
        syntaxTree(update.startState) !== syntaxTree(update.state)
      ) {
        this.decorations = openArrows(update.view);
      }
    }
  },
  { decorations: (plugin) => plugin.decorations },
);

const theme = EditorView.theme({
  ".cm-fold": {
    font: "inherit",
    fontSize: "1rem",
    lineHeight: "1",
    color: "var(--muted)",
    background: "none",
    border: "none",
    borderRadius: "4px",
    minHeight: "0",
    // Room for a finger, without making the line higher.
    padding: "10px 16px",
    margin: "-10px 0",
    cursor: "pointer",
  },
  ".cm-fold-sign": {
    display: "inline-block",
    fontSize: "1.4rem",
    lineHeight: "1rem",
    transform: "rotate(90deg)",
  },
  ".cm-folded .cm-fold-sign": { transform: "none", marginRight: "0.3em" },
  // With a mouse the arrow of an open section shows when pointed at.
  "@media (hover: hover)": {
    ".cm-fold": { padding: "2px 6px", margin: "-2px 0" },
    ".cm-fold:not(.cm-folded)": { opacity: "0" },
    ".cm-line:hover .cm-fold, .cm-fold:focus-visible": { opacity: "1" },
    ".cm-fold:hover": { color: "var(--fg)" },
  },
});

/** Folds the sections of a note, in both the live preview and the source view. */
export function headingFolding(): Extension {
  return [
    codeFolding({
      preparePlaceholder: (state, { from }) => nameAt(state, from),
      placeholderDOM: (view, _onclick, name) => arrow(view, true, String(name)),
    }),
    EditorView.atomicRanges.of((view) => foldedRanges(view.state)),
    openWhenReached,
    keepHiddenText,
    cursorAtHeading,
    Prec.high(
      keymap.of([
        { key: "ArrowRight", run: stepOver },
        { mac: "Ctrl-f", run: stepOver },
      ]),
    ),
    arrows,
    theme,
  ];
}
