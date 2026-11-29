#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Writes the list of third-party licences, ui/public/third-party-licences.html (ADR-0054):
// every Rust crate compiled into the app (cargo-about, configured in about.toml), every
// production JavaScript package (`pnpm licenses list --prod`), and the other works below.
// Each licence text is printed once, after the components that use it.
//
//   node scripts/third-party-licences.mjs          write the page
//   node scripts/third-party-licences.mjs --check  fail if the page is out of date
//
// cargo-about runs with --frozen: it reads the licence files in the downloaded crates only,
// so the page is the same on every machine (`cargo fetch --locked` first in a fresh checkout).
import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const root = join(import.meta.dirname, "..");
const outFile = join(root, "ui", "public", "third-party-licences.html");
const check = process.argv.includes("--check");

/**
 * Works that are neither crates nor npm packages, kept by hand. A licence that asks for
 * attribution only gets the attribution and a link; the full text is in the link.
 */
const otherWorks = [
  {
    name: "Piano sounds (Fluid R3 General MIDI SoundFont, acoustic grand piano)",
    licence: "Creative Commons Attribution 3.0",
    text:
      "The acoustic grand piano of the Fluid (R3) General MIDI SoundFont by Frank Wen,\n" +
      "converted to MP3 by Benjamin Gleitzman (MIDI.js Soundfonts,\n" +
      "https://github.com/gleitz/midi-js-soundfonts). Used to play music notes.\n\n" +
      "Licensed under the Creative Commons Attribution 3.0 Unported licence:\n" +
      "https://creativecommons.org/licenses/by/3.0/",
  },
  {
    name: "SQLite (built into the Rust crate libsqlite3-sys)",
    licence: "Public domain",
    text:
      "The authors of SQLite have dedicated its code to the public domain:\n" +
      "https://sqlite.org/copyright.html",
  },
  {
    name: "Swift packages of the iPhone app: SwiftRs and Tauri's iOS API",
    licence: "As the Rust crates swift-rs and tauri",
    text:
      "These Swift packages come from the same projects, under the same licences, as the\n" +
      "Rust crates swift-rs and tauri, listed below.",
  },
];

/** The licences we may choose among, in order of preference, as in about.toml. */
const preference = ["Apache-2.0", "MIT", "BSD-3-Clause", "BSD-2-Clause", "ISC", "Zlib", "0BSD"];

function run(command, args) {
  return execFileSync(command, args, {
    cwd: root,
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
    stdio: ["ignore", "pipe", "inherit"],
  });
}

/** Line ends, trailing spaces and blank lines at either end do not count. */
function tidy(text) {
  return text
    .replace(/\r\n?/g, "\n")
    .split("\n")
    .map((line) => line.trimEnd())
    .join("\n")
    .replace(/^\n+|\n+$/g, "");
}

/** The key under which equal licence texts are printed once. */
function sameText(text) {
  return text.replace(/\s+/g, " ").trim();
}

/** Rust crates: `{ licence, text, component }` for each crate and licence it uses. */
function rustEntries() {
  const about = JSON.parse(
    run("cargo", [
      "about",
      "generate",
      "--format",
      "json",
      "--frozen",
      "--manifest-path",
      "src-tauri/Cargo.toml",
      "--config",
      "about.toml",
    ]),
  );
  return about.licenses.flatMap((licence) =>
    licence.used_by.map(({ crate }) => ({
      licence: licence.name,
      text: tidy(licence.text),
      component: `${crate.name} ${crate.version}`,
    })),
  );
}

/** The licence chosen from an SPDX expression such as "Apache-2.0 OR MIT". */
function chosen(expression) {
  const options = expression.replace(/[()]/g, "").split(/\s+OR\s+/);
  return preference.find((id) => options.includes(id)) ?? expression;
}

/** The licence file of a package, preferring the one named after the chosen licence. */
function licenceFile(dir, licence) {
  const files = readdirSync(dir).filter(
    (f) => /^(licen[cs]e|copying)([-_.][\w.-]+)?$/i.test(f) && !/\.(js|ts|json)$/i.test(f),
  );
  const fragment = licence.split("-")[0].toLowerCase();
  const file = files.find((f) => f.toLowerCase().includes(fragment)) ?? files.sort()[0];
  if (file === undefined) {
    throw new Error(`${dir} has no licence file; add it to otherWorks by hand`);
  }
  return join(dir, file);
}

