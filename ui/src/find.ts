// SPDX-License-Identifier: Apache-2.0
// Find and replace in the open note: a bar above the text, on
// @codemirror/search. The front matter is left out, as no replacement may
// change a note's `id` or dates, and text matches as a whole: "schon" is not
// "schön", though both may be stored composed or decomposed. Every replacement
// is an edit made by a control (ADR-0066 rule 5), and Replace All is one step
// to undo.

import {
  closeSearchPanel,
  findNext,
  findPrevious,
  getSearchQuery,
  openSearchPanel,
  replaceAll,
  replaceNext,
  search,
  searchPanelOpen,
  SearchQuery,
  setSearchQuery,
} from "@codemirror/search";
import { EditorState, type Extension, Prec, type Text } from "@codemirror/state";
import { EditorView, keymap, type Panel, type ViewUpdate } from "@codemirror/view";
import { redo, undo } from "@codemirror/commands";
import { byControl } from "./by-control";
import { t } from "./strings";

/** Matches counted at most; beyond, the bar shows "1000+". */
const COUNTED = 1000;
/** Selected text up to this length is searched for when the bar opens. */
const LONGEST_SELECTION = 200;

export interface Finder {
  extension: Extension;
  /** Opens the bar, with the fields for replacing if `replacing`, and goes to its field. */
  open(view: EditorView, replacing: boolean): void;
  /** Goes to the next or the previous match; opens the bar if there is nothing to find yet. */
  step(view: EditorView, forward: boolean): void;
  /** Whether Undo belongs to the text being typed into the bar instead of the note. */
  isTyping(): boolean;
}

/** Whether the bar is open and shows a match, whose source the live preview then shows. */
export function showsMatch(state: EditorState): boolean {
  return searchPanelOpen(state) && !state.selection.main.empty;
}

const plain = (text: string, matchCase: boolean): string => {
  const normal = text.normalize("NFKD");
  return matchCase ? normal : normal.toLowerCase();
};

/**
 * Finds text in the notes of one editor. `bodyStart` says where a note's text
 * begins, after its front matter. What was searched for last stays for the
 * next note.
 */
