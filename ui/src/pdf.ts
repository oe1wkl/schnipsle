// SPDX-License-Identifier: Apache-2.0
// PDFs shown in notes (format.md §5.5, ADR-0062). An image whose destination
// is a PDF shows the PDF's first page with its page count, and all pages on
// request. The native side draws the pages (`pdf_info`, `pdf_page`) and the
// note shows them as pictures, in a block widget from a state field, as
// scores have. On the line being edited the Markdown shows, with the PDF
// below it, as for pictures.

import { invoke } from "@tauri-apps/api/core";
import { syntaxTree } from "@codemirror/language";
import {
  type EditorState,
  type Extension,
  Facet,
  type Range,
  StateEffect,
  StateField,
} from "@codemirror/state";
import {
  Decoration,
  type DecorationSet,
  EditorView,
  ViewPlugin,
  WidgetType,
} from "@codemirror/view";
import type { SyntaxNode } from "@lezer/common";
import { t } from "./strings";

/** A PDF's page sizes in points, as shown, and whether it needs a password. */
export interface PdfInfo {
  pages: { width: number; height: number }[];
  locked: boolean;
}

/** What the editor asks of the app about PDFs; one for the open note. */
export interface PdfHost {
  info(url: string): Promise<PdfInfo>;
  /** The page sizes once `info` has them, for the editor's heights. */
  known(url: string): PdfInfo | undefined;
  /** Calls `listener` when a PDF's page sizes arrive; returns the way to stop. */
  onInfo(listener: () => void): () => void;
  /** Page `index` (from 0), `width` pixels wide, as an object URL. */
  page(url: string, index: number, width: number): Promise<string>;
  /** Whether all pages show; kept while the note stays open. */
  expanded(url: string): boolean;
  setExpanded(url: string, all: boolean): void;
  /** Opens the PDF with the system's viewer; `null` where that cannot be done. */
  opener(): ((url: string) => void) | null;
}

/**
 * Whether an image with the destination `link`, as written, shows a PDF
 * (format.md §5.5): a relative path whose file name ends in `.pdf`, case
 * ignored, once a `?query` or `#fragment` is removed and the path is
 * percent-decoded. As `schnipsle_core::documents::is_document_link`.
 */
