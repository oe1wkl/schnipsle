// SPDX-License-Identifier: Apache-2.0
// What happened when scores were played (ADR-0035): kept in memory for
// Settings › Diagnostics, so a Play that gave no sound leaves evidence of why.
// Nothing is saved or sent.

/** How a Play ended: it sounded (at once or after loading the sounds again), or why not. */
export type SoundOutcome = "played" | "retried" | "samples" | "slow" | "clock" | "error";

export interface SoundEntry {
  /** When, as an ISO time. */
  at: string;
  outcome: SoundOutcome;
  /** From the click until it sounded, or until it gave up. */
  ms: number;
  /** The audio context's state and sample rate at that moment. */
  state: string;
  sampleRate: number;
  detail: string;
}

/** The newest last; the oldest go beyond this many. */
const KEEP = 20;

const entries: SoundEntry[] = [];

export function logSound(entry: Omit<SoundEntry, "at">): void {
  entries.push({ at: new Date().toISOString(), ...entry });
  if (entries.length > KEEP) entries.splice(0, entries.length - KEEP);
}

/** The Plays since the app started, the newest first. */
export function soundLog(): SoundEntry[] {
  return [...entries].reverse();
}
