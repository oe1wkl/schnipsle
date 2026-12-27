// SPDX-License-Identifier: Apache-2.0
// The word count of selected text, above the on-screen keyboard. On the iPhone
// and iPad selecting brings up the keyboard, which covers the bar under the
// note with the count, and closing it takes the selection out of sight.

/** Room kept between the label and the keyboard and the side of the note, in pixels. */
const GAP = 8;

export interface CountLabel {
  /** Shows `text` while the bar is covered; `null` if nothing is selected. */
  show: (text: string | null) => void;
}

/** A label standing in for `inBar`, the count in the bar under the note `pane`. */
export function createCountLabel(inBar: HTMLElement, pane: HTMLElement): CountLabel {
  const label = document.createElement("div");
  label.className = "count-label";
  // VoiceOver reads the count in the bar, which it reaches there as well.
  label.setAttribute("aria-hidden", "true");
  label.hidden = true;
  document.body.append(label);
  let shown: string | null = null;

  function place(): void {
    const seen = window.visualViewport;
    // iOS moves the page up for the keyboard, and the coordinates of
    // `getBoundingClientRect` move with it: so all is measured from the page.
    const page = document.documentElement.getBoundingClientRect();
    const bottom = seen ? seen.pageTop + seen.height : page.height;
    const covered = inBar.getBoundingClientRect().bottom - page.top > bottom;
    label.hidden = shown === null || !covered;
    if (label.hidden) return;
    label.textContent = shown;
    label.style.top = `${String(bottom - label.offsetHeight - GAP)}px`;
    const right = pane.getBoundingClientRect().right - page.left;
    label.style.left = `${String(right - label.offsetWidth - GAP)}px`;
  }
  window.visualViewport?.addEventListener("resize", place);
  window.visualViewport?.addEventListener("scroll", place);

  return {
    show(text) {
      shown = text;
      place();
    },
  };
}
