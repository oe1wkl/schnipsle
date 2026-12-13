// SPDX-License-Identifier: Apache-2.0
// The settings view (ADR-0039): Settings… (⌘,) on the Mac, the Settings button
// on the iPhone. Settings of the vault (how long earlier versions are kept, the
// chord names of song sheets, the tag of captured notes) are saved in its
// `settings.yaml` and apply on
// every device; settings of this Mac (the Pandoc program, the update check, the
// shortcut of the quick entry panel) are saved on the Mac only. Each change is saved at once, as is usual on the Mac.
// A change of the retention that would remove versions asks first, saying how
// many.
import { invoke } from "@tauri-apps/api/core";

import { refreshDiagnostics } from "./diagnostics";
import { asError, el } from "./dom";
import { t } from "./strings";
import type {
  ChordNotation,
  DeviceSettings,
  Setting,
  SettingChange,
  Thinning,
  VaultSettings,
} from "./types";

export interface SettingsHooks {
  /** Whether a vault is open, and why it is read-only if it is. */
  vaultState: () => { open: false } | { open: true; readOnly: string | null };
  /** The chord names changed: song sheets in the open note are drawn again. */
  chordNamesChanged: () => void;
  /** Open the manual (ADR-0048 rule 7), after the dialog has closed. */
  openManual: () => void;
  /** Update the manual (ADR-0048 rule 8), after the dialog has closed. */
  updateManual: () => void;
  /** Show the third-party licences (ADR-0054), over the dialog. */
  openLicences: () => void;
}

const dialog = el("settings-dialog") as HTMLDialogElement;
const vaultFields = el("settings-vault-fields");
const vaultHint = el("settings-vault-hint");
const keepAll = el("settings-keep-all") as HTMLInputElement;
const keepDaily = el("settings-keep-daily") as HTMLInputElement;
const retentionNote = el("settings-retention-note");
const chords = el("settings-chords") as HTMLSelectElement;
const chordsNote = el("settings-chords-note");
const captureTag = el("settings-capture-tag") as HTMLInputElement;
const captureTagNote = el("settings-capture-tag-note");
const confirmBox = el("settings-confirm");
const confirmText = el("settings-confirm-text");
const confirmYes = el("settings-confirm-yes") as HTMLButtonElement;
const confirmNo = el("settings-confirm-no") as HTMLButtonElement;
const vaultError = el("settings-vault-error");
const device = el("settings-device");
const pandocStatus = el("settings-pandoc-status");
const pandocPick = el("settings-pandoc-pick") as HTMLButtonElement;
const pandocFind = el("settings-pandoc-find") as HTMLButtonElement;
const updates = el("settings-updates") as HTMLInputElement;
const shortcutField = el("settings-shortcut") as HTMLInputElement;
const shortcutClear = el("settings-shortcut-clear") as HTMLButtonElement;
const shortcutProblem = el("settings-shortcut-problem");
const deviceError = el("settings-device-error");
const closeButton = el("settings-close") as HTMLButtonElement;
const manualButton = el("settings-manual") as HTMLButtonElement;
const manualUpdateButton = el("settings-manual-update") as HTMLButtonElement;
const licencesButton = el("settings-licences") as HTMLButtonElement;

function showError(target: HTMLElement, message: string | null): void {
  target.textContent = message ?? "";
  target.hidden = message === null;
}

/** What to say about a setting whose file value does not apply as written. */
function deviationText(name: string, setting: Setting<unknown>, valid: string): string | null {
  if (setting.deviation === "invalid") {
    return t.settings.invalid(setting.written ?? "", name, valid);
  }
  return null;
}

/** The text below the retention fields: the defaults, and what does not apply as written. */
function retentionText(s: VaultSettings): string {
  const notes = [
    deviationText(t.settings.keepingAll, s.historyKeepAllDays, t.settings.wholeDays),
    deviationText(t.settings.keepingDaily, s.historyKeepDailyDays, t.settings.wholeDays),
  ];
  if (s.historyKeepDailyDays.deviation === "extended") {
    notes.push(t.settings.extended(s.historyKeepDailyDays.value));
  }
  notes.push(t.settings.defaults(s.historyKeepAllDays.default, s.historyKeepDailyDays.default));
  return notes.filter((n) => n !== null).join(" ");
}

