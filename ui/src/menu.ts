// SPDX-License-Identifier: Apache-2.0
// A small menu of commands at a button: New's menu on the iPhone and iPad,
// which have no menu bar, with New Note from Clipboard (ADR-0064 rule 5), and
// the outline of the open note. It closes on a choice, a tap outside it, Esc
// or a change of the window's size; the arrow keys, Home and End move between
// its items. The same button closes it again.

/** One command of a menu. */
export interface MenuItem {
  label: string;
  run: () => void;
  /** How deep it is below the first items of a list, from 1. */
  level?: number;
  /** Where the user is in a list; the menu opens there. */
  current?: boolean;
}

export interface MenuOptions {
  /** Commands that stay in view above a long list of items. */
  above?: MenuItem[];
  /** Said in place of the items if there are none. */
  empty?: string;
}

/** The space (px) kept between the menu and its button or the window's edge. */
const GAP = 4;
const EDGE = 8;

/** The menu open now, with the button that opened it. */
let open: { opener: HTMLElement; close: () => void } | null = null;

/** Opens a menu of `items` at `opener`, or closes it if it is open. */
export function toggleMenu(
  opener: HTMLElement,
  label: string,
  items: MenuItem[],
  { above = [], empty }: MenuOptions = {},
): void {
  const wasOpen = open?.opener === opener;
  open?.close();
  if (wasOpen) return;

  const menu = document.createElement("div");
  menu.className = "menu";
  menu.setAttribute("role", "menu");
  menu.setAttribute("aria-label", label);
  menu.tabIndex = -1;
  const buttonFor = (item: MenuItem): HTMLButtonElement => {
    const button = document.createElement("button");
    button.type = "button";
    button.setAttribute("role", "menuitem");
    button.textContent = item.label;
    if (item.level !== undefined) {
      button.style.setProperty("--level", String(item.level - 1));
      button.dataset["level"] = String(item.level);
    }
    if (item.current === true) button.setAttribute("aria-current", "true");
    button.addEventListener("click", () => {
      close();
      item.run();
    });
    return button;
  };
  const fixed = above.map(buttonFor);
  const listed = items.map(buttonFor);
  const buttons = [...fixed, ...listed];
  const list = document.createElement("div");
  list.className = "menu-items";
  list.setAttribute("role", "none");
  list.append(...listed);
  if (listed.length === 0 && empty !== undefined) {
    const said = document.createElement("p");
    said.textContent = empty;
    list.append(said);
  }
  if (fixed.length > 0) {
    const top = document.createElement("div");
    top.className = "menu-above";
    top.setAttribute("role", "none");
    top.append(...fixed);
    menu.append(top);
  }
  menu.append(list);

  const outside = (event: PointerEvent): void => {
    const target = event.target as Node;
    if (!menu.contains(target) && !opener.contains(target)) close();
  };
  const keys = (event: KeyboardEvent): void => {
    const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
    let to: number;
    if (event.key === "Escape") {
      event.preventDefault();
      close();
      opener.focus();
      return;
    } else if (event.key === "ArrowDown") to = (at + 1) % buttons.length;
    else if (event.key === "ArrowUp") to = (at < 1 ? buttons.length : at) - 1;
    else if (event.key === "Home") to = 0;
    else if (event.key === "End") to = buttons.length - 1;
    else return;
    event.preventDefault();
    buttons[to]?.focus();
  };
  function close(): void {
    menu.remove();
    opener.setAttribute("aria-expanded", "false");
    document.removeEventListener("pointerdown", outside, true);
    document.removeEventListener("keydown", keys, true);
    window.removeEventListener("resize", close);
    if (open?.opener === opener) open = null;
  }

  // Under the button, or above one in the lower half of the window; its left
  // edge at the button's if it fits, or else its right edge. With the keyboard open, iOS
  // has moved the page up; it moves back as the menu takes the focus.
  const place = opener.getBoundingClientRect();
  const page = document.documentElement;
  const moved = page.getBoundingClientRect().top;
  const height = page.clientHeight; // that of the window is smaller meanwhile
  const [top, bottom] = [place.top - moved, place.bottom - moved];
  if (top > height / 2) {
    menu.style.bottom = `${String(height - top + GAP)}px`;
    menu.style.maxHeight = `calc(${String(top - GAP - EDGE)}px - env(safe-area-inset-top, 0px))`;
  } else {
    menu.style.top = `${String(bottom + GAP)}px`;
    menu.style.maxHeight = `calc(${String(height - bottom - GAP - EDGE)}px - env(safe-area-inset-bottom, 0px))`;
  }
  document.body.append(menu);
  const most = window.innerWidth - menu.offsetWidth - EDGE;
  const left = place.left <= most ? place.left : Math.min(place.right - menu.offsetWidth, most);
  menu.style.left = `${String(Math.max(EDGE, left))}px`;
  opener.setAttribute("aria-expanded", "true");
  document.addEventListener("pointerdown", outside, true);
  document.addEventListener("keydown", keys, true);
  window.addEventListener("resize", close);
  open = { opener, close };
  const here = items.findIndex((item) => item.current === true);
  const first = listed[Math.max(here, 0)] ?? menu;
  first.focus({ preventScroll: true });
  first.scrollIntoView({ block: "center" });
}
