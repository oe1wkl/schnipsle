// SPDX-License-Identifier: Apache-2.0
// The window's columns (ADR-0068): the sidebar, the note list and the open
// note, side by side from 1,000 px. The borders between them can be dragged,
// moved with the arrow keys and put back with a double click; the sidebar can
// be hidden. Narrower windows have the layouts of ui/src/styles.css; there
// only hiding the sidebar applies, and up to 700 px nothing of this does.
import { el, ui } from "./dom";
import { t } from "./strings";

/** Smallest widths, in CSS px (ADR-0068 rule 4). */
const SMALLEST = { sidebar: 180, list: 240, note: 360 };
const DEFAULTS = { sidebar: 240, list: 320 };
/** The width of a border between two columns, as in the styles. */
const BORDER = 1;
/** How far an arrow key moves a border. */
const STEP = 16;
const STORED = "schnipsle.columns";

type Column = "sidebar" | "list";

/** Three columns, and more than one view at a time; as in ui/src/styles.css. */
const threeColumns = matchMedia("(min-width: 1000px)");
const sideBySide = matchMedia("(min-width: 701px)");

/** `true` if the list and the note are both in view, so not on a phone. */
export const listAndNote = (): boolean => sideBySide.matches;

const limited = (value: number, least: number, most: number): number =>
  Math.round(Math.min(Math.max(value, least), Math.max(least, most)));

export interface Columns {
  toggleSidebar: () => void;
  /** Puts the focus in a column, showing the sidebar if it is hidden. */
  focus: (column: Column | "note") => void;
}

export function createColumns(options: {
  /** The sidebar was hidden or shown, and once at the start. */
  onSidebar: (shown: boolean) => void;
  /** Puts the focus in the open note, if there is one. */
  focusNote: () => void;
}): Columns {
  const sidebar = el("sidebar");
  const toggle = el("toggle-sidebar") as HTMLButtonElement;
  const borders: Record<Column, HTMLElement> = {
    sidebar: el("sidebar-border"),
    list: el("list-border"),
  };
  /** The widths chosen; a small window may show narrower columns. */
  const chosen = { ...DEFAULTS };
  /** The widths shown now. */
  const shown = { ...DEFAULTS };
  let hidden = false;

  try {
    const stored = JSON.parse(localStorage.getItem(STORED) ?? "{}") as Record<string, unknown>;
    for (const column of ["sidebar", "list"] as const) {
      const width = stored[column];
      if (typeof width === "number" && Number.isFinite(width)) chosen[column] = width;
    }
    hidden = stored["hidden"] === true;
  } catch {
    // storage unavailable or not ours: the defaults
  }

  const store = (): void => {
    try {
      localStorage.setItem(STORED, JSON.stringify({ ...chosen, hidden }));
    } catch {
      // storage unavailable: the choice lasts until the app closes
    }
  };

  /** What the two columns can have together, the note keeping its smallest width. */
  const room = (): number => ui.layout.clientWidth - SMALLEST.note - BORDER * (hidden ? 1 : 2);

  /** The widest a column can be with the other as it is. */
  const widest = (column: Column): number => {
    if (hidden) return room();
    return room() - (column === "sidebar" ? shown.list : shown.sidebar);
  };

  /** Fits the chosen widths into the window and shows them. */
  const apply = (): void => {
    ui.layout.dataset["sidebar"] = hidden ? "hidden" : "shown";
    if (!threeColumns.matches) return;
    shown.sidebar = limited(chosen.sidebar, SMALLEST.sidebar, room() - SMALLEST.list);
    shown.list = limited(chosen.list, SMALLEST.list, room() - (hidden ? 0 : shown.sidebar));
    for (const column of ["sidebar", "list"] as const) {
      ui.layout.style.setProperty(`--${column}-width`, `${String(shown[column])}px`);
      const border = borders[column];
      border.setAttribute("aria-valuenow", String(shown[column]));
      border.setAttribute("aria-valuemin", String(SMALLEST[column]));
      border.setAttribute("aria-valuemax", String(widest(column)));
    }
  };

  const setWidth = (column: Column, width: number): void => {
    // The other column keeps the width it has now, also if it was squeezed.
    Object.assign(chosen, shown);
    chosen[column] = limited(width, SMALLEST[column], widest(column));
    apply();
  };

  for (const column of ["sidebar", "list"] as const) {
    const border = borders[column];
    border.addEventListener("pointerdown", (start) => {
      if (start.button !== 0) return;
      start.preventDefault();
      border.setPointerCapture(start.pointerId);
      border.classList.add("dragging");
      const before = shown[column];
      const move = (event: PointerEvent): void => {
        if (event.clientX !== start.clientX)
          setWidth(column, before + event.clientX - start.clientX);
      };
      const end = (): void => {
        border.classList.remove("dragging");
        border.removeEventListener("pointermove", move);
        border.removeEventListener("pointerup", end);
        border.removeEventListener("pointercancel", end);
        store();
      };
      border.addEventListener("pointermove", move);
      border.addEventListener("pointerup", end);
      border.addEventListener("pointercancel", end);
    });
    border.addEventListener("dblclick", () => {
      setWidth(column, DEFAULTS[column]);
      store();
    });
    border.addEventListener("keydown", (event) => {
      if (event.altKey || event.metaKey || event.ctrlKey) return;
      if (event.key === "ArrowLeft") setWidth(column, shown[column] - STEP);
      else if (event.key === "ArrowRight") setWidth(column, shown[column] + STEP);
      else return;
      event.preventDefault();
      store();
    });
  }

  const showSidebar = (show: boolean): void => {
    const hadFocus = sidebar.contains(document.activeElement);
    hidden = !show;
    apply();
    toggle.setAttribute("aria-expanded", String(show));
    const label = show ? t.sidebar.hide : t.sidebar.show;
    toggle.setAttribute("aria-label", label);
    toggle.title = label;
    // Focus does not stay in what is no longer shown.
    if (!show && hadFocus) toggle.focus();
    options.onSidebar(show);
  };
  const toggleSidebar = (): void => {
    if (!sideBySide.matches) return;
    showSidebar(hidden);
    store();
  };
  toggle.addEventListener("click", toggleSidebar);

  new ResizeObserver(apply).observe(ui.layout);
  threeColumns.addEventListener("change", apply);
  showSidebar(!hidden);

  /** The first of `selectors` that finds something in view gets the focus. */
  const focusFirst = (selectors: string[]): void => {
    for (const selector of selectors) {
      const found = [...document.querySelectorAll<HTMLElement>(selector)].find(
        (element) => element.offsetParent !== null,
      );
      if (!found) continue;
      found.focus();
      found.scrollIntoView({ block: "nearest" });
      return;
    }
  };

  return {
    toggleSidebar,
    focus(column) {
      if (!sideBySide.matches || document.querySelector("dialog[open]") !== null) return;
      switch (column) {
        case "sidebar":
          if (hidden) toggleSidebar();
          focusFirst([
            "#sidebar [aria-current='true']",
            "#sidebar button.tag-name[tabindex='0']",
            "#sidebar button, #sidebar summary",
          ]);
          break;
        case "list":
          focusFirst(["#notes [aria-current='true']", "#notes [tabindex='0']", "#search"]);
          break;
        case "note":
          options.focusNote();
          break;
      }
    },
  };
}
