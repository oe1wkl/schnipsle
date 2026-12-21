// SPDX-License-Identifier: Apache-2.0
// The mark on an edit made by a control rather than by typing: a file
// inserted, a task ticked, a transposition applied, a tag removed
// (ADR-0066 rule 5). The iPhone's undo does not reach such edits, so the bar
// under the note offers Undo after one.
import { Annotation } from "@codemirror/state";

/** Marks a transaction as an edit made by a control. */
export const byControl = Annotation.define<true>();
