// SPDX-License-Identifier: Apache-2.0
// Checks that the app's version is the same everywhere (ADR-0056 rule 1):
// three plain numbers, equal in the workspace's Cargo.toml, package.json,
// tauri.conf.json and the committed Xcode project of the iPhone app and its
// share extension. With a
// tag (`--tag v1.2.3`), as the release job passes it, the version must also
// be the tag's (rule 2). Run by `pnpm check`.
import { readFileSync } from "node:fs";

const read = (file) => readFileSync(new URL(`../${file}`, import.meta.url), "utf8");

/** Each place that states the version, with the version it states. */
const found = [
  [
    "Cargo.toml",
    /^\[workspace\.package\][^[]*?^version = "([^"]*)"/m.exec(read("Cargo.toml"))?.[1],
  ],
  ["package.json", JSON.parse(read("package.json")).version],
  ["src-tauri/tauri.conf.json", JSON.parse(read("src-tauri/tauri.conf.json")).version],
  [
    "src-tauri/gen/apple/project.yml",
    /^\s*CFBundleShortVersionString: "?([^"\s]*)"?$/m.exec(
      read("src-tauri/gen/apple/project.yml"),
    )?.[1],
  ],
  [
    "src-tauri/gen/apple/project.yml (SchnipsleShare)",
    /^ {2}SchnipsleShare:[^]*?^\s*CFBundleShortVersionString: "?([^"\s]*)"?$/m.exec(
      read("src-tauri/gen/apple/project.yml"),
    )?.[1],
  ],
  ...["schnipsle_iOS", "SchnipsleShare"].map((target) => [
    `src-tauri/gen/apple/${target}/Info.plist`,
    /<key>CFBundleShortVersionString<\/key>\s*<string>([^<]*)<\/string>/.exec(
      read(`src-tauri/gen/apple/${target}/Info.plist`),
    )?.[1],
  ]),
];

const problems = [];
const [, version] = found[0];
for (const [file, stated] of found) {
  if (stated === undefined) problems.push(`${file}: no version found`);
  else if (!/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(stated)) {
    problems.push(`${file}: ${stated} is not three plain numbers`);
  } else if (stated !== version)
    problems.push(`${file}: ${stated}, but Cargo.toml says ${version}`);
}

const at = process.argv.indexOf("--tag");
if (at !== -1) {
  const tag = process.argv[at + 1] ?? "";
  if (tag !== `v${version}`) problems.push(`the tag is ${tag}, but the version is ${version}`);
}

if (problems.length > 0) {
  console.error(`The version is not the same everywhere (ADR-0056):\n- ${problems.join("\n- ")}`);
  process.exit(1);
}
console.log(`Version ${version} in ${found.length} places${at === -1 ? "" : ", as the tag says"}.`);
