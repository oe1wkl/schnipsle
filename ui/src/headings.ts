// SPDX-License-Identifier: Apache-2.0
// The headings of the open note, read from the editor's syntax tree: what the
// outline lists and what folding hides below them. Nothing is stored.

import { ensureSyntaxTree } from "@codemirror/language";
import type { EditorState, Text } from "@codemirror/state";
import type { SyntaxNode, Tree } from "@lezer/common";

/** Parsing the rest of a long note may take this long (ms), once. */
const PARSE_TIME = 1000;

const HEADING_NAME = /^(?:ATX|Setext)Heading([1-6])$/;
/** The level of a heading, 0 for anything else. */
export const levelOf = (node: SyntaxNode | undefined): number =>
  Number(HEADING_NAME.exec(node?.name ?? "")?.[1] ?? 0);

/** Headings in quotes and lists have no section of their own. */
export const isTopLevel = (node: SyntaxNode): boolean => node.parent?.name === "Document";

/** The complete syntax tree, as a heading may be far below what is on screen. */
export const wholeTree = (state: EditorState): Tree | null =>
  ensureSyntaxTree(state, state.doc.length, PARSE_TIME);

/** The headings of the note that can have a section, in order. */
export function headingsOf(tree: Tree): SyntaxNode[] {
  const found: SyntaxNode[] = [];
  tree.iterate({
    enter: ({ node }) => {
      if (levelOf(node) > 0 && isTopLevel(node)) found.push(node);
      // Past the note itself and its body after the front matter, only blocks follow.
      return node.parent === null || node.name === "Document" || node.name === "Body";
    },
  });
  return found;
}

/** The end of the heading's text, before the line that underlines it, if any. */
export function headingEnd(doc: Text, heading: SyntaxNode): number {
  const last = doc.lineAt(heading.to);
  return heading.name.startsWith("Setext") ? doc.line(last.number - 1).to : last.to;
}

/** Signs that a heading's name leaves out. */
const MARKS = new Set([
  "HeaderMark",
  "EmphasisMark",
  "StrikethroughMark",
  "CodeMark",
  "LinkMark",
  "LinkTitle",
  "LinkLabel",
]);

/** The heading's text without its Markdown, such as "Going there" for `## *Going* there`. */
export function headingName(doc: Text, heading: SyntaxNode): string {
  let name = "";
  const read = (node: SyntaxNode): void => {
    let pos = node.from;
    for (let child = node.firstChild; child; child = child.nextSibling) {
      name += doc.sliceString(pos, child.from);
      pos = child.to;
      const address = child.name === "URL" && (node.name === "Link" || node.name === "Image");
      if (address || MARKS.has(child.name)) continue;
      if (child.name === "Escape") name += doc.sliceString(child.from + 1, child.to);
      else read(child);
    }
    name += doc.sliceString(pos, node.to);
  };
  read(heading);
  return name.replace(/\s+/g, " ").trim();
}
