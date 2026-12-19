// SPDX-License-Identifier: Apache-2.0
// A small menu of commands under a button, for the iPhone and iPad, which
// have no menu bar: New's menu, with New Note from Clipboard (ADR-0064 rule
// 5). It closes on a choice, a tap outside it, Esc or a change of the
// window's size; the arrow keys move between its items. The same button
// closes it again.

/** One command of a menu. */
export interface MenuItem {
  label: string;
  run: () => void;
}

/** The menu open now, with the button that opened it. */
let open: { opener: HTMLElement; close: () => void } | null = null;

/** Opens a menu of `items` under `opener`, or closes it if it is open. */
export function toggleMenu(opener: HTMLElement, label: string, items: MenuItem[]): void {
  const wasOpen = open?.opener === opener;
  open?.close();
  if (wasOpen) return;

  const menu = document.createElement("div");
  menu.className = "menu";
  menu.setAttribute("role", "menu");
  menu.setAttribute("aria-label", label);
  const buttons = items.map((item) => {
    const button = document.createElement("button");
    button.type = "button";
    button.setAttribute("role", "menuitem");
    button.textContent = item.label;
    button.addEventListener("click", () => {
      close();
      item.run();
    });
    return button;
  });
  menu.append(...buttons);

  const outside = (event: PointerEvent): void => {
    const target = event.target as Node;
    if (!menu.contains(target) && !opener.contains(target)) close();
  };
  const keys = (event: KeyboardEvent): void => {
    if (event.key === "Escape") {
      event.preventDefault();
      close();
      opener.focus();
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
      const step = event.key === "ArrowDown" ? 1 : -1;
      buttons[(at + step + buttons.length) % buttons.length]?.focus();
    }
  };
  function close(): void {
    menu.remove();
    opener.setAttribute("aria-expanded", "false");
    document.removeEventListener("pointerdown", outside, true);
    document.removeEventListener("keydown", keys, true);
    window.removeEventListener("resize", close);
    if (open?.opener === opener) open = null;
  }

  // Under the button, its right edge at the button's, but within the window.
  const place = opener.getBoundingClientRect();
  menu.style.top = `${String(place.bottom + 4)}px`;
  document.body.append(menu);
  const left = Math.min(place.right - menu.offsetWidth, window.innerWidth - menu.offsetWidth - 8);
  menu.style.left = `${String(Math.max(8, left))}px`;
  opener.setAttribute("aria-expanded", "true");
  document.addEventListener("pointerdown", outside, true);
  document.addEventListener("keydown", keys, true);
  window.addEventListener("resize", close);
  open = { opener, close };
  buttons[0]?.focus();
}