export function isDocumentLink(link: string): boolean {
  let dest = link.trim();
  if (dest.startsWith("<") && dest.endsWith(">")) dest = dest.slice(1, -1);
  const path = dest.split(/[#?]/)[0] ?? "";
  let decoded: string;
  try {
    decoded = decodeURIComponent(path);
  } catch {
    return false;
  }
  if (decoded.startsWith("/") || decoded.includes(":") || decoded.includes("\\")) return false;
  const name = decoded.slice(decoded.lastIndexOf("/") + 1);
  return name.length > 4 && name.toLowerCase().endsWith(".pdf");
}

/** The file name a link points to, for a PDF without a description. */
function fileName(link: string): string {
  const dest = link.trim().replace(/^<(.*)>$/, "$1");
  const path = dest.split(/[#?]/)[0] ?? dest;
  const name = path.slice(path.lastIndexOf("/") + 1);
  try {
    return decodeURIComponent(name);
  } catch {
    return name;
  }
}

/**
 * The kind and text of a command's error. Not `asError` from dom.ts, which
 * needs the app's page; the kinds here are worded by the PDF block itself.
 */
function errorOf(e: unknown): { kind: string; message: string } {
  if (typeof e !== "object" || e === null) return { kind: "other", message: String(e) };
  const { kind, message } = e as { kind?: unknown; message?: unknown };
  return {
    kind: typeof kind === "string" ? kind : "other",
    message: typeof message === "string" ? message : "",
  };
}

/** PNG or JPEG, from the first byte the native side sent. */
function pictureType(bytes: ArrayBuffer): string {
  const first = new Uint8Array(bytes, 0, Math.min(1, bytes.byteLength))[0];
  return first === 0x89 ? "image/png" : first === 0xff ? "image/jpeg" : "";
}

/**
 * Page sizes and drawn pages of the PDFs the open note shows, as object URLs,
 * released when another note opens. `notePath` is the open note, or `null`.
 * A failure is kept too, as for pictures, so moving the cursor does not ask
 * again; opening the note again does.
 */
export function createPdfCache(notePath: () => string | null): PdfHost & {
  forget(): void;
  setOpener(open: ((url: string) => void) | null): void;
} {
  let infos = new Map<string, Promise<PdfInfo>>();
  let known = new Map<string, PdfInfo>();
  let pages = new Map<string, Promise<string>>();
  let expanded = new Set<string>();
  let open: ((url: string) => void) | null = null;
  const listeners = new Set<() => void>();

  return {
    info(url) {
      const path = notePath();
      if (path === null) return Promise.reject(new Error("no note open"));
      let info = infos.get(url);
      if (!info) {
        const asked = infos;
        info = invoke<PdfInfo>("pdf_info", { notePath: path, link: url });
        infos.set(url, info);
        info.then(
          (found) => {
            if (asked !== infos) return; // another note opened meanwhile
            known.set(url, found);
            for (const listener of listeners) listener();
          },
          () => undefined,
        );
      }
      return info;
    },
    known: (url) => known.get(url),
    onInfo(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    page(url, index, width) {
      const path = notePath();
      if (path === null) return Promise.reject(new Error("no note open"));
      const key = `${url}\u0000${String(index)}\u0000${String(width)}`;
      let page = pages.get(key);
      if (!page) {
        page = invoke<ArrayBuffer>("pdf_page", {
          notePath: path,
          link: url,
          page: index,
          width,
        }).then((bytes) => URL.createObjectURL(new Blob([bytes], { type: pictureType(bytes) })));
        pages.set(key, page);
      }
      return page;
    },
    expanded: (url) => expanded.has(url),
    setExpanded(url, all) {
      if (all) expanded.add(url);
      else expanded.delete(url);
    },
    opener: () => open,
    setOpener(opener) {
      open = opener;
    },
    forget() {
      for (const page of pages.values()) {
        page.then(
          (url) => {
            URL.revokeObjectURL(url);
          },
          () => undefined,
        );
      }
      infos = new Map();
      known = new Map();
      pages = new Map();
      expanded = new Set();
    },
  };
}

const pdfHost = Facet.define<PdfHost, PdfHost | null>({
  combine: (hosts) => hosts[0] ?? null,
});

/** The app's PDFs for this editor; without it PDFs show as Markdown. */
export function pdfHostOf(host: PdfHost): Extension {
  return pdfHost.of(host);
}

/** Page sizes arrived, or all pages were asked for: the blocks are built again. */
const pdfChanged = StateEffect.define();

/** The observer that loads a PDF block's later pages, by the block's element. */
const observers = new WeakMap<HTMLElement, IntersectionObserver>();

/** The width pages were last drawn at, in CSS pixels, for estimated heights. */
let columnWidth = 576;
/** The bar above the pages, the gap between pages and the block's margins, in CSS pixels. */
const BAR = 26;
const GAP = 8;
const MARGINS = 12;

/**
 * The height a PDF's block will have, from its page sizes, so the editor's
 * heights are right before any page arrives (ADR-0062); -1 while unknown.
 */
function estimatedHeight(host: PdfHost, url: string): number {
  const info = host.known(url);
  if (!info) return -1;
  if (info.locked || info.pages.length === 0) return BAR + MARGINS + 20;
  const shown = host.expanded(url) ? info.pages : info.pages.slice(0, 1);
  const pages = shown.reduce((sum, page) => sum + (columnWidth * page.height) / page.width, 0);
  return Math.round(BAR + MARGINS + pages + GAP * (shown.length - 1));
}

/** A PDF in live preview: its pages, its name and page count, and its buttons. */
class PdfWidget extends WidgetType {
  private readonly height: number;
  private readonly all: boolean;

  constructor(
    private readonly url: string,
    private readonly name: string,
    private readonly host: PdfHost,
  ) {
    super();
    this.height = estimatedHeight(host, url);
    this.all = host.expanded(url);
  }

  override eq(other: PdfWidget): boolean {
    return (
      other.url === this.url &&
      other.name === this.name &&
      other.host === this.host &&
      other.height === this.height &&
      other.all === this.all
    );
  }

  override get estimatedHeight(): number {
    return this.height;
  }

  override toDOM(view: EditorView): HTMLElement {
    const words = t.editor.pdf;
    const box = document.createElement("div");
    box.className = "cm-pdf";
    box.setAttribute("role", "group");
    box.setAttribute("aria-label", words.label(this.name));

    const bar = document.createElement("div");
    bar.className = "cm-pdf-bar";
    const title = document.createElement("span");
    title.className = "cm-pdf-name";
    title.textContent = this.name;
    const count = document.createElement("span");
    count.className = "cm-pdf-count";
    count.textContent = words.loading;
    const toggle = button(this.all ? words.firstPage : words.allPages);
    toggle.setAttribute("aria-pressed", String(this.all));
    toggle.hidden = true;
    toggle.addEventListener("click", () => {
      this.host.setExpanded(this.url, !this.all);
      view.dispatch({ effects: pdfChanged.of(null) });
    });
    bar.append(title, count, toggle);
    const open = this.host.opener();
    if (open) {
      const openButton = button(words.open);
      openButton.title = words.openTitle;
      openButton.addEventListener("click", () => {
        open(this.url);
      });
      bar.append(openButton);
    }

    const pages = document.createElement("div");
    pages.className = "cm-pdf-pages";
    const problem = document.createElement("div");
    problem.className = "cm-pdf-problem";
    problem.hidden = true;
    box.append(bar, pages, problem);

    const fail = (e: unknown): void => {
      const err = errorOf(e);
      problem.textContent =
        err.kind === "notDownloaded"
          ? words.notDownloaded(this.name)
          : err.kind === "notFound" || err.kind === "invalidPath"
            ? words.missing(this.name)
            : err.kind === "locked"
              ? words.locked(this.name)
              : err.kind === "notPdf"
                ? words.notPdf(this.name)
                : err.kind === "unsupported"
                  ? words.unsupported(this.name)
                  : words.failed(this.name, err.message);
      problem.hidden = false;
      count.hidden = true;
      toggle.hidden = true;
      pages.replaceChildren();
      view.requestMeasure();
    };

    const loadPage = (img: HTMLImageElement, index: number, width: number): void => {
      this.host.page(this.url, index, width).then((src) => {
        img.src = src;
      }, fail);
    };

    const draw = (info: PdfInfo): void => {
      const total = info.pages.length;
      const shown = this.all ? info.pages : info.pages.slice(0, 1);
      // The pages take their heights at once, from their sizes; the pictures follow.
      const imgs = shown.map((size, index) => {
        const img = document.createElement("img");
        img.className = "cm-pdf-page";
        img.alt = words.page(index + 1, total);
        img.style.aspectRatio = `${String(size.width)} / ${String(size.height)}`;
        return img;
      });
      pages.replaceChildren(...imgs);
      view.requestMeasure({
        read: () => pages.clientWidth,
        write: (cssWidth) => {
          if (cssWidth > 0) columnWidth = cssWidth;
          const width = Math.max(1, Math.round(columnWidth * window.devicePixelRatio));
          const [first, ...later] = imgs;
          if (first) loadPage(first, 0, width);
          if (later.length === 0) return;
          // Later pages are drawn as they come near the visible part of the note.
          const observer = new IntersectionObserver(
            (entries) => {
              for (const entry of entries) {
                if (!entry.isIntersecting) continue;
                observer.unobserve(entry.target);
                const index = imgs.indexOf(entry.target as HTMLImageElement);
                if (index >= 0) loadPage(entry.target as HTMLImageElement, index, width);
              }
            },
            { root: view.scrollDOM, rootMargin: "100% 0px" },
          );
          observers.get(box)?.disconnect();
          observers.set(box, observer);
          for (const img of later) observer.observe(img);
        },
      });
    };

    this.host.info(this.url).then((info) => {
      if (info.locked) {
        fail({ kind: "locked" });
        return;
      }
      if (info.pages.length === 0) {
        fail({ kind: "notPdf" });
        return;
      }
      count.textContent = words.pages(info.pages.length);
      toggle.hidden = info.pages.length < 2;
      draw(info);
    }, fail);
    return box;
  }

  override destroy(dom: HTMLElement): void {
    observers.get(dom)?.disconnect();
    observers.delete(dom);
  }

  override ignoreEvent(event: Event): boolean {
    // The buttons are the widget's own; a click on a page puts the cursor on
    // the line, which shows the Markdown, as for pictures.
    return event.target instanceof Element && event.target.closest(".cm-pdf-bar") !== null;
  }
}

function button(text: string): HTMLButtonElement {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "cm-pdf-button";
  b.textContent = text;
  return b;
}

function inTable(node: SyntaxNode): boolean {
  for (let at: SyntaxNode | null = node.parent; at; at = at.parent) {
    if (at.name === "Table") return true;
  }
  return false;
}

/**
 * The PDF an `Image` node shows, if any: its destination as written and the
 * name to show. Not for an image spread over lines or in a table, which
 * show as Markdown, nor in an editor without a `PdfHost`.
 */
export function shownPdf(
  state: EditorState,
  node: SyntaxNode,
): { url: string; name: string; alone: boolean } | null {
  if (!state.facet(pdfHost)) return null; // without the app's PDFs, an image like any other
  const url = node.getChild("URL");
  if (!url || inTable(node)) return null;
  const { doc } = state;
  const dest = doc.sliceString(url.from, url.to);
  if (!isDocumentLink(dest)) return null;
  const line = doc.lineAt(node.from);
  if (line.to < node.to) return null;
  const altEnd = node.getChildren("LinkMark")[1]?.from ?? node.from + 2;
  const alt = doc.sliceString(node.from + 2, altEnd).trim();
  return {
    url: dest,
    name: alt || fileName(dest),
    alone: line.text.trim() === doc.sliceString(node.from, node.to),
  };
}

function pdfDecorations(state: EditorState, hasFocus: boolean): DecorationSet {
  const host = state.facet(pdfHost);
  if (!host) return Decoration.none;
  const { doc } = state;
  const spans = hasFocus
    ? state.selection.ranges.map((r) => [doc.lineAt(r.from).from, doc.lineAt(r.to).to] as const)
    : [];
  const found: Range<Decoration>[] = [];
  syntaxTree(state).iterate({
    enter: (node) => {
      if (node.name !== "Image") return;
      const pdf = shownPdf(state, node.node);
      if (!pdf) return false;
      // Every PDF of the note is asked for its sizes, also those not in view,
      // so their heights are known before they are scrolled to (cached).
      host.info(pdf.url).catch(() => undefined);
      const line = doc.lineAt(node.from);
      const edited = spans.some(([from, to]) => line.from <= to && line.to >= from);
      const widget = new PdfWidget(pdf.url, pdf.name, host);
      found.push(
        pdf.alone && !edited
          ? Decoration.replace({ widget, block: true }).range(line.from, line.to)
          : Decoration.widget({ widget, block: true, side: 1 }).range(line.to),
      );
      return false;
    },
  });
  return Decoration.set(found, true);
}

/** Builds the blocks again when page sizes arrive, a frame later and once for many. */
const sizesArrive = ViewPlugin.define((view) => {
  const host = view.state.facet(pdfHost);
  let frame = 0;
  const stop = host?.onInfo(() => {
    if (frame !== 0) return;
    frame = requestAnimationFrame(() => {
      frame = 0;
      view.dispatch({ effects: pdfChanged.of(null) });
    });
  });
  return {
    destroy() {
      stop?.();
      cancelAnimationFrame(frame);
    },
  };
});

/** PDFs in live preview; `focused` says whether the editor has focus. */
export function pdfPreview(focused: StateField<boolean>): Extension {
  const hasFocus = (state: EditorState): boolean => state.field(focused, false) ?? false;
  const preview = StateField.define<DecorationSet>({
    create: (state) => pdfDecorations(state, hasFocus(state)),
    update(decorations, tr) {
      const changed =
        tr.docChanged ||
        tr.selection !== undefined ||
        tr.effects.some((e) => e.is(pdfChanged)) ||
        hasFocus(tr.startState) !== hasFocus(tr.state) ||
        syntaxTree(tr.startState) !== syntaxTree(tr.state); // the parser caught up
      return changed ? pdfDecorations(tr.state, hasFocus(tr.state)) : decorations;
    },
    provide: (field) => EditorView.decorations.from(field),
  });
  return [preview, sizesArrive, pdfTheme];
}

const pdfTheme = EditorView.theme({
  ".cm-pdf": {
    margin: "6px 0",
    maxWidth: "36rem",
    fontFamily: "system-ui, sans-serif",
    cursor: "text",
  },
  ".cm-pdf-bar": {
    display: "flex",
    flexWrap: "wrap",
    alignItems: "center",
    gap: "4px 10px",
    marginBottom: "4px",
    fontSize: "0.85em",
    color: "var(--muted)",
    cursor: "default",
  },
  ".cm-pdf-name": {
    color: "var(--fg)",
    fontWeight: "600",
    overflow: "hidden",
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
    maxWidth: "100%",
  },
  ".cm-pdf-button": {
    font: "inherit",
    padding: "1px 8px",
    border: "1px solid var(--line)",
    borderRadius: "4px",
    background: "var(--panel)",
    color: "var(--fg)",
    cursor: "pointer",
  },
  ".cm-pdf-button[aria-pressed='true']": {
    background: "var(--accent)",
    borderColor: "var(--accent)",
    color: "var(--bg)",
  },
  ".cm-pdf-pages": { display: "flex", flexDirection: "column", gap: "8px" },
  // White as paper, with an edge, while the page is drawn and in dark mode.
  ".cm-pdf-page": {
    display: "block",
    width: "100%",
    height: "auto",
    background: "#fff",
    border: "1px solid var(--line)",
    boxSizing: "border-box",
  },
  ".cm-pdf-problem": { color: "var(--muted)", fontStyle: "italic", fontSize: "0.95em" },
});