/** JavaScript packages: `{ licence, text, component }` for each package version. */
function npmEntries() {
  const byLicence = JSON.parse(run("pnpm", ["licenses", "list", "--prod", "--json"]));
  return Object.entries(byLicence).flatMap(([expression, packages]) =>
    packages.flatMap((p) =>
      p.versions.map((version, i) => {
        const licence = chosen(expression);
        const dir = p.paths[i] ?? p.paths[0];
        return {
          licence,
          text: tidy(readFileSync(licenceFile(dir, licence), "utf8")),
          component: `${p.name} ${version}`,
        };
      }),
    ),
  );
}

const compare = (a, b) => (a < b ? -1 : a > b ? 1 : 0);

/** Equal texts together, each group's components sorted, groups by licence and first component. */
function grouped(entries) {
  const groups = new Map();
  for (const e of entries) {
    const key = `${e.licence}\n${sameText(e.text)}`;
    const group = groups.get(key) ?? { licence: e.licence, text: e.text, components: new Set() };
    group.components.add(e.component);
    groups.set(key, group);
  }
  return [...groups.values()]
    .map((g) => ({ ...g, components: [...g.components].sort(compare) }))
    .sort((a, b) => compare(a.licence, b.licence) || compare(a.components[0], b.components[0]));
}

function escape(text) {
  return text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

function section(id, title, intro, groups) {
  const count = new Set(groups.flatMap((g) => g.components)).size;
  const items = groups
    .map(
      (g) =>
        `<section class="licence">\n<h3>${escape(g.licence)}</h3>\n` +
        `<p class="used">${g.components.map(escape).join(", ")}</p>\n` +
        `<pre>${escape(g.text)}</pre>\n</section>`,
    )
    .join("\n");
  return (
    `<section id="${id}">\n<h2>${title} (${String(count)})</h2>\n<p>${intro}</p>\n` +
    `${items}\n</section>`
  );
}

function page() {
  const other = otherWorks.map((w) => ({
    licence: w.licence,
    text: w.text,
    components: [w.name],
  }));
  const npm = grouped(npmEntries());
  const rust = grouped(rustEntries());
  return `<!doctype html>
<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Written by scripts/third-party-licences.mjs (ADR-0054); do not edit by hand. -->
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Third-party licences</title>
<style>
:root { color-scheme: light dark; --muted: #555; --rule: #ccc; --code: #f4f4f4; }
@media (prefers-color-scheme: dark) { :root { --muted: #aaa; --rule: #444; --code: #222; } }
body { font: 14px/1.45 -apple-system, BlinkMacSystemFont, system-ui, sans-serif; margin: 0 auto;
  padding: 16px; max-width: 46rem; }
h1 { font-size: 1.5em; margin: 0 0 0.5em; }
h2 { font-size: 1.25em; margin: 2em 0 0.5em; }
h3 { font-size: 1em; margin: 0; }
.licence { border-top: 1px solid var(--rule); padding: 0.75em 0; }
.used { color: var(--muted); margin: 0.25em 0 0.5em; overflow-wrap: anywhere; }
pre { background: var(--code); padding: 0.75em; white-space: pre-wrap; overflow-wrap: anywhere;
  font: 12px/1.4 ui-monospace, Menlo, monospace; margin: 0; }
</style>
</head>
<body>
<h1>Third-party licences</h1>
<p>Schnipsle is licensed under the Apache License, Version 2.0. It is built with the work of
others, who keep the copyright in their work and grant the licences below. Thank you.</p>
<ul>
<li><a href="#other">Other works</a></li>
<li><a href="#javascript">JavaScript packages</a></li>
<li><a href="#rust">Rust crates</a></li>
</ul>
${section("other", "Other works", "Sounds, a database and the iPhone app’s Swift code.", other)}
${section("javascript", "JavaScript packages", "The packages the app’s window is built from.", npm)}
${section("rust", "Rust crates", "The crates the app is built from on the Mac and the iPhone. Where a crate offers a choice of licences, the one used is shown.", rust)}
</body>
</html>
`;
}

const html = page();
if (check) {
  let current = "";
  try {
    current = readFileSync(outFile, "utf8");
  } catch {
    // Missing: out of date.
  }
  if (current !== html) {
    console.error(
      "ui/public/third-party-licences.html is out of date: run `pnpm licences` and commit it.",
    );
    process.exit(1);
  }
  console.log("Third-party licences up to date");
} else {
  writeFileSync(outFile, html);
  console.log(`Wrote ${outFile}`);
}