/** A number of days typed into `input`, or `null` if it is not a whole number ≥ 0. */
function days(input: HTMLInputElement): number | null {
  const text = input.value.trim();
  return /^\d{1,6}$/.test(text) ? Number(text) : null;
}

/** The change that sets `value`, removing the key when it is the default (ADR-0039). */
function daysChange(
  key: "historyKeepAllDays" | "historyKeepDailyDays",
  value: number,
  setting: Setting<number>,
): SettingChange {
  return { key, value: value === setting.default ? null : value };
}

/** Keys that only modify another; a shortcut needs one more. */
const MODIFIERS = new Set(["Shift", "Control", "Alt", "Meta", "CapsLock", "Fn", "OS"]);

/** How the Mac shows keys that are not characters. */
const KEY_SYMBOLS: Partial<Record<string, string>> = {
  Space: "Space",
  Enter: "↩",
  Tab: "⇥",
  Backspace: "⌫",
  Delete: "⌦",
  Escape: "⎋",
  ArrowUp: "↑",
  ArrowDown: "↓",
  ArrowLeft: "←",
  ArrowRight: "→",
  Home: "↖",
  End: "↘",
  PageUp: "⇞",
  PageDown: "⇟",
};

/** The key pressed as the Mac shows it: the character on the key where it can tell. */
function keyLabel(event: KeyboardEvent): string {
  const symbol = KEY_SYMBOLS[event.code];
  if (symbol !== undefined) return symbol;
  // Option changes the character, so its key's name is used then.
  const printed = !event.altKey && event.key.length === 1 && event.key.trim() !== "";
  if (/^Key[A-Z]$/.test(event.code)) {
    return printed && /^\p{L}$/u.test(event.key) ? event.key.toUpperCase() : event.code.slice(3);
  }
  if (/^Digit\d$/.test(event.code)) return event.code.slice(5);
  if (printed && !event.shiftKey) return event.key.toUpperCase();
  return event.code;
}

/**
 * The shortcut typed (ADR-0064 rule 6): `keys` as the app's shortcut library
 * reads them (`Control+Alt+KeyN`, by the key's place, whatever the layout),
 * `label` as the Mac shows it (`⌃⌥N`). `null` while only modifiers are down.
 */
function typedShortcut(event: KeyboardEvent): { keys: string; label: string } | null {
  if (MODIFIERS.has(event.key) || event.code === "") return null;
  const parts: [boolean, string, string][] = [
    [event.ctrlKey, "Control", "⌃"],
    [event.altKey, "Alt", "⌥"],
    [event.shiftKey, "Shift", "⇧"],
    [event.metaKey, "Super", "⌘"],
  ];
  const down = parts.filter(([pressed]) => pressed);
  return {
    keys: [...down.map(([, name]) => name), event.code].join("+"),
    label: down.map(([, , symbol]) => symbol).join("") + keyLabel(event),
  };
}

/** The modifiers held while a shortcut is typed, as the Mac shows them. */
function heldModifiers(event: KeyboardEvent): string {
  return (
    (event.ctrlKey ? "⌃" : "") +
    (event.altKey ? "⌥" : "") +
    (event.shiftKey ? "⇧" : "") +
    (event.metaKey ? "⌘" : "")
  );
}