export function createFinder(bodyStart: (doc: Text) => number): Finder {
  const last = { search: "", replace: "", matchCase: false, wholeWord: false };
  let replacing = false;
  let bar: Bar | null = null;

  let known: { doc: Text; start: number } | null = null;
  const startOf = (doc: Text): number => {
    if (known?.doc !== doc) known = { doc, start: bodyStart(doc) };
    return known.start;
  };

  /** The query for `last`. */
  function query(): SearchQuery {
    const { search, replace, matchCase, wholeWord } = last;
    const wanted = plain(search, matchCase);
    return new SearchQuery({
      search,
      replace,
      caseSensitive: matchCase,
      wholeWord,
      literal: true,
      test: (match, state, from, to) =>
        from >= startOf(state.doc) &&
        // The cursor compares character by character without accents, so it
        // would take the "a" of "ä" for "a".
        plain(match, matchCase) === wanted &&
        !/^\p{M}/u.test(state.sliceDoc(to, to + 2)),
    });
  }

  /** The bar; CodeMirror makes one each time it opens. */
  class Bar implements Panel {
    readonly dom = document.createElement("div");
    readonly top = true;
    /** Text was typed into a field since the last replacement. */
    typing = false;
    private readonly find = field(t.find.find);
    private readonly replacement = field(t.find.replaceWith);
    private readonly count = document.createElement("span");
    private readonly replaceRow = document.createElement("div");
    private readonly toggle: HTMLButtonElement;
    private readonly matchCase: HTMLButtonElement;
    private readonly wholeWord: HTMLButtonElement;
    private readonly acting: HTMLButtonElement[];
    private readonly replacers: HTMLButtonElement[];
    /** Where the search for the text being typed starts. */
    private anchor: number;
    private matches: { from: number; to: number }[] = [];
    private more = false;
    /** What a replacement did, shown until the next change. */
    private said: string | null = null;

    constructor(private readonly view: EditorView) {
      this.anchor = view.state.selection.main.from;
      this.dom.className = "find-bar";
      this.dom.setAttribute("role", "search");
      this.dom.setAttribute("aria-label", t.find.label);
      this.find.setAttribute("main-field", "true"); // CodeMirror looks for it
      this.count.className = "find-count";

      const previous = button("‹", t.find.previous, () => {
        this.step(false);
      });
      const next = button("›", t.find.next, () => {
        this.step(true);
      });
      this.matchCase = button("Aa", t.find.matchCase, () => {
        last.matchCase = !last.matchCase;
        this.changed();
      });
      this.wholeWord = button("", t.find.wholeWord, () => {
        last.wholeWord = !last.wholeWord;
        this.changed();
      });
      const word = document.createElement("span");
      word.className = "find-word";
      word.textContent = "ab";
      this.wholeWord.append(word);
      this.toggle = button(t.find.replaceMore, t.find.showReplace, () => {
        replacing = !replacing;
        this.show();
        if (replacing) this.replacement.focus();
      });
      const done = button(t.find.done, t.find.close, () => {
        this.close();
      });
      const one = button(t.find.replace, t.find.replaceTitle, () => {
        this.replaceOne();
      });
      const all = button(t.find.replaceAll, t.find.replaceAllTitle, () => {
        this.replaceAll();
      });
      this.acting = [previous, next];
      this.replacers = [one, all];

      const findRow = document.createElement("div");
      findRow.className = "find-row";
      const steps = document.createElement("span");
      steps.className = "find-steps";
      steps.append(previous, next, this.matchCase, this.wholeWord, this.toggle, done);
      findRow.append(this.find, this.count, steps);
      this.replaceRow.className = "find-row";
      this.replaceRow.append(this.replacement, one, all);
      this.dom.append(findRow, this.replaceRow);

      this.find.addEventListener("input", () => {
        last.search = this.find.value;
        this.typing = true;
        this.changed();
      });
      this.replacement.addEventListener("input", () => {
        last.replace = this.replacement.value;
        this.typing = true;
        view.dispatch({ effects: setSearchQuery.of(query()) });
      });
      this.dom.addEventListener("keydown", (event) => {
        this.key(event);
      });
      this.fill();
    }

    mount(): void {
      this.find.focus();
      this.find.select();
    }

    destroy(): void {
      if (bar === this) bar = null;
    }

    update(update: ViewUpdate): void {
      const asked = getSearchQuery(update.startState) !== getSearchQuery(update.state);
      if (update.docChanged) {
        this.anchor = update.changes.mapPos(this.anchor);
        this.said = null;
      }
      if (update.selectionSet && !asked) {
        this.anchor = update.state.selection.main.from;
        this.said = null;
      }
      if (update.docChanged || asked) this.collect();
      this.show();
    }

    /** Puts the query kept in `last` into the fields, and looks for it. */
    fill(): void {
      this.find.value = last.search;
      this.replacement.value = last.replace;
      this.collect();
      this.show();
    }

    /** The text to find or how to find it changed: goes to the first match from where it began. */
    changed(): void {
      const { state } = this.view;
      const wanted = query();
      const first = (from: number) => {
        const found = wanted.getCursor(state, from).next();
        return found.done ? null : found.value;
      };
      const match = wanted.valid ? (first(this.anchor) ?? first(0)) : null;
      const selection = match ? { anchor: match.from, head: match.to } : { anchor: this.anchor };
      this.said = null;
      this.view.dispatch({
        selection,
        effects: [
          setSearchQuery.of(wanted),
          ...(match ? [EditorView.scrollIntoView(match.from, { y: "nearest", yMargin: 60 })] : []),
        ],
        userEvent: "select.search",
      });
    }

    step(forward: boolean): void {
      if (forward) findNext(this.view);
      else findPrevious(this.view);
    }

    private replaceOne(): void {
      const before = this.view.state.doc;
      replaceNext(this.view);
      if (this.view.state.doc !== before) this.typing = false;
    }

    private replaceAll(): void {
      // Every one, also past those the bar counts.
      let count = 0;
      const cursor = query().getCursor(this.view.state);
      while (!cursor.next().done) count += 1;
      if (!replaceAll(this.view)) return;
      this.typing = false;
      this.said = t.find.replaced(count);
      this.show();
    }

    close(): void {
      // By touch the focus goes nowhere, so the keyboard does not come up.
      if (!matchMedia("(hover: hover)").matches && document.activeElement instanceof HTMLElement) {
        document.activeElement.blur();
      }
      closeSearchPanel(this.view);
    }

    private key(event: KeyboardEvent): void {
      if (event.isComposing) return;
      const mod = event.metaKey || event.ctrlKey;
      if (event.key === "Escape") {
        this.close();
      } else if (event.key === "Enter" && event.target === this.find) {
        this.step(!event.shiftKey);
      } else if (event.key === "Enter" && event.target === this.replacement) {
        if (mod) this.replaceAll();
        else this.replaceOne();
      } else if (mod && !event.altKey && event.key.toLowerCase() === "z" && !this.typing) {
        // After a replacement, ⌘Z takes it back, although the field has the focus.
        if (event.shiftKey) redo(this.view);
        else undo(this.view);
      } else {
        return;
      }
      event.preventDefault();
      event.stopPropagation();
    }

    /** Finds the matches again, to count them. */
    private collect(): void {
      this.matches = [];
      this.more = false;
      const wanted = query();
      if (!wanted.valid) return;
      const cursor = wanted.getCursor(this.view.state);
      for (let found = cursor.next(); !found.done; found = cursor.next()) {
        if (this.matches.length === COUNTED) {
          this.more = true;
          break;
        }
        this.matches.push({ from: found.value.from, to: found.value.to });
      }
    }

    private show(): void {
      const { from, to } = this.view.state.selection.main;
      const at = this.matches.findIndex((match) => match.from === from && match.to === to);
      const count = this.matches.length;
      this.count.textContent =
        this.said ?? (last.search === "" ? "" : t.find.count(at + 1, count, this.more));
      this.count.classList.toggle("find-none", last.search !== "" && count === 0);
      for (const control of [...this.acting, ...this.replacers]) control.disabled = count === 0;
      this.matchCase.setAttribute("aria-pressed", String(last.matchCase));
      this.wholeWord.setAttribute("aria-pressed", String(last.wholeWord));
      const { readOnly } = this.view.state;
      this.toggle.hidden = readOnly;
      this.toggle.setAttribute("aria-expanded", String(replacing));
      this.replaceRow.hidden = readOnly || !replacing;
    }

    /** Goes to the field: that for replacing if asked for and there is something to find. */
    focus(toReplacement: boolean): void {
      const target = toReplacement && last.search !== "" ? this.replacement : this.find;
      target.focus();
      target.select();
    }
  }

  function open(view: EditorView, withReplace: boolean): void {
    const { state } = view;
    const { from, to } = state.selection.main;
    const selected = to - from <= LONGEST_SELECTION ? state.sliceDoc(from, to) : "";
    if (selected.trim() !== "" && !selected.includes("\n") && from >= startOf(state.doc)) {
      last.search = selected;
    }
    if (withReplace) replacing = true;
    else if (!searchPanelOpen(state)) replacing = false;
    if (!searchPanelOpen(state)) openSearchPanel(view);
    // CodeMirror put a query of its own there when it opened the bar.
    view.dispatch({ effects: setSearchQuery.of(query()) });
    bar?.fill();
    bar?.focus(withReplace && !view.state.readOnly);
  }

  return {
    open,
    step(view, forward) {
      if (!searchPanelOpen(view.state)) {
        open(view, false);
        if (last.search !== "") view.focus();
      }
      if (last.search === "") bar?.focus(false);
      else bar?.step(forward);
    },
    isTyping: () => bar !== null && bar.typing && bar.dom.contains(document.activeElement),
    extension: [
      search({
        top: true,
        literal: true,
        createPanel: (view) => (bar = new Bar(view)),
        scrollToMatch: (range) => EditorView.scrollIntoView(range, { y: "nearest", yMargin: 60 }),
      }),
      // Esc in the note closes the bar too; the preview's own keys come later.
      Prec.high(
        keymap.of([
          {
            key: "Escape",
            run: (view) => {
              if (!searchPanelOpen(view.state)) return false;
              bar?.close();
              return true;
            },
          },
        ]),
      ),
      EditorState.transactionExtender.of((tr) =>
        tr.isUserEvent("input.replace") && tr.docChanged
          ? { annotations: byControl.of(true) }
          : null,
      ),
      // What the screen reader says, in the app's words.
      EditorState.phrases.of({
        "current match": t.find.currentMatch,
        "on line": t.find.onLine,
        "replaced match on line $": t.find.replacedOnLine,
        "replaced $ matches": t.find.replacedMatches,
      }),
      theme,
    ],
  };
}

