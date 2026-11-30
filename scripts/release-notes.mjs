// SPDX-License-Identifier: Apache-2.0
// Prints the release notes of a version: its section of CHANGELOG.md, the
// one under `## [X.Y.Z]`, without that heading (ADR-0056 rule 6). The release
// job puts them on the GitHub release and into `latest.json`, and the app's
// update dialog shows them. Fails when the section is missing or empty, so a
// release cannot go out without notes.
//
//   node scripts/release-notes.mjs 0.9.0 [CHANGELOG.md]
import { readFileSync } from "node:fs";

const [version, file = new URL("../CHANGELOG.md", import.meta.url)] = process.argv.slice(2);
if (!version || !/^\d+\.\d+\.\d+$/.test(version)) {
  console.error("usage: node scripts/release-notes.mjs X.Y.Z [CHANGELOG.md]");
  process.exit(2);
}

const lines = readFileSync(file, "utf8").split("\n");
const heading = new RegExp(`^## \\[${version.replaceAll(".", "\\.")}\\](\\s|$)`);
const start = lines.findIndex((line) => heading.test(line));
if (start === -1) {
  console.error(
    `CHANGELOG.md has no section "## [${version}]". Move the "Unreleased" entries into one before tagging.`,
  );
  process.exit(1);
}
const end = lines.findIndex((line, at) => at > start && /^## /.test(line));
const notes = lines
  .slice(start + 1, end === -1 ? undefined : end)
  .filter((line) => !/^\[[^\]]+\]: \S+$/.test(line)) // link definitions at the end of the file
  .join("\n")
  .trim();
if (notes === "") {
  console.error(`The section "## [${version}]" of CHANGELOG.md is empty.`);
  process.exit(1);
}
console.log(notes);