export function createSettings(hooks: SettingsHooks): { open(): Promise<void> } {
  let settings: VaultSettings | null = null;
  /** A change waiting for the user to agree that versions are removed. */
  let pending: SettingChange[] | null = null;
  /** Bumped when the dialog opens, so an answer for an earlier opening is dropped. */
  let generation = 0;
  /** The quick entry panel's shortcut as shown, while none is being typed. */
  let shortcut: string | null = null;

  function showVault(s: VaultSettings | null): void {
    settings = s;
    if (s === null) return;
    keepAll.value = String(s.historyKeepAllDays.value);
    // An extended daily period shows what the file says; the note below explains.
    const daily = s.historyKeepDailyDays;
    keepDaily.value =
      daily.deviation === "extended" && daily.written !== null
        ? daily.written
        : String(daily.value);
    retentionNote.textContent = retentionText(s);
    chords.value = s.chordNotation.value;
    const note = deviationText(t.settings.chordNames, s.chordNotation, t.settings.chordValues);
    chordsNote.textContent = note ?? "";
    chordsNote.hidden = note === null;
    captureTag.value = s.captureTag.value;
    captureTagNote.textContent = [
      deviationText(t.settings.captureTagName, s.captureTag, t.settings.captureTagValues),
      t.settings.captureTagHint,
    ]
      .filter((n) => n !== null)
      .join(" ");
  }

  function showDevice(d: DeviceSettings | null): void {
    device.hidden = d === null;
    if (d === null) return;
    if (d.pandocProblem !== null) {
      pandocStatus.textContent = t.settings.pandocFails(d.pandocChosen ?? "", d.pandocProblem);
    } else if (d.pandoc === null) {
      pandocStatus.textContent = t.settings.pandocMissing;
    } else {
      const found = d.pandocChosen === null ? t.settings.pandocFound : t.settings.pandocChosen;
      pandocStatus.textContent = found(d.pandoc.version, d.pandoc.path);
    }
    pandocFind.hidden = d.pandocChosen === null;
    updates.checked = d.checkForUpdates;
    shortcut = d.quickEntryShortcut;
    if (document.activeElement !== shortcutField) shortcutField.value = shortcut ?? "";
    shortcutClear.hidden = shortcut === null;
    showError(
      shortcutProblem,
      d.quickEntryProblem === null ? null : t.settings.shortcutProblem(d.quickEntryProblem),
    );
  }

  async function open(): Promise<void> {
    const asked = ++generation;
    showError(vaultError, null);
    showError(deviceError, null);
    confirmBox.hidden = true;
    pending = null;
    const state = hooks.vaultState();
    vaultFields.hidden = !state.open;
    if (!state.open) {
      vaultHint.textContent = t.settings.noVault;
    } else if (state.readOnly !== null) {
      vaultHint.textContent = t.settings.readOnly(state.readOnly);
    } else {
      vaultHint.textContent = t.settings.inVault;
    }
    for (const control of [keepAll, keepDaily, chords, captureTag]) {
      control.disabled = !state.open || state.readOnly !== null;
    }
    const [vault, here] = await Promise.all([
      state.open
        ? invoke<VaultSettings>("read_settings").catch((e: unknown) => {
            showError(vaultError, t.settings.vaultUnreadable(asError(e).message));
            vaultFields.hidden = true;
            return null;
          })
        : Promise.resolve(null),
      invoke<DeviceSettings | null>("read_device_settings").catch((e: unknown) => {
        showError(deviceError, t.settings.deviceUnreadable(asError(e).message));
        return null;
      }),
    ]);
    if (asked !== generation) return;
    showVault(vault);
    showDevice(here);
    await refreshDiagnostics();
    if (asked !== generation) return;
    if (!dialog.open) dialog.showModal();
  }

  /** Saves `changes` to the vault; the dialog shows what is in effect afterwards. */
  async function save(changes: SettingChange[]): Promise<void> {
    showError(vaultError, null);
    try {
      const saved = await invoke<VaultSettings>("write_settings", { changes });
      const notationBefore = settings?.chordNotation.value;
      showVault(saved);
      if (saved.chordNotation.value !== notationBefore) hooks.chordNamesChanged();
    } catch (e) {
      showError(vaultError, t.settings.notSaved(asError(e).message));
      showVault(settings);
    }
  }

  /** The retention fields changed: saved at once, or after asking if versions would go. */
  async function retentionChanged(): Promise<void> {
    const s = settings;
    if (s === null) return;
    const all = days(keepAll);
    const daily = days(keepDaily);
    if (all === null || daily === null) {
      showError(vaultError, t.settings.needDays);
      return;
    }
    showError(vaultError, null);
    const changes = [
      daysChange("historyKeepAllDays", all, s.historyKeepAllDays),
      daysChange("historyKeepDailyDays", daily, s.historyKeepDailyDays),
    ];
    let thinning: Thinning;
    try {
      thinning = await invoke<Thinning>("history_to_thin", { allDays: all, dailyDays: daily });
    } catch (e) {
      showError(vaultError, t.settings.notSaved(asError(e).message));
      return;
    }
    if (thinning.versions === 0) {
      await save(changes);
      return;
    }
    pending = changes;
    confirmText.textContent = t.settings.removes(thinning.versions, thinning.notes);
    confirmBox.hidden = false;
    for (const control of [keepAll, keepDaily, chords, captureTag, closeButton]) {
      control.disabled = true;
    }
    confirmNo.focus();
  }

  function endConfirm(): void {
    pending = null;
    confirmBox.hidden = true;
    for (const control of [keepAll, keepDaily, chords, captureTag, closeButton]) {
      control.disabled = false;
    }
  }

  async function changeDevice(command: string, args?: Record<string, unknown>): Promise<void> {
    showError(deviceError, null);
    try {
      const shown = await invoke<DeviceSettings | null>(command, args);
      if (shown !== null) showDevice(shown);
    } catch (e) {
      showError(deviceError, asError(e).message);
      void invoke<DeviceSettings | null>("read_device_settings").then(showDevice);
    }
  }

  /** Sets the quick entry panel's shortcut, or none; a refusal is said below the field. */
  async function setShortcut(keys: string | null, label: string | null): Promise<void> {
    try {
      const shown = await invoke<DeviceSettings | null>("set_quick_entry_shortcut", {
        keys,
        label,
      });
      if (shown !== null) showDevice(shown);
      if (keys !== null) shortcutField.blur();
    } catch (e) {
      shortcutField.value = "";
      showError(shortcutProblem, asError(e).message);
    }
  }

  // The field records the next shortcut typed while it has the keyboard; Tab
  // leaves it and Esc gives up.
  shortcutField.addEventListener("focus", () => {
    shortcutField.value = "";
    shortcutField.placeholder = t.settings.shortcutTyping;
  });
  shortcutField.addEventListener("blur", () => {
    shortcutField.value = shortcut ?? "";
    shortcutField.placeholder = t.settings.shortcutNone;
  });
  shortcutField.addEventListener("keydown", (event) => {
    if (event.key === "Tab" && !event.ctrlKey && !event.altKey && !event.metaKey) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Escape" && heldModifiers(event) === "") {
      shortcutField.blur();
      return;
    }
    const typed = typedShortcut(event);
    if (typed === null) {
      shortcutField.value = heldModifiers(event);
      return;
    }
    shortcutField.value = typed.label;
    void setShortcut(typed.keys, typed.label);
  });
  shortcutField.addEventListener("keyup", (event) => {
    if (MODIFIERS.has(event.key) && document.activeElement === shortcutField) {
      shortcutField.value = heldModifiers(event);
    }
  });
  shortcutClear.addEventListener("click", () => {
    void setShortcut(null, null);
  });

  keepAll.addEventListener("change", () => void retentionChanged());
  keepDaily.addEventListener("change", () => void retentionChanged());
  chords.addEventListener("change", () => {
    const s = settings;
    if (s === null) return;
    const value = chords.value as ChordNotation;
    void save([{ key: "chordNotation", value: value === s.chordNotation.default ? null : value }]);
  });
  captureTag.addEventListener("change", () => {
    const s = settings;
    if (s === null) return;
    // Typed with or without its #; the default is the file without the key.
    const value = captureTag.value.trim().replace(/^#/, "");
    void save([{ key: "captureTag", value: value === s.captureTag.default ? null : value }]);
  });
  confirmYes.addEventListener("click", () => {
    const changes = pending;
    endConfirm();
    if (changes) void save(changes);
  });
  confirmNo.addEventListener("click", () => {
    endConfirm();
    showVault(settings);
    keepAll.focus();
  });
  pandocPick.addEventListener("click", () => void changeDevice("pick_pandoc"));
  pandocFind.addEventListener("click", () => void changeDevice("find_pandoc_again"));
  updates.addEventListener("change", () => {
    void changeDevice("set_update_check", { on: updates.checked });
  });
  closeButton.addEventListener("click", () => {
    dialog.close();
  });
  manualButton.addEventListener("click", () => {
    dialog.close();
    hooks.openManual();
  });
  manualUpdateButton.addEventListener("click", () => {
    dialog.close();
    hooks.updateManual();
  });
  licencesButton.addEventListener("click", () => {
    hooks.openLicences();
  });
  // Escape: like Done, but not while a removal waits for an answer.
  dialog.addEventListener("cancel", (event) => {
    if (pending !== null) {
      event.preventDefault();
      confirmNo.click();
    }
  });

  return { open };
}