function field(label: string): HTMLInputElement {
  const input = document.createElement("input");
  input.type = "text";
  input.placeholder = label;
  input.setAttribute("aria-label", label);
  input.autocomplete = "off";
  input.autocapitalize = "off";
  input.setAttribute("autocorrect", "off");
  // Without spell checking iOS also leaves quotes straight, as they are in code.
  input.spellcheck = false;
  input.enterKeyHint = "search";
  return input;
}

function button(text: string, title: string, run: () => void): HTMLButtonElement {
  const made = document.createElement("button");
  made.type = "button";
  made.className = "small";
  made.textContent = text;
  made.title = title;
  if (text !== title) made.setAttribute("aria-label", title);
  // The field or the note keeps the focus, and on the iPhone the keyboard stays.
  made.addEventListener("mousedown", (event) => {
    event.preventDefault();
  });
  made.addEventListener("click", run);
  return made;
}

const theme = EditorView.theme({
  ".cm-panels": { backgroundColor: "var(--panel)", color: "var(--fg)", zIndex: "5" },
  ".cm-panels-top": { borderBottom: "1px solid var(--line)" },
  ".cm-searchMatch": { backgroundColor: "var(--match)", borderRadius: "2px" },
  ".cm-searchMatch-selected, .cm-searchMatch-selected *": {
    backgroundColor: "var(--match-current)",
    color: "#1d1d1f",
  },
});
