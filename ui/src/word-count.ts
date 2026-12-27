// SPDX-License-Identifier: Apache-2.0
// Counts the words of the open note, or of the text selected in it, for the
// line under the note. The core counts (`word_count.rs`); this says when.
import type { Extension } from "@codemirror/state";
import { type EditorView, ViewPlugin, type ViewUpdate } from "@codemirror/view";

import type { WordCount } from "./types";

export interface WordCounter {
  /** Counts the words in `text`, or in the part `selected` (from, to) of it. */
  count: (text: string, selected: [number, number] | null) => Promise<WordCount>;
  /** Shows a count; `null` if the editor is empty. */
  show: (count: WordCount | null, selected: boolean) => void;
}

/** How long typing or selecting rests before the words are counted again. */
const REST_MS = 250;

/** Counts when a note is loaded, and again after its text or the selection changed. */
export function wordCounting(counter: WordCounter): Extension {
  return ViewPlugin.fromClass(
    class {
      private timer: number | undefined;
      /** Raised by every change, so that a late answer to an older one is dropped. */
      private asked = 0;

      constructor(private readonly view: EditorView) {
        void this.count();
      }

      update(update: ViewUpdate): void {
        const selected =
          update.selectionSet &&
          !(update.startState.selection.main.empty && update.state.selection.main.empty);
        if (!update.docChanged && !selected) return;
        this.asked += 1;
        window.clearTimeout(this.timer);
        this.timer = window.setTimeout(() => void this.count(), REST_MS);
      }

      destroy(): void {
        this.asked += 1;
        window.clearTimeout(this.timer);
      }

      private async count(): Promise<void> {
        const { doc, selection } = this.view.state;
        const { empty, from, to } = selection.main;
        const asked = ++this.asked;
        if (doc.length === 0) {
          counter.show(null, false);
          return;
        }
        let count: WordCount | null = null;
        try {
          count = await counter.count(doc.toString(), empty ? null : [from, to]);
        } catch {
          // Nothing depends on the count: rather none than an error in the way.
        }
        if (asked === this.asked) counter.show(count, !empty);
      }
    },
  );
}
