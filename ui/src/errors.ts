// SPDX-License-Identifier: Apache-2.0
// Errors of commands in the user's language (ADR-0041 rule 5), for every page
// of the app: the main window and the quick entry panel.
import { t } from "./strings";
import type { CommandError } from "./types";

/**
 * A command's error, or any other failure, as a `CommandError`. An error of a
 * kind the catalog knows gets its message from there (ADR-0041 rule 5); the
 * others keep the core's text, usually the system's own.
 */
export function asError(e: unknown): CommandError {
  if (typeof e !== "object" || e === null || !("kind" in e)) {
    return { kind: "other", message: String(e), currentHash: null };
  }
  const err = e as CommandError;
  const words: Partial<Record<string, (value: string) => string>> = t.errors;
  const word = words[err.kind];
  // A text about a path or name needs the value; without one, the core's text stays.
  if (!word || (word.length > 0 && (err.value ?? null) === null)) return err;
  return { ...err, message: word(err.value ?? "") };
}
